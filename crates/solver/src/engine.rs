//! The instrumented search engine: a DPLL-style decide → propagate →
//! conflict → backtrack loop over digit domains. Every step is recorded as a
//! `TraceEvent` so the frontend can replay the solver's reasoning.

use crate::domain::Domains;
use crate::feedback::Learned;
use crate::rules::{Prune, Rule};
use crate::rng::SplitMix64;
use crate::trace::{Stats, TraceEvent};

/// Anything the engine enforces: a puzzle rule or a constraint learned from
/// guess feedback. Both prune domains and check codes the same way.
#[derive(Clone, Debug)]
pub enum Constraint {
    Rule(Rule),
    Learned(Learned),
}

impl Constraint {
    pub fn description(&self) -> String {
        match self {
            Constraint::Rule(r) => r.description(),
            Constraint::Learned(l) => l.description(),
        }
    }

    pub fn short_label(&self) -> String {
        match self {
            Constraint::Rule(r) => r.short_label(),
            Constraint::Learned(l) => l.short_label(),
        }
    }

    pub fn is_learned(&self) -> bool {
        matches!(self, Constraint::Learned(_))
    }

    pub fn check(&self, code: &[u8; 6]) -> Result<(), String> {
        match self {
            Constraint::Rule(r) => r.check(code),
            Constraint::Learned(l) => l.check(code),
        }
    }

    pub fn propagate(&self, doms: &Domains) -> Result<Vec<Prune>, String> {
        match self {
            Constraint::Rule(r) => r.propagate(doms),
            Constraint::Learned(l) => l.propagate(doms),
        }
    }
}

pub struct SearchOutcome {
    pub solution: Option<[u8; 6]>,
    pub trace: Vec<TraceEvent>,
    pub stats: Stats,
}

struct Ctx<'a> {
    constraints: &'a [Constraint],
    trace: Vec<TraceEvent>,
    rng: SplitMix64,
    cap: usize,
    suppressed: u32,
    stats: Stats,
}

impl Ctx<'_> {
    /// Record an event unless the trace is at capacity. Milestone events
    /// (candidates, unsat) are always kept so the story stays coherent.
    fn emit(&mut self, ev: TraceEvent) {
        let vital = matches!(
            ev,
            TraceEvent::Start { .. } | TraceEvent::CandidateFound { .. } | TraceEvent::Unsatisfiable {}
        );
        if vital || self.trace.len() < self.cap {
            self.trace.push(ev);
        } else {
            self.suppressed += 1;
        }
    }
}

/// Find one code satisfying all constraints, recording the full reasoning
/// trace. `seed` randomizes value ordering so reruns explore differently;
/// `cap` bounds the trace length (the search itself always runs to the end).
pub fn solve(constraints: &[Constraint], seed: u64, cap: usize) -> SearchOutcome {
    let mut ctx = Ctx {
        constraints,
        trace: vec![],
        rng: SplitMix64::new(seed),
        cap,
        suppressed: 0,
        stats: Stats::default(),
    };
    ctx.emit(TraceEvent::Start {
        constraints: constraints.iter().map(|c| c.short_label()).collect(),
    });

    let solution = search(&mut ctx, Domains::full(), 0);

    if solution.is_none() {
        ctx.emit(TraceEvent::Unsatisfiable {});
    }
    if ctx.suppressed > 0 {
        let n = ctx.suppressed;
        ctx.trace.push(TraceEvent::Summarized { suppressed: n });
    }
    SearchOutcome {
        solution,
        trace: ctx.trace,
        stats: ctx.stats,
    }
}

/// Run all constraint propagators to a fixpoint.
/// Returns false when a conflict was hit (already recorded in the trace).
fn propagate_fixpoint(ctx: &mut Ctx, doms: &mut Domains, level: u32) -> bool {
    loop {
        let mut changed = false;
        for (ci, con) in ctx.constraints.iter().enumerate() {
            let prunes = match con.propagate(doms) {
                Ok(p) => p,
                Err(reason) => {
                    ctx.stats.conflicts += 1;
                    ctx.emit(TraceEvent::Conflict {
                        level,
                        constraint: Some(ci),
                        pos: None,
                        reason,
                    });
                    return false;
                }
            };
            for p in prunes {
                // Another prune this pass may have removed some digits already.
                let live: Vec<u8> = p
                    .digits
                    .iter()
                    .copied()
                    .filter(|d| doms.0[p.pos].contains(*d))
                    .collect();
                if live.is_empty() {
                    continue;
                }
                let was_open = doms.0[p.pos].count() > 1;
                for d in &live {
                    doms.0[p.pos].remove(*d);
                }
                changed = true;
                ctx.stats.prunes += 1;
                ctx.stats.pruned_digits += live.len() as u32;
                ctx.emit(TraceEvent::Prune {
                    level,
                    constraint: ci,
                    pos: p.pos,
                    digits: live,
                    reason: p.reason,
                });
                if doms.0[p.pos].is_empty() {
                    ctx.stats.conflicts += 1;
                    ctx.emit(TraceEvent::Conflict {
                        level,
                        constraint: Some(ci),
                        pos: Some(p.pos),
                        reason: format!(
                            "no possible digit is left for position {}",
                            p.pos + 1
                        ),
                    });
                    return false;
                }
                if was_open {
                    if let Some(d) = doms.0[p.pos].single() {
                        ctx.stats.implications += 1;
                        ctx.emit(TraceEvent::Implied {
                            level,
                            constraint: ci,
                            pos: p.pos,
                            digit: d,
                        });
                    }
                }
            }
        }
        if !changed {
            return true;
        }
    }
}

fn search(ctx: &mut Ctx, mut doms: Domains, level: u32) -> Option<[u8; 6]> {
    ctx.stats.max_depth = ctx.stats.max_depth.max(level);
    if !propagate_fixpoint(ctx, &mut doms, level) {
        return None;
    }

    if let Some(code) = doms.all_assigned() {
        // Propagators are deliberately incomplete (e.g. TotalMatches only
        // prunes in special cases), so a fully assigned state still gets a
        // final exact check before it counts as a candidate.
        for (ci, con) in ctx.constraints.iter().enumerate() {
            if let Err(reason) = con.check(&code) {
                ctx.stats.conflicts += 1;
                ctx.emit(TraceEvent::Conflict {
                    level,
                    constraint: Some(ci),
                    pos: None,
                    reason: format!(
                        "the completed candidate {} fails a final check: {}",
                        code.iter().map(|d| d.to_string()).collect::<String>(),
                        reason
                    ),
                });
                return None;
            }
        }
        ctx.emit(TraceEvent::CandidateFound {
            level,
            code: code.to_vec(),
        });
        return Some(code);
    }

    // Branch on the most constrained open position (fewest remaining digits).
    let pos = (0..6)
        .filter(|p| doms.0[*p].count() > 1)
        .min_by_key(|p| doms.0[*p].count())
        .expect("some position must be open if not all assigned");

    let mut digits: Vec<u8> = doms.0[pos].iter().collect();
    ctx.rng.shuffle(&mut digits);
    let options = digits.len();

    for d in digits {
        ctx.stats.decisions += 1;
        ctx.emit(TraceEvent::Decide {
            level: level + 1,
            pos,
            digit: d,
            why: format!(
                "position {} has the fewest possibilities left ({options}); trying {d}",
                pos + 1
            ),
        });
        let mut child = doms;
        child.assign(pos, d);
        if let Some(code) = search(ctx, child, level + 1) {
            return Some(code);
        }
        ctx.stats.backtracks += 1;
        ctx.emit(TraceEvent::Backtrack {
            from_level: level + 1,
            to_level: level,
            pos,
            digit: d,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feedback::{compute_feedback, learn, GuessFeedback};
    use crate::rules::{int_to_code, sample_rules};

    fn rules_to_constraints(rules: &[Rule]) -> Vec<Constraint> {
        rules.iter().cloned().map(Constraint::Rule).collect()
    }

    #[test]
    fn solves_simple_rules() {
        let cons = rules_to_constraints(&[
            Rule::SumEquals { target: 21 },
            Rule::MaxRepeat2,
            Rule::ContainsDigit { digit: 3 },
        ]);
        let out = solve(&cons, 1, 100_000);
        let code = out.solution.expect("should find a solution");
        for c in &cons {
            assert!(c.check(&code).is_ok());
        }
        assert!(matches!(out.trace.first(), Some(TraceEvent::Start { .. })));
        assert!(out
            .trace
            .iter()
            .any(|e| matches!(e, TraceEvent::CandidateFound { .. })));
    }

    #[test]
    fn detects_unsatisfiable() {
        let cons = rules_to_constraints(&[
            Rule::ContainsDigit { digit: 7 },
            Rule::ExcludesDigit { digit: 7 },
        ]);
        let out = solve(&cons, 1, 100_000);
        assert!(out.solution.is_none());
        assert!(out
            .trace
            .iter()
            .any(|e| matches!(e, TraceEvent::Unsatisfiable {})));
    }

    #[test]
    fn random_rule_triples_solvable_or_provably_not() {
        // Every sampled triple must terminate; solutions must satisfy all rules.
        let mut rng = SplitMix64::new(555);
        for i in 0..200 {
            let rules = sample_rules(&mut rng);
            let cons = rules_to_constraints(&rules);
            let out = solve(&cons, i, 10_000);
            if let Some(code) = out.solution {
                for r in &rules {
                    assert!(
                        r.check(&code).is_ok(),
                        "solution {code:?} violates {r:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn different_seeds_can_find_different_solutions() {
        let cons = rules_to_constraints(&[Rule::SumEquals { target: 30 }]);
        let a = solve(&cons, 1, 10_000).solution.unwrap();
        let b = solve(&cons, 2, 10_000).solution.unwrap();
        let c = solve(&cons, 3, 10_000).solution.unwrap();
        // Not guaranteed pairwise distinct, but three identical results would
        // mean the seed isn't doing anything.
        assert!(a != b || b != c, "seeds appear to have no effect");
    }

    /// The full crack loop: guess, get feedback, learn, repeat.
    fn crack(secret: [u8; 6], rules: &[Rule], seed: u64, max_guesses: usize) -> Option<usize> {
        let mut cons = rules_to_constraints(rules);
        for round in 0..max_guesses {
            let out = solve(&cons, seed + round as u64, 1_000);
            let guess = out.solution?;
            let (exact, partial) = compute_feedback(&secret, &guess);
            if exact == 6 {
                return Some(round + 1);
            }
            let fb = GuessFeedback {
                guess: guess.to_vec(),
                exact,
                partial,
            };
            for l in learn(&fb) {
                cons.push(Constraint::Learned(l));
            }
        }
        None
    }

    #[test]
    fn cracks_random_codes_quickly() {
        let mut rng = SplitMix64::new(31337);
        let mut total_guesses = 0usize;
        let mut runs = 0usize;
        for i in 0..150 {
            let rules = sample_rules(&mut rng);
            // Find a valid secret the way a user would: any code passing all rules.
            let cons = rules_to_constraints(&rules);
            let secret = match solve(&cons, 900_000 + i, 1_000).solution {
                Some(s) => s,
                None => continue, // unsatisfiable triple; generator would reroll
            };
            let guesses = crack(secret, &rules, i, 30)
                .unwrap_or_else(|| panic!("failed to crack {secret:?} under rules {rules:?}"));
            total_guesses += guesses;
            runs += 1;
        }
        assert!(runs > 100, "too many unsatisfiable triples: {runs}");
        let avg = total_guesses as f64 / runs as f64;
        assert!(
            avg < 10.0,
            "average guesses too high: {avg:.2} over {runs} runs"
        );
    }

    #[test]
    fn trace_cap_is_respected() {
        let cons = rules_to_constraints(&[Rule::SumEquals { target: 27 }]);
        let out = solve(&cons, 7, 10);
        // cap + vital events + possible summarize marker
        assert!(out.trace.len() <= 14, "trace len {}", out.trace.len());
    }
}
