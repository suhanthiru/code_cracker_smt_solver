// Builds the full replay timeline up front: runs the WASM solver round by
// round (guess → feedback → learn → guess…), and turns the raw trace events
// into "moments" that carry everything the visualizations need at that
// instant — domain snapshots, the search-tree state, the implication trail,
// cumulative stats and a narration line.

const FULL = 0x3ff;

export const EVENT_META = {
  start: { tag: 'round', color: 'var(--muted)', milestone: true },
  decide: { tag: 'decide', color: 'var(--decide)', milestone: false },
  prune: { tag: 'prune', color: null, milestone: false }, // colored by constraint
  implied: { tag: 'deduce', color: 'var(--implied)', milestone: false },
  conflict: { tag: 'conflict', color: 'var(--conflict)', milestone: false },
  backtrack: { tag: 'backtrack', color: 'var(--muted)', milestone: false },
  candidate_found: { tag: 'candidate', color: 'var(--good)', milestone: true },
  unsatisfiable: { tag: 'proof', color: 'var(--conflict)', milestone: true },
  summarized: { tag: 'fast-fwd', color: 'var(--muted)', milestone: false },
};

const RULE_COLORS = ['var(--rule-1)', 'var(--rule-2)', 'var(--rule-3)'];

export function constraintColor(index) {
  return index < 3 ? RULE_COLORS[index] : 'var(--learned)';
}

export function buildTimeline({ rules, secret, seed, crackStep, feedbackFor, maxRounds = 25 }) {
  const moments = [];
  const treeNodes = [];
  const rounds = []; // per round: { constraints, crosscheck, guess }

  let domains = new Uint16Array(6).fill(FULL);
  let domainStack = [];
  let trail = [];
  let nodeStack = [];
  let stats = { decisions: 0, prunes: 0, implications: 0, conflicts: 0, backtracks: 0, guesses: 0 };

  const snapshot = () => domains.slice();
  const statsSnap = () => ({ ...stats });

  function addNode(node) {
    node.id = treeNodes.length;
    node.children = [];
    node.failedAt = Infinity;
    node.solvedAt = Infinity;
    treeNodes.push(node);
    if (node.parent != null) treeNodes[node.parent].children.push(node.id);
    return node.id;
  }

  function pushMoment(m) {
    m.index = moments.length;
    m.domains = snapshot();
    m.trail = trail;
    m.treeLen = treeNodes.length;
    m.currentNode = nodeStack[nodeStack.length - 1] ?? null;
    m.stats = statsSnap();
    moments.push(m);
    return m;
  }

  const history = [];
  let prevConstraintCount = 0;

  for (let round = 1; round <= maxRounds; round++) {
    const out = crackStep({ rules, history, seed: (seed + round * 7919) >>> 0 });
    rounds[round] = {
      constraints: out.constraints,
      crosscheck: out.crosscheck,
      guess: out.guess ?? null,
    };

    // New knowledge since last round → a LEARN moment before the search.
    if (out.constraints.length > prevConstraintCount) {
      const fresh = out.constraints.slice(prevConstraintCount);
      pushMoment({
        kind: 'learned',
        round,
        tag: 'learn',
        color: 'var(--learned)',
        milestone: true,
        learned: fresh,
        text:
          `From that feedback the solver LEARNS ${fresh.length} new constraints it will enforce forever after: ` +
          fresh.map((c) => c.short).join(' · ') +
          '. Watch them prune the grid on the next search.',
      });
    }
    prevConstraintCount = out.constraints.length;

    // Fresh search state for this round.
    domains = new Uint16Array(6).fill(FULL);
    domainStack = [];
    trail = [{ root: true, implications: [], conflict: null }];
    const rootId = addNode({ kind: 'root', round, parent: null, createdAt: moments.length });
    nodeStack = [rootId];

    for (const step of out.steps) {
      processEngineStep(step, round);
    }

    if (!out.guess) {
      pushMoment({
        kind: 'stuck',
        round,
        tag: 'stuck',
        color: 'var(--conflict)',
        milestone: true,
        text: 'The solver proved the accumulated constraints admit no code at all. (This should be impossible when the feedback is truthful — it would mean the secret itself violates a learned constraint.)',
      });
      break;
    }

    const fb = feedbackFor(secret, out.guess);
    stats = { ...stats, guesses: stats.guesses + 1 };
    const cracked = fb.exact === 6;
    pushMoment({
      kind: 'guess',
      round,
      tag: `guess #${round}`,
      color: cracked ? 'var(--good)' : 'var(--decide)',
      milestone: true,
      guess: out.guess,
      exact: fb.exact,
      partial: fb.partial,
      cracked,
      text: cracked
        ? `The solver tries ${out.guess} — ALL SIX digits are exactly right. The code is cracked in ${round} ${round === 1 ? 'guess' : 'guesses'}!`
        : `The solver tries ${out.guess} as guess #${round}. Feedback: ${fb.exact} digit${fb.exact === 1 ? '' : 's'} exactly right, ${fb.partial} right-but-misplaced.`,
    });

    if (cracked) {
      pushMoment({
        kind: 'cracked',
        round,
        tag: 'cracked',
        color: 'var(--good)',
        milestone: true,
        guess: out.guess,
        text: `Done. Out of 1,000,000 possible codes, the solver needed ${round} guess${round === 1 ? '' : 'es'} — every wrong attempt was converted into constraints that carved the space down.`,
      });
      break;
    }

    history.push({
      guess: out.guess.split('').map(Number),
      exact: fb.exact,
      partial: fb.partial,
    });
  }

  return { moments, treeNodes, rounds };

  function processEngineStep(step, round) {
    const ev = step.event;
    const meta = EVENT_META[ev.type] ?? { tag: ev.type, color: null, milestone: false };
    const idx = moments.length;

    switch (ev.type) {
      case 'start':
        break;
      case 'decide': {
        domainStack.push(domains.slice());
        domains[ev.pos] = 1 << ev.digit;
        stats = { ...stats, decisions: stats.decisions + 1 };
        const id = addNode({
          kind: 'decide',
          round,
          parent: nodeStack[nodeStack.length - 1],
          pos: ev.pos,
          digit: ev.digit,
          createdAt: idx,
        });
        nodeStack.push(id);
        trail = [...trail, { pos: ev.pos, digit: ev.digit, implications: [], conflict: null }];
        break;
      }
      case 'prune': {
        for (const d of ev.digits) domains[ev.pos] &= ~(1 << d);
        stats = { ...stats, prunes: stats.prunes + 1 };
        break;
      }
      case 'implied': {
        stats = { ...stats, implications: stats.implications + 1 };
        const last = { ...trail[trail.length - 1] };
        last.implications = [
          ...last.implications,
          { pos: ev.pos, digit: ev.digit, constraint: ev.constraint },
        ];
        trail = [...trail.slice(0, -1), last];
        break;
      }
      case 'conflict': {
        stats = { ...stats, conflicts: stats.conflicts + 1 };
        const last = { ...trail[trail.length - 1] };
        last.conflict = { constraint: ev.constraint, reason: ev.reason };
        trail = [...trail.slice(0, -1), last];
        const parent = nodeStack[nodeStack.length - 1];
        addNode({
          kind: 'conflict',
          round,
          parent,
          constraint: ev.constraint,
          createdAt: idx,
        });
        break;
      }
      case 'backtrack': {
        stats = { ...stats, backtracks: stats.backtracks + 1 };
        domains = domainStack.pop() ?? new Uint16Array(6).fill(FULL);
        const failedId = nodeStack.pop();
        markFailed(failedId, idx);
        trail = trail.slice(0, -1);
        break;
      }
      case 'candidate_found': {
        // Light up the successful path.
        for (const id of nodeStack) {
          treeNodes[id].solvedAt = Math.min(treeNodes[id].solvedAt, idx);
        }
        break;
      }
      default:
        break;
    }

    pushMoment({
      kind: 'engine',
      round,
      event: ev,
      tag: ev.type === 'start' ? `round ${round}` : meta.tag,
      color:
        ev.type === 'prune' ? constraintColor(ev.constraint) : meta.color,
      milestone: meta.milestone,
      text: step.text,
    });
  }

  function markFailed(id, idx) {
    const node = treeNodes[id];
    if (!node || node.failedAt !== Infinity) return;
    node.failedAt = idx;
    // Conflict leaves fade with the branch they belong to.
    for (const c of node.children) {
      if (treeNodes[c].kind === 'conflict') treeNodes[c].failedAt = idx;
    }
  }
}
