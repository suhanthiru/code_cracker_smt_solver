// The scrolling "inner monologue": one line per moment, tagged and colored by
// what kind of step it was. Appends incrementally while playing forward;
// rebuilds the window when the user scrubs.

const WINDOW = 120; // max rendered entries

export class Narrator {
  constructor(mount, moments) {
    this.mount = mount;
    this.moments = moments;
    this.renderedUpTo = -1;
  }

  reset() {
    this.mount.replaceChildren();
    this.renderedUpTo = -1;
  }

  entry(m, current) {
    const div = document.createElement('div');
    div.className = 'n-item' + (m.milestone ? ' milestone' : '') + (current ? ' current' : '');
    if (m.color) div.style.setProperty('--nc', m.color);
    const tag = document.createElement('span');
    tag.className = 'n-tag';
    tag.textContent = m.tag;
    const body = document.createElement('span');
    body.textContent = m.text;
    div.appendChild(tag);
    div.appendChild(body);
    div.dataset.idx = m.index;
    return div;
  }

  update(idx) {
    if (idx === this.renderedUpTo) return;
    if (idx === this.renderedUpTo + 1) {
      // Fast path: append one entry.
      const prev = this.mount.lastElementChild;
      if (prev) prev.classList.remove('current');
      this.mount.appendChild(this.entry(this.moments[idx], true));
      while (this.mount.childElementCount > WINDOW) {
        this.mount.firstElementChild.remove();
      }
    } else {
      // Scrub: rebuild the window ending at idx.
      const start = Math.max(0, idx - WINDOW + 1);
      const frag = document.createDocumentFragment();
      for (let i = start; i <= idx; i++) {
        frag.appendChild(this.entry(this.moments[i], i === idx));
      }
      this.mount.replaceChildren(frag);
    }
    this.renderedUpTo = idx;
    this.mount.scrollTop = this.mount.scrollHeight;
  }
}
