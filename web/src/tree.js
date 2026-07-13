// The search tree: decisions branch, conflicts cap dead branches, the
// successful path lights up green. Rendered per round, filtered to the
// current replay position, with a classic "leaves get columns, parents
// center over children" layout.

const NS = 'http://www.w3.org/2000/svg';
const R = 13; // node radius
const XGAP = 34;
const YGAP = 50;

export class Tree {
  constructor(mount, treeNodes) {
    this.mount = mount;
    this.nodes = treeNodes;
    this.lastKey = null;
  }

  update(moment) {
    const key = `${moment.round}:${moment.treeLen}:${moment.currentNode}:${moment.index}`;
    if (key === this.lastKey) return;
    this.lastKey = key;

    const idx = moment.index;
    const visible = this.nodes.filter(
      (n) => n.round === moment.round && n.createdAt <= idx
    );
    if (visible.length === 0) {
      this.mount.replaceChildren();
      return;
    }
    const visSet = new Set(visible.map((n) => n.id));

    // Layout: post-order leaf counting.
    const xs = new Map();
    const depth = new Map();
    let nextLeafX = 0;
    const root = visible.find((n) => n.kind === 'root');
    const assign = (id, d) => {
      const node = this.nodes[id];
      depth.set(id, d);
      const kids = node.children.filter((c) => visSet.has(c));
      if (kids.length === 0) {
        xs.set(id, nextLeafX++);
        return;
      }
      for (const k of kids) assign(k, d + 1);
      const first = xs.get(kids[0]);
      const last = xs.get(kids[kids.length - 1]);
      xs.set(id, (first + last) / 2);
    };
    assign(root.id, 0);

    const maxDepth = Math.max(...depth.values());
    const width = Math.max((nextLeafX - 1) * XGAP + 60, 320);
    const height = maxDepth * YGAP + 70;
    const px = (id) => 30 + xs.get(id) * XGAP;
    const py = (id) => 34 + depth.get(id) * YGAP;

    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', `0 0 ${width} ${height}`);
    svg.style.maxHeight = '420px';

    // Edges first (under nodes).
    for (const n of visible) {
      if (n.parent == null || !visSet.has(n.parent)) continue;
      const path = document.createElementNS(NS, 'path');
      const x1 = px(n.parent), y1 = py(n.parent) + R;
      const x2 = px(n.id), y2 = py(n.id) - R;
      path.setAttribute('d', `M ${x1} ${y1} C ${x1} ${y1 + 18}, ${x2} ${y2 - 18}, ${x2} ${y2}`);
      let cls = 'tree-edge';
      if (n.solvedAt <= idx) cls += ' solved';
      else if (this.onCurrentPath(n, moment)) cls += ' on-path';
      path.setAttribute('class', cls);
      svg.appendChild(path);
    }

    for (const n of visible) {
      const g = document.createElementNS(NS, 'g');
      let cls = 'tree-node ' + n.kind;
      if (n.kind === 'decide') {
        if (n.solvedAt <= idx) cls += ' solved';
        else if (n.failedAt <= idx) cls += ' failed';
        else cls += ' active';
      }
      if (n.id === moment.currentNode) cls += ' current';
      g.setAttribute('class', cls);

      const c = document.createElementNS(NS, 'circle');
      c.setAttribute('cx', px(n.id));
      c.setAttribute('cy', py(n.id));
      c.setAttribute('r', R);
      g.appendChild(c);

      const t = document.createElementNS(NS, 'text');
      t.setAttribute('x', px(n.id));
      t.setAttribute('y', py(n.id) + 1);
      t.textContent =
        n.kind === 'root' ? '★' : n.kind === 'conflict' ? '✕' : `${n.digit}`;
      g.appendChild(t);

      if (n.kind === 'decide') {
        const lbl = document.createElementNS(NS, 'text');
        lbl.setAttribute('class', 'tree-label');
        lbl.setAttribute('x', px(n.id));
        lbl.setAttribute('y', py(n.id) - R - 5);
        lbl.textContent = `p${n.pos + 1}`;
        g.appendChild(lbl);
      }
      svg.appendChild(g);
    }

    this.mount.replaceChildren(svg);
  }

  onCurrentPath(node, moment) {
    // Walk from the current node to the root; is `node` on that path?
    let cur = moment.currentNode;
    while (cur != null) {
      if (cur === node.id) return true;
      cur = this.nodes[cur].parent;
    }
    return false;
  }
}
