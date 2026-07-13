//! CNF encoding of the puzzle for the varisat cross-check.
//!
//! The teaching solver in `engine.rs` reasons over digit domains. Here the
//! same puzzle is translated into raw boolean clauses and handed to varisat,
//! a real industrial CDCL SAT solver, as an independent second opinion.
//!
//! Encoding: one-hot. Variable `x[pos][d]` means "position pos holds digit d"
//! (60 variables), plus auxiliary variables for running sums and parities.
//! `TotalMatches` feedback constraints are NOT encoded (multiset counting is
//! disproportionately expensive in CNF); the cross-check is therefore run on
//! a relaxation, which is still sound for the direction we assert: any code
//! our solver accepts must satisfy the encoded subset.

use crate::feedback::Learned;
use crate::rules::Rule;
use serde::Serialize;
use varisat::{ExtendFormula, Lit, Solver};

/// DIMACS-style variable for "position `pos` holds digit `d`" (1-based).
fn x(pos: usize, d: u8) -> i32 {
    (pos * 10 + d as usize + 1) as i32
}

struct Encoder {
    clauses: Vec<Vec<i32>>,
    num_vars: usize,
    names: Vec<String>,
    skipped: Vec<String>,
    /// Clauses before this index are structural plumbing (the one-hot
    /// exactly-one blocks) — skipped by the human-readable sample.
    plumbing: usize,
}

impl Encoder {
    fn new() -> Self {
        let mut names = Vec::with_capacity(60);
        for pos in 0..6 {
            for d in 0..10 {
                names.push(format!("p{}={}", pos + 1, d));
            }
        }
        Encoder {
            clauses: vec![],
            num_vars: 60,
            names,
            skipped: vec![],
            plumbing: 0,
        }
    }

    fn new_var(&mut self, name: String) -> i32 {
        self.num_vars += 1;
        self.names.push(name);
        self.num_vars as i32
    }

    fn clause(&mut self, lits: Vec<i32>) {
        self.clauses.push(lits);
    }

    fn exactly_one(&mut self, lits: &[i32]) {
        self.clause(lits.to_vec());
        self.at_most_k(lits, 1);
    }

    /// Naive binomial encoding: forbid every (k+1)-subset being all true.
    fn at_most_k(&mut self, lits: &[i32], k: usize) {
        if k >= lits.len() {
            return;
        }
        for_each_subset(lits.len(), k + 1, &mut |idx| {
            self.clauses
                .push(idx.iter().map(|i| -lits[*i]).collect());
        });
    }

    /// Every (n-k+1)-subset must contain at least one true literal.
    fn at_least_k(&mut self, lits: &[i32], k: usize) {
        if k == 0 {
            return;
        }
        let size = lits.len() - k + 1;
        for_each_subset(lits.len(), size, &mut |idx| {
            self.clauses.push(idx.iter().map(|i| lits[*i]).collect());
        });
    }

    fn lit_name(&self, lit: i32) -> String {
        let name = &self.names[(lit.unsigned_abs() as usize) - 1];
        if lit < 0 {
            format!("¬{name}")
        } else {
            name.clone()
        }
    }

    fn clause_name(&self, clause: &[i32]) -> String {
        let parts: Vec<String> = clause.iter().map(|l| self.lit_name(*l)).collect();
        format!("({})", parts.join(" ∨ "))
    }
}

fn for_each_subset(n: usize, k: usize, f: &mut impl FnMut(&[usize])) {
    fn rec(start: usize, n: usize, k: usize, acc: &mut Vec<usize>, f: &mut impl FnMut(&[usize])) {
        if acc.len() == k {
            f(acc);
            return;
        }
        let needed = k - acc.len();
        for i in start..=(n - needed) {
            acc.push(i);
            rec(i + 1, n, k, acc, f);
            acc.pop();
        }
    }
    if k <= n {
        rec(0, n, k, &mut Vec::with_capacity(k), f);
    }
}

fn encode_rule(enc: &mut Encoder, rule: &Rule) {
    match rule {
        Rule::SumEquals { target } => {
            // DP over prefix sums: sum_vars[p][v] ⇔ digits 0..=p add up to v.
            // Forward implications + at-most-one per level pin the true
            // partial sum; a final unit clause demands the target.
            let mut prev: Vec<i32> = vec![];
            for p in 0..6 {
                let hi = 9 * (p + 1);
                let level: Vec<i32> = (0..=hi)
                    .map(|v| enc.new_var(format!("sum(p1..p{})={v}", p + 1)))
                    .collect();
                if p == 0 {
                    for d in 0..10u8 {
                        enc.clause(vec![-x(0, d), level[d as usize]]);
                    }
                } else {
                    for u in 0..prev.len() {
                        for d in 0..10u8 {
                            enc.clause(vec![-prev[u], -x(p, d), level[u + d as usize]]);
                        }
                    }
                }
                enc.at_most_k(&level, 1);
                prev = level;
            }
            enc.clause(vec![prev[*target as usize]]);
        }
        Rule::MaxRepeat2 => {
            for d in 0..10u8 {
                let occ: Vec<i32> = (0..6).map(|p| x(p, d)).collect();
                enc.at_most_k(&occ, 2);
            }
        }
        Rule::ContainsDigit { digit } => {
            enc.clause((0..6).map(|p| x(p, *digit)).collect());
        }
        Rule::ExcludesDigit { digit } => {
            for p in 0..6 {
                enc.clause(vec![-x(p, *digit)]);
            }
        }
        Rule::PositionParity { pos, even } => {
            for d in 0..10u8 {
                if (d % 2 == 0) != *even {
                    enc.clause(vec![-x(*pos, d)]);
                }
            }
        }
        Rule::FirstGreaterThanLast => {
            for a in 0..10u8 {
                for b in 0..10u8 {
                    if a <= b {
                        enc.clause(vec![-x(0, a), -x(5, b)]);
                    }
                }
            }
        }
        Rule::ExactlyKEven { count } => {
            let evens: Vec<i32> = (0..6)
                .map(|p| {
                    let e = enc.new_var(format!("even(p{})", p + 1));
                    for d in 0..10u8 {
                        if d % 2 == 0 {
                            enc.clause(vec![-x(p, d), e]);
                        } else {
                            enc.clause(vec![-x(p, d), -e]);
                        }
                    }
                    e
                })
                .collect();
            enc.at_most_k(&evens, *count as usize);
            enc.at_least_k(&evens, *count as usize);
        }
        Rule::NoAdjacentEqual => {
            for p in 0..5 {
                for d in 0..10u8 {
                    enc.clause(vec![-x(p, d), -x(p + 1, d)]);
                }
            }
        }
    }
}

fn encode_learned(enc: &mut Encoder, learned: &Learned) {
    match learned {
        Learned::NotCode { guess } => {
            enc.clause((0..6).map(|i| -x(i, guess[i])).collect());
        }
        Learned::ExactMatches { guess, count } => {
            let matches: Vec<i32> = (0..6).map(|i| x(i, guess[i])).collect();
            enc.at_most_k(&matches, *count as usize);
            enc.at_least_k(&matches, *count as usize);
        }
        Learned::TotalMatches { .. } => {
            enc.skipped.push(learned.description());
        }
    }
}

fn build(rules: &[Rule], learned: &[Learned]) -> Encoder {
    let mut enc = Encoder::new();
    for pos in 0..6 {
        let lits: Vec<i32> = (0..10u8).map(|d| x(pos, d)).collect();
        enc.exactly_one(&lits);
    }
    enc.plumbing = enc.clauses.len();
    for r in rules {
        encode_rule(&mut enc, r);
    }
    for l in learned {
        encode_learned(&mut enc, l);
    }
    enc
}

/// What the cross-check reports back to the UI.
#[derive(Clone, Debug, Serialize)]
pub struct CnfReport {
    /// varisat's verdict on the formula (under the assumptions, if any).
    pub sat: bool,
    pub num_vars: usize,
    pub num_clauses: usize,
    /// A few clauses rendered human-readably for the "raw clauses" panel.
    pub sample_clauses: Vec<String>,
    /// Constraints that are not part of the CNF encoding (relaxation).
    pub skipped: Vec<String>,
    pub error: Option<String>,
}

/// Run varisat over the encoded puzzle. With `assume_code`, the solver is
/// asked: "can the code be exactly this?" — expected SAT for a candidate our
/// engine produced. Without it: "does any code satisfy the constraints?".
pub fn check_sat(rules: &[Rule], learned: &[Learned], assume_code: Option<&[u8; 6]>) -> CnfReport {
    let enc = build(rules, learned);
    let mut solver = Solver::new();
    for clause in &enc.clauses {
        let lits: Vec<Lit> = clause.iter().map(|l| Lit::from_dimacs(*l as isize)).collect();
        solver.add_clause(&lits);
    }
    if let Some(code) = assume_code {
        let assumptions: Vec<Lit> = (0..6)
            .map(|i| Lit::from_dimacs(x(i, code[i]) as isize))
            .collect();
        solver.assume(&assumptions);
    }
    let (sat, error) = match solver.solve() {
        Ok(v) => (v, None),
        Err(e) => (false, Some(e.to_string())),
    };
    // Rule clauses are the pedagogically interesting ones; the one-hot
    // plumbing is skipped.
    let sample_clauses = enc
        .clauses
        .iter()
        .skip(enc.plumbing)
        .take(8)
        .map(|c| enc.clause_name(c))
        .collect();
    CnfReport {
        sat,
        num_vars: enc.num_vars,
        num_clauses: enc.clauses.len(),
        sample_clauses,
        skipped: enc.skipped,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{solve, Constraint};
    use crate::feedback::{compute_feedback, learn, GuessFeedback};
    use crate::rng::SplitMix64;
    use crate::rules::sample_rules;

    #[test]
    fn subsets_counted() {
        let mut n = 0;
        for_each_subset(6, 3, &mut |_| n += 1);
        assert_eq!(n, 20);
    }

    #[test]
    fn trivially_sat_and_unsat() {
        let sat = check_sat(&[Rule::ContainsDigit { digit: 5 }], &[], None);
        assert!(sat.sat, "{:?}", sat.error);
        let unsat = check_sat(
            &[
                Rule::ContainsDigit { digit: 5 },
                Rule::ExcludesDigit { digit: 5 },
            ],
            &[],
            None,
        );
        assert!(!unsat.sat);
    }

    #[test]
    fn sum_encoding_agrees_with_check() {
        // For a very tight sum, only 000000 works; assumption checks must agree.
        let rules = [Rule::SumEquals { target: 0 }];
        let ok = check_sat(&rules, &[], Some(&[0, 0, 0, 0, 0, 0]));
        assert!(ok.sat);
        let bad = check_sat(&rules, &[], Some(&[0, 0, 0, 0, 0, 1]));
        assert!(!bad.sat);
        // And a mid-range target is satisfiable at all.
        assert!(check_sat(&[Rule::SumEquals { target: 33 }], &[], None).sat);
    }

    #[test]
    fn varisat_agrees_with_engine_on_random_puzzles() {
        let mut rng = SplitMix64::new(4242);
        for i in 0..60 {
            let rules = sample_rules(&mut rng);
            let cons: Vec<Constraint> = rules.iter().cloned().map(Constraint::Rule).collect();
            let ours = solve(&cons, i, 500);
            let theirs = check_sat(&rules, &[], None);
            assert_eq!(
                ours.solution.is_some(),
                theirs.sat,
                "engine and varisat disagree on {rules:?}"
            );
            if let Some(code) = ours.solution {
                let candidate = check_sat(&rules, &[], Some(&code));
                assert!(
                    candidate.sat,
                    "varisat rejects engine solution {code:?} for {rules:?}"
                );
            }
        }
    }

    #[test]
    fn varisat_agrees_during_crack_runs() {
        let mut rng = SplitMix64::new(777);
        for i in 0..15 {
            let rules = sample_rules(&mut rng);
            let mut cons: Vec<Constraint> =
                rules.iter().cloned().map(Constraint::Rule).collect();
            let secret = match solve(&cons, 10_000 + i, 500).solution {
                Some(s) => s,
                None => continue,
            };
            let mut learned_all: Vec<Learned> = vec![];
            for round in 0..20u64 {
                let out = solve(&cons, i * 100 + round, 500);
                let guess = out.solution.expect("feedback made puzzle unsatisfiable");
                // Every guess must pass the industrial solver's relaxation.
                let report = check_sat(&rules, &learned_all, Some(&guess));
                assert!(
                    report.sat,
                    "varisat rejects guess {guess:?} (rules {rules:?}, {} learned)",
                    learned_all.len()
                );
                let (exact, partial) = compute_feedback(&secret, &guess);
                if exact == 6 {
                    break;
                }
                let fb = GuessFeedback { guess: guess.to_vec(), exact, partial };
                for l in learn(&fb) {
                    encode_check_and_push(&mut cons, &mut learned_all, l);
                }
            }
        }
    }

    fn encode_check_and_push(
        cons: &mut Vec<Constraint>,
        learned_all: &mut Vec<Learned>,
        l: Learned,
    ) {
        learned_all.push(l.clone());
        cons.push(Constraint::Learned(l));
    }
}
