// The 6×10 digit-domain grid: one column per code position, one row per
// digit. Cells gray out as the solver eliminates digits; the freshest
// eliminations flash red, deductions flash aqua, decisions get an amber ring,
// locked-in (singleton) positions fill blue.

const NS = 'http://www.w3.org/2000/svg';
const CW = 46; // cell width
const CH = 30; // cell height
const GAP = 6;
const TOP = 26;
const LEFT = 8;

export class Grid {
  constructor(mount) {
    const width = LEFT * 2 + 6 * CW + 5 * GAP;
    const height = TOP + 10 * (CH + 4) + 26;
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', `0 0 ${width} ${height}`);
    svg.setAttribute('role', 'img');
    svg.setAttribute('aria-label', 'Digit possibilities per code position');

    this.cells = [];
    for (let pos = 0; pos < 6; pos++) {
      const x = LEFT + pos * (CW + GAP);
      const label = document.createElementNS(NS, 'text');
      label.setAttribute('class', 'grid-poslabel');
      label.setAttribute('x', x + CW / 2);
      label.setAttribute('y', TOP - 10);
      label.textContent = `pos ${pos + 1}`;
      svg.appendChild(label);

      this.cells[pos] = [];
      for (let d = 0; d < 10; d++) {
        const g = document.createElementNS(NS, 'g');
        g.setAttribute('class', 'cell');
        const y = TOP + d * (CH + 4);
        const rect = document.createElementNS(NS, 'rect');
        rect.setAttribute('x', x);
        rect.setAttribute('y', y);
        rect.setAttribute('width', CW);
        rect.setAttribute('height', CH);
        rect.setAttribute('rx', 5);
        const text = document.createElementNS(NS, 'text');
        text.setAttribute('x', x + CW / 2);
        text.setAttribute('y', y + CH / 2 + 1);
        text.textContent = d;
        g.appendChild(rect);
        g.appendChild(text);
        svg.appendChild(g);
        this.cells[pos][d] = g;
      }

      const count = document.createElementNS(NS, 'text');
      count.setAttribute('class', 'grid-count');
      count.setAttribute('x', x + CW / 2);
      count.setAttribute('y', TOP + 10 * (CH + 4) + 14);
      svg.appendChild(count);
      this.counts = this.counts || [];
      this.counts[pos] = count;
    }
    mount.replaceChildren(svg);
  }

  /** Repaint from a moment: domain bitmasks + the event that just happened. */
  update(moment) {
    const doms = moment.domains;
    const ev = moment.kind === 'engine' ? moment.event : null;
    for (let pos = 0; pos < 6; pos++) {
      const dom = doms[pos];
      const single = (dom & (dom - 1)) === 0 && dom !== 0;
      for (let d = 0; d < 10; d++) {
        const alive = (dom >> d) & 1;
        let cls = 'cell';
        if (!alive) cls += ' dead';
        else if (single) cls += ' locked';
        if (ev) {
          if (ev.type === 'prune' && ev.pos === pos && ev.digits.includes(d)) {
            cls += ' flash-prune';
          } else if (ev.type === 'decide' && ev.pos === pos && ev.digit === d) {
            cls += ' flash-decide';
          } else if (ev.type === 'implied' && ev.pos === pos && ev.digit === d) {
            cls += ' flash-implied';
          }
        }
        this.cells[pos][d].setAttribute('class', cls);
      }
      const n = popcount(dom);
      this.counts[pos].textContent = n === 1 ? '✓' : `${n} left`;
    }
  }
}

function popcount(x) {
  let n = 0;
  while (x) {
    x &= x - 1;
    n++;
  }
  return n;
}
