// The implication graph: one column per decision level. Amber = the decision
// (guess) opening that level, aqua = assignments deduced during that level's
// propagation, red = the contradiction that killed the branch. Edge labels
// name the responsible constraint, in that constraint's color.

import { constraintColor } from './timeline.js';

const NS = 'http://www.w3.org/2000/svg';
const COLW = 118;
const NW = 84;  // node width
const NH = 26;  // node height
const TOPY = 34;

export class Graph {
  constructor(mount) {
    this.mount = mount;
    this.lastTrail = null;
  }

  update(moment, roundInfo) {
    if (moment.trail === this.lastTrail && this.lastMoment?.kind === moment.kind) return;
    this.lastTrail = moment.trail;
    this.lastMoment = moment;

    const trail = moment.trail ?? [];
    const constraints = roundInfo?.constraints ?? [];
    const short = (ci) => constraints[ci]?.short ?? `c${ci}`;

    const svg = document.createElementNS(NS, 'svg');

    if (trail.length === 0) {
      svg.setAttribute('viewBox', '0 0 400 80');
      const t = document.createElementNS(NS, 'text');
      t.setAttribute('class', 'ig-empty');
      t.setAttribute('x', 200);
      t.setAttribute('y', 44);
      t.textContent = 'Waiting for the next search round…';
      svg.appendChild(t);
      this.mount.replaceChildren(svg);
      return;
    }

    const defs = document.createElementNS(NS, 'defs');
    defs.innerHTML =
      '<marker id="ig-arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0 L8 4 L0 8 z" fill="var(--muted)"/></marker>';
    svg.appendChild(defs);

    let maxRows = 1;
    trail.forEach((lvl) => {
      maxRows = Math.max(maxRows, 1 + lvl.implications.length + (lvl.conflict ? 1 : 0));
    });
    const width = Math.max(trail.length * COLW + 30, 380);
    const height = TOPY + maxRows * (NH + 22) + 30;
    svg.setAttribute('viewBox', `0 0 ${width} ${height}`);
    svg.style.maxHeight = '420px';

    const nodeBox = (x, y, cls, label) => {
      const g = document.createElementNS(NS, 'g');
      g.setAttribute('class', `ig-node ${cls}`);
      const r = document.createElementNS(NS, 'rect');
      r.setAttribute('x', x - NW / 2);
      r.setAttribute('y', y - NH / 2);
      r.setAttribute('width', NW);
      r.setAttribute('height', NH);
      r.setAttribute('rx', 6);
      const t = document.createElementNS(NS, 'text');
      t.setAttribute('x', x);
      t.setAttribute('y', y + 1);
      t.textContent = label;
      g.appendChild(r);
      g.appendChild(t);
      svg.appendChild(g);
      return { x, y };
    };

    const edge = (a, b, label, color) => {
      const p = document.createElementNS(NS, 'path');
      const midx = (a.x + b.x) / 2;
      p.setAttribute(
        'd',
        `M ${a.x} ${a.y + NH / 2} C ${a.x} ${a.y + 30}, ${midx} ${b.y - 30}, ${b.x} ${b.y - NH / 2 - 2}`
      );
      p.setAttribute('class', 'ig-edge');
      svg.appendChild(p);
      if (label) {
        const t = document.createElementNS(NS, 'text');
        t.setAttribute('class', 'ig-edge-label');
        t.setAttribute('x', midx);
        t.setAttribute('y', (a.y + b.y) / 2 + 4);
        t.setAttribute('fill', color ?? 'var(--muted)');
        t.textContent = label;
        svg.appendChild(t);
      }
    };

    trail.forEach((lvl, li) => {
      const x = 24 + COLW / 2 + li * COLW;

      const lvlLabel = document.createElementNS(NS, 'text');
      lvlLabel.setAttribute('class', 'ig-level-label');
      lvlLabel.setAttribute('x', x);
      lvlLabel.setAttribute('y', 16);
      lvlLabel.textContent = lvl.root ? 'givens' : `level ${li}`;
      svg.appendChild(lvlLabel);

      const head = lvl.root
        ? nodeBox(x, TOPY + NH / 2, 'decide', 'RULES')
        : nodeBox(x, TOPY + NH / 2, 'decide', `p${lvl.pos + 1} = ${lvl.digit}`);

      let y = TOPY + NH / 2;
      lvl.implications.forEach((imp) => {
        y += NH + 22;
        const n = nodeBox(x, y, 'implied', `p${imp.pos + 1} = ${imp.digit}`);
        edge(head, n, short(imp.constraint), constraintColor(imp.constraint));
      });

      if (lvl.conflict) {
        y += NH + 22;
        const n = nodeBox(x, y, 'conflict', '⊥ conflict');
        edge(
          head,
          n,
          lvl.conflict.constraint != null ? short(lvl.conflict.constraint) : '',
          lvl.conflict.constraint != null
            ? constraintColor(lvl.conflict.constraint)
            : 'var(--conflict)'
        );
      }
    });

    this.mount.replaceChildren(svg);
  }
}
