// App orchestration: three phases (rules → code entry → cracking theater).
// The Rust/WASM solver does all reasoning; this file only renders its story.

import init, { generate_puzzle, check_code, crack_step, feedback_for } from './pkg/solver.js';
import { buildTimeline, constraintColor } from './timeline.js';
import { Player } from './replay.js';
import { Grid } from './grid.js';
import { Tree } from './tree.js';
import { Graph } from './graph.js';
import { Narrator } from './narrator.js';

const $ = (id) => document.getElementById(id);
const fmt = (n) => n.toLocaleString('en-US');

let puzzle = null;
let secret = null;
let timeline = null;
let player = null;
let grid, tree, graph, narrator;
let renderedGuessCount = -1;
let renderedChipsRound = -1;
let crackedShown = false;

// ---------- boot ----------
await init();
$('loading').hidden = true;
newPuzzle();
showPhase('rules');
wireStaticControls();

// ---------- phases ----------
function showPhase(name) {
  for (const p of ['rules', 'code', 'crack']) {
    $(`phase-${p}`).hidden = p !== name;
  }
  window.scrollTo({ top: 0 });
}

function newPuzzle() {
  const seed = (Math.random() * 0xffffffff) >>> 0;
  puzzle = generate_puzzle(seed);
  renderRuleCards($('rule-cards'), null);
  renderFunnel();
  renderRulesCrosscheck();
  buildDigitInputs();
  renderVerdicts();
}

// ---------- phase 1: rules ----------
function renderRuleCards(mount, verdicts) {
  mount.replaceChildren(
    ...puzzle.rules.map((r, i) => {
      const card = document.createElement('div');
      card.className = 'rule-card';
      card.style.setProperty('--rc', constraintColor(i));
      const chip = document.createElement('span');
      chip.className = 'chip';
      chip.style.setProperty('--cc', constraintColor(i));
      chip.textContent = `Rule ${i + 1} · ${r.short}`;
      const p = document.createElement('p');
      p.textContent = r.description;
      card.appendChild(chip);
      card.appendChild(p);
      if (verdicts) {
        const v = verdicts[i];
        card.classList.add(v.pass ? 'pass' : 'fail');
        const line = document.createElement('div');
        line.className = 'verdict';
        const mark = document.createElement('span');
        mark.className = 'mark';
        mark.textContent = v.pass ? '✓' : '✗';
        const detail = document.createElement('span');
        detail.textContent = v.pass ? 'satisfied' : v.detail;
        line.appendChild(mark);
        line.appendChild(detail);
        card.appendChild(line);
      }
      return card;
    })
  );
}

function renderFunnel() {
  // Ordinal blue ramp (light→dark with the funnel narrowing).
  const ramp = ['#6da7ec', '#3987e5', '#256abf', '#184f95'];
  const rows = [
    { label: 'All 6-digit codes', v: puzzle.total_space },
    ...puzzle.rules.map((r, i) => ({
      label: `+ ${r.short}`,
      v: puzzle.funnel[i],
    })),
  ];
  $('funnel').replaceChildren(
    ...rows.map((row, i) => {
      const div = document.createElement('div');
      div.className = 'funnel-row';
      const pct = (row.v / puzzle.total_space) * 100;
      div.innerHTML = `
        <span class="funnel-label"></span>
        <span class="funnel-bar-track"><span class="funnel-bar" style="width:${Math.max(pct, 0.4)}%; background:${ramp[i]}"></span></span>
        <span class="funnel-count">${fmt(row.v)}<span class="funnel-pct">${pct >= 10 ? pct.toFixed(0) : pct.toFixed(2)}%</span></span>`;
      div.querySelector('.funnel-label').textContent = row.label;
      return div;
    })
  );
}

function crosscheckLine(mount, report, message) {
  mount.replaceChildren();
  const badge = document.createElement('span');
  badge.className = 'badge ' + (report.sat ? 'ok' : 'bad');
  badge.textContent = report.sat ? 'varisat: SAT ✓' : 'varisat: UNSAT ✗';
  const text = document.createElement('span');
  text.textContent = `${message} (${fmt(report.num_vars)} boolean variables, ${fmt(report.num_clauses)} clauses)`;
  mount.appendChild(badge);
  mount.appendChild(text);
}

function renderRulesCrosscheck() {
  crosscheckLine(
    $('rules-crosscheck'),
    puzzle.crosscheck,
    'An independent industrial SAT solver confirms: codes satisfying all three rules exist.'
  );
  $('cnf-sample').textContent =
    puzzle.crosscheck.sample_clauses.join('\n') +
    `\n… and ${fmt(puzzle.crosscheck.num_clauses - puzzle.crosscheck.sample_clauses.length)} more clauses`;
}

// ---------- phase 2: code entry ----------
function buildDigitInputs() {
  const mount = $('digit-inputs');
  mount.replaceChildren();
  for (let i = 0; i < 6; i++) {
    const input = document.createElement('input');
    input.type = 'text';
    input.inputMode = 'numeric';
    input.maxLength = 1;
    input.autocomplete = 'off';
    input.addEventListener('input', () => {
      input.value = input.value.replace(/\D/g, '').slice(0, 1);
      if (input.value && i < 5) mount.children[i + 1].focus();
      renderVerdicts();
    });
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Backspace' && !input.value && i > 0) mount.children[i - 1].focus();
    });
    mount.appendChild(input);
  }
}

function currentCode() {
  return [...$('digit-inputs').children].map((i) => i.value).join('');
}

function renderVerdicts() {
  const code = currentCode();
  const status = $('entry-status');
  const lock = $('btn-lock');
  if (code.length < 6) {
    renderRuleCards($('verdict-cards'), null);
    status.className = 'entry-status';
    status.textContent = `${code.length} / 6 digits`;
    lock.disabled = true;
    return;
  }
  const res = check_code(code, puzzle.rules.map((r) => r.rule));
  renderRuleCards($('verdict-cards'), res.per_rule);
  if (res.accepted) {
    status.className = 'entry-status ok';
    status.textContent = '✓ Code accepted — all three rules pass. It can be your password.';
  } else {
    const failing = res.per_rule.filter((v) => !v.pass).length;
    status.className = 'entry-status bad';
    status.textContent = `✗ Rejected — ${failing} rule${failing === 1 ? '' : 's'} violated. This code cannot be the password.`;
  }
  lock.disabled = !res.accepted;
}

// ---------- phase 3: cracking ----------
function startCrack() {
  secret = currentCode();
  const btn = $('btn-lock');
  btn.textContent = 'The solver is thinking…';
  btn.disabled = true;
  // Let the button repaint before the (synchronous) WASM solving burst.
  setTimeout(() => {
    try {
      const t0 = performance.now();
      timeline = buildTimeline({
        rules: puzzle.rules.map((r) => r.rule),
        secret,
        seed: (Math.random() * 0x7fffffff) >>> 0,
        crackStep: (input) => crack_step(input),
        feedbackFor: (s, g) => feedback_for(s, g),
      });
      console.log(
        `timeline built: ${timeline.moments.length} moments in ${Math.round(performance.now() - t0)}ms`
      );
      openTheater();
    } catch (e) {
      console.error('crack failed:', e);
      $('entry-status').className = 'entry-status bad';
      $('entry-status').textContent = 'Something went wrong while solving — see the console.';
    } finally {
      btn.textContent = '🔒 Lock it in — let the solver crack it';
      btn.disabled = false;
    }
  }, 30);
}

function openTheater() {
  const { moments, treeNodes } = timeline;
  crackedShown = false;
  renderedGuessCount = -1;
  renderedChipsRound = -1;
  $('crack-title').textContent = 'The solver is thinking…';
  document.querySelector('.cracked-banner')?.remove();
  $('guess-history').replaceChildren();

  grid = new Grid($('grid-mount'));
  tree = new Tree($('tree-mount'), treeNodes);
  graph = new Graph($('graph-mount'));
  narrator = new Narrator($('narration'), moments);
  narrator.reset();

  buildStatTiles();

  player?.pause();
  player = new Player(moments.length, onMoment);
  player.onPlayState = (playing) => {
    $('btn-play').textContent = playing ? '⏸' : '▶';
  };
  $('scrub').max = moments.length - 1;
  $('scrub').value = 0;

  showPhase('crack');
  player.play();
}

function onMoment(idx) {
  const m = timeline.moments[idx];
  player.currentMilestone = m.milestone;
  const roundInfo = timeline.rounds[m.round];

  grid.update(m);
  tree.update(m);
  graph.update(m, roundInfo);
  narrator.update(idx);
  updateStatTiles(m.stats);

  $('scrub').value = idx;
  $('progress-text').textContent = `${fmt(idx + 1)} / ${fmt(timeline.moments.length)} · guess ${m.round}`;

  if (m.round !== renderedChipsRound && roundInfo) {
    renderedChipsRound = m.round;
    renderChips(roundInfo.constraints);
    renderCrackCrosscheck(roundInfo);
  }

  const guessCount = countGuesses(idx);
  if (guessCount !== renderedGuessCount) {
    renderedGuessCount = guessCount;
    renderGuessHistory(idx);
  }

  if (m.kind === 'cracked' && !crackedShown) {
    crackedShown = true;
    showCrackedBanner(m);
  }
  if (m.kind !== 'cracked' && crackedShown && idx < m.index) {
    // Scrubbed back before the ending; keep the banner, it's a summary.
  }
}

function countGuesses(idx) {
  let n = 0;
  for (let i = 0; i <= idx; i++) {
    if (timeline.moments[i].kind === 'guess') n++;
  }
  return n;
}

function buildStatTiles() {
  const defs = [
    ['guesses', 'guesses'],
    ['decisions', 'decisions'],
    ['implications', 'deductions'],
    ['prunes', 'prunings'],
    ['conflicts', 'conflicts'],
    ['backtracks', 'backtracks'],
  ];
  $('stats-row').replaceChildren(
    ...defs.map(([key, label]) => {
      const tile = document.createElement('div');
      tile.className = 'stat-tile';
      tile.innerHTML = `<div class="v" data-stat="${key}">0</div><div class="k">${label}</div>`;
      return tile;
    })
  );
}

function updateStatTiles(stats) {
  for (const el of document.querySelectorAll('[data-stat]')) {
    el.textContent = fmt(stats[el.dataset.stat] ?? 0);
  }
}

function renderChips(constraints) {
  $('constraint-chips').replaceChildren(
    ...constraints.map((c, i) => {
      const chip = document.createElement('span');
      chip.className = 'chip';
      chip.style.setProperty('--cc', constraintColor(i));
      chip.textContent = (c.learned ? '🧠 ' : '') + c.short;
      chip.title = c.description;
      return chip;
    })
  );
}

function renderGuessHistory(idx) {
  const rows = [];
  for (const m of timeline.moments) {
    if (m.index > idx) break;
    if (m.kind !== 'guess') continue;
    const row = document.createElement('div');
    row.className = 'guess-row' + (m.cracked ? ' cracked' : '');
    const num = document.createElement('span');
    num.className = 'gnum';
    num.textContent = `#${m.round}`;
    const digits = document.createElement('span');
    digits.className = 'guess-digits';
    for (const ch of m.guess) {
      const s = document.createElement('span');
      s.textContent = ch;
      digits.appendChild(s);
    }
    const pegs = document.createElement('span');
    pegs.className = 'pegs';
    for (let i = 0; i < m.exact; i++) {
      const p = document.createElement('span');
      p.className = 'peg exact';
      pegs.appendChild(p);
    }
    for (let i = 0; i < m.partial; i++) {
      const p = document.createElement('span');
      p.className = 'peg partial';
      pegs.appendChild(p);
    }
    const label = document.createElement('span');
    label.className = 'guess-fb-text';
    label.textContent = m.cracked
      ? 'cracked!'
      : `${m.exact} exact · ${m.partial} misplaced`;
    row.append(num, digits, pegs, label);
    rows.push(row);
  }
  $('guess-history').replaceChildren(...rows);
  $('guess-history').scrollTop = $('guess-history').scrollHeight;
}

function renderCrackCrosscheck(roundInfo) {
  const r = roundInfo.crosscheck;
  crosscheckLine(
    $('crack-crosscheck'),
    r,
    roundInfo.guess
      ? `varisat independently confirms guess ${roundInfo.guess} is consistent with every encoded constraint.`
      : 'varisat verdict on the current constraint set.'
  );
  $('crack-cnf-sample').textContent =
    r.sample_clauses.join('\n') +
    `\n… and ${fmt(r.num_clauses - r.sample_clauses.length)} more clauses`;
  $('cnf-skipped').textContent = r.skipped.length
    ? `Not encoded (kept out of CNF for size): ${r.skipped.length} shared-digit-count constraint${r.skipped.length === 1 ? '' : 's'}. The hand-written solver still enforces them — varisat checks the rest.`
    : '';
}

function showCrackedBanner(m) {
  $('crack-title').textContent = `Cracked: ${m.guess} — in ${m.round} guess${m.round === 1 ? '' : 'es'}`;
  const banner = document.createElement('div');
  banner.className = 'cracked-banner';
  const spaced = m.guess.split('').join(' ');
  banner.innerHTML = `<span class="big"></span><br>Your secret code, recovered from nothing but three rules and ${m.round - 1} round${m.round === 2 ? '' : 's'} of feedback — no peeking. Scrub the timeline to replay any part of the reasoning.`;
  banner.querySelector('.big').textContent = spaced;
  $('controls').before(banner);
}

// ---------- controls ----------
function wireStaticControls() {
  $('btn-reroll').addEventListener('click', newPuzzle);
  $('btn-to-code').addEventListener('click', () => {
    showPhase('code');
    $('digit-inputs').children[0].focus();
  });
  $('btn-back-rules').addEventListener('click', () => showPhase('rules'));
  $('btn-lock').addEventListener('click', startCrack);
  $('btn-restart').addEventListener('click', () => {
    player?.pause();
    newPuzzle();
    showPhase('rules');
  });

  $('btn-play').addEventListener('click', () => player?.toggle());
  $('btn-step-back').addEventListener('click', () => player?.step(-1));
  $('btn-step-fwd').addEventListener('click', () => player?.step(1));
  $('speed').addEventListener('change', (e) => player?.setSpeed(parseFloat(e.target.value)));
  $('scrub').addEventListener('input', (e) => {
    player?.pause();
    player?.seek(parseInt(e.target.value, 10));
  });

  document.querySelectorAll('.tab').forEach((tab) => {
    tab.addEventListener('click', () => {
      document.querySelectorAll('.tab').forEach((t) => t.classList.toggle('active', t === tab));
      for (const name of ['tree', 'graph', 'cnf']) {
        $(`tab-${name}`).hidden = tab.dataset.tab !== name;
      }
    });
  });

  document.addEventListener('keydown', (e) => {
    if ($('phase-crack').hidden || e.target.tagName === 'INPUT' || e.target.tagName === 'SELECT') return;
    if (e.key === ' ') {
      e.preventDefault();
      player?.toggle();
    } else if (e.key === 'ArrowRight') {
      player?.step(1);
    } else if (e.key === 'ArrowLeft') {
      player?.step(-1);
    }
  });
}
