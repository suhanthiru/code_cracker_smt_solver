# Code Breaker — a visual SAT/SMT solver

An educational web app that makes constraint solving *visible*. You set a
secret 6-digit code that must obey three randomly drawn rules; a solver
written from scratch in Rust (running in your browser as WebAssembly) then
cracks the code — and every internal step of its reasoning is animated and
narrated in plain English.

## How it works

1. **Rules** — the app samples 3 rules from a pool (digit sum, parity,
   forbidden/required digits, repeats, orderings …) and brute-force-verifies
   over all 1,000,000 codes that the triple is satisfiable, showing a funnel
   of how each rule carves down the keyspace.
2. **Your code** — you pick a code; each rule live-checks it and explains any
   violation. Only a rule-abiding code is accepted.
3. **The crack** — the solver knows *only the rules*, never your code. It runs
   a DPLL-style search (decide → propagate → conflict → backtrack) over digit
   domains, guesses a candidate, and receives Mastermind-style feedback (how
   many digits exactly right / right-but-misplaced). Each round of feedback is
   turned into **learned constraints** — the project's stand-in for CDCL
   clause learning — which visibly prune the search until the code is
   cornered, typically in well under 10 guesses.

Every decision, pruning, deduction, conflict and backtrack is emitted as a
trace event with a human-readable reason, then replayed in the UI:

- **Digit grid** — 6 positions × 10 digits; cells gray out as they're
  eliminated (red flash = pruned, aqua = deduced, amber ring = guessed,
  blue = locked).
- **Search tree** — decisions branch, conflicts cap dead branches, the
  successful path lights up green.
- **Implication graph** — which guess forced which deductions through which
  constraint, and where contradictions arose.
- **Narration** — the solver's "inner monologue", one plain-English sentence
  per step, with full play/pause/step/scrub/speed control.

### The varisat cross-check

The same puzzle is also encoded into raw boolean CNF clauses (one-hot digit
variables, a sequential DP encoding for the sum rule) and handed to
[varisat](https://github.com/jix/varisat) — a real industrial CDCL SAT solver,
also compiled to WASM — as an independent second opinion. The UI shows its
verdict and a sample of the raw clauses. (Shared-digit-count feedback
constraints are deliberately left out of the CNF encoding; the badge reports
this honestly.)

## Project layout

```
crates/solver/       Rust solver → WASM (wasm-bindgen)
  src/domain.rs        digit domains (bitmasks)
  src/rules.rs         rule pool: check + propagate with reasons
  src/engine.rs        instrumented DPLL-style search
  src/feedback.rs      Mastermind feedback → learned constraints
  src/cnf.rs           CNF encoding + varisat cross-check
  src/trace.rs         trace events; narrate.rs → English sentences
  src/lib.rs           WASM API: generate_puzzle / check_code / crack_step
web/                 Vite vanilla-JS frontend
  src/timeline.js      replays the trace into per-moment UI state
  src/grid.js …        the visualizations
```

## Development

Prereqs: Rust (with `wasm32-unknown-unknown` target), wasm-pack, Node.

```sh
# test the solver (release: tests brute-force the 1M keyspace)
cargo test --release

# build the WASM package
wasm-pack build crates/solver --target web --out-dir ../../web/src/pkg

# run the frontend
cd web && npm install && npm run dev
```

## Deploying to Render

The repo ships a `render.yaml` blueprint: a static site whose `build.sh`
installs rustup + wasm-pack, builds the WASM package, and bundles the site
with Vite into `web/dist`. Point Render at the repo and it does the rest —
there is no server component; everything runs client-side.
