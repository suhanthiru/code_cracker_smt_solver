// Trace playback: the UI is a pure function of the current moment index, so
// play/pause/step/scrub are all just "set idx, notify".

const BASE_MS = 400; // per moment at 1×
const MILESTONE_HOLD = 3; // milestones linger a bit longer

export class Player {
  constructor(count, onIdx) {
    this.count = count;
    this.onIdx = onIdx;
    this.idx = -1;
    this.playing = false;
    this.speed = 1;
    this.timer = null;
    this.onPlayState = () => {};
  }

  seek(i) {
    const clamped = Math.max(0, Math.min(this.count - 1, i));
    if (clamped === this.idx) return;
    this.idx = clamped;
    this.onIdx(this.idx);
  }

  step(delta) {
    this.pause();
    this.seek((this.idx < 0 ? 0 : this.idx) + delta);
  }

  play() {
    if (this.playing) return;
    if (this.idx >= this.count - 1) this.idx = -1; // replay from the top
    this.playing = true;
    this.onPlayState(true);
    this.tick();
  }

  pause() {
    this.playing = false;
    clearTimeout(this.timer);
    this.onPlayState(false);
  }

  toggle() {
    this.playing ? this.pause() : this.play();
  }

  setSpeed(s) {
    this.speed = s;
  }

  tick() {
    if (!this.playing) return;
    this.seek((this.idx < 0 ? -1 : this.idx) + 1);
    if (this.idx >= this.count - 1) {
      this.pause();
      return;
    }
    const m = this.currentMilestone ? MILESTONE_HOLD : 1;
    this.timer = setTimeout(() => this.tick(), (BASE_MS * m) / this.speed);
  }
}
