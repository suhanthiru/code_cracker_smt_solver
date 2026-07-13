//! Mastermind-style feedback turned into learned constraints.
//!
//! After each guess the solver is told how many digits are exactly right
//! (right digit, right position) and how many more are right-but-misplaced.
//! Each piece of feedback becomes a constraint that behaves exactly like a
//! rule: it can check codes and prune domains. This is the project's stand-in
//! for CDCL clause learning — knowledge extracted from a failed attempt that
//! permanently shrinks the search space.

use crate::domain::Domains;
use crate::rules::Prune;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GuessFeedback {
    pub guess: Vec<u8>,
    /// Right digit in the right position.
    pub exact: u8,
    /// Right digit, wrong position (multiset semantics).
    pub partial: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Learned {
    /// The code is not exactly this guess.
    NotCode { guess: Vec<u8> },
    /// Exactly `count` positions agree with the guess.
    ExactMatches { guess: Vec<u8>, count: u8 },
    /// The code shares exactly `count` digits with the guess,
    /// counting duplicates (multiset intersection size).
    TotalMatches { guess: Vec<u8>, count: u8 },
}

fn fmt_code(code: &[u8]) -> String {
    code.iter().map(|d| d.to_string()).collect()
}

/// Number of positions where the codes agree.
pub fn exact_matches(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).filter(|(x, y)| x == y).count() as u8
}

/// Multiset intersection size: how many digits the codes share overall.
pub fn total_matches(a: &[u8], b: &[u8]) -> u8 {
    let mut ca = [0u8; 10];
    let mut cb = [0u8; 10];
    for d in a {
        ca[*d as usize] += 1;
    }
    for d in b {
        cb[*d as usize] += 1;
    }
    (0..10).map(|d| ca[d].min(cb[d])).sum()
}

/// Feedback a secret-holder gives for a guess: (exact, partial).
pub fn compute_feedback(secret: &[u8; 6], guess: &[u8; 6]) -> (u8, u8) {
    let exact = exact_matches(secret, guess);
    let total = total_matches(secret, guess);
    (exact, total - exact)
}

/// Turn one round of feedback into learned constraints.
pub fn learn(fb: &GuessFeedback) -> Vec<Learned> {
    vec![
        Learned::NotCode { guess: fb.guess.clone() },
        Learned::ExactMatches { guess: fb.guess.clone(), count: fb.exact },
        Learned::TotalMatches { guess: fb.guess.clone(), count: fb.exact + fb.partial },
    ]
}

impl Learned {
    pub fn description(&self) -> String {
        match self {
            Learned::NotCode { guess } => format!(
                "The code is not {} — that guess was already rejected.",
                fmt_code(guess)
            ),
            Learned::ExactMatches { guess, count } => format!(
                "Exactly {count} position{} of the code match the guess {}.",
                if *count == 1 { "" } else { "s" },
                fmt_code(guess)
            ),
            Learned::TotalMatches { guess, count } => format!(
                "The code shares exactly {count} digit{} (counting duplicates) with the guess {}.",
                if *count == 1 { "" } else { "s" },
                fmt_code(guess)
            ),
        }
    }

    pub fn short_label(&self) -> String {
        match self {
            Learned::NotCode { guess } => format!("≠ {}", fmt_code(guess)),
            Learned::ExactMatches { guess, count } => {
                format!("{count} EXACT vs {}", fmt_code(guess))
            }
            Learned::TotalMatches { guess, count } => {
                format!("{count} SHARED w/ {}", fmt_code(guess))
            }
        }
    }

    pub fn check(&self, code: &[u8; 6]) -> Result<(), String> {
        match self {
            Learned::NotCode { guess } => {
                if code[..] == guess[..] {
                    Err("this exact code was already tried and rejected".to_string())
                } else {
                    Ok(())
                }
            }
            Learned::ExactMatches { guess, count } => {
                let m = exact_matches(code, guess);
                if m == *count {
                    Ok(())
                } else {
                    Err(format!(
                        "it matches guess {} in {m} positions, but the feedback said exactly {count}",
                        fmt_code(guess)
                    ))
                }
            }
            Learned::TotalMatches { guess, count } => {
                let t = total_matches(code, guess);
                if t == *count {
                    Ok(())
                } else {
                    Err(format!(
                        "it shares {t} digits with guess {}, but the feedback said exactly {count}",
                        fmt_code(guess)
                    ))
                }
            }
        }
    }

    pub fn propagate(&self, doms: &Domains) -> Result<Vec<Prune>, String> {
        if doms.0.iter().any(|d| d.is_empty()) {
            return Ok(vec![]);
        }
        match self {
            Learned::NotCode { guess } => propagate_not_code(doms, guess),
            Learned::ExactMatches { guess, count } => {
                propagate_exact_matches(doms, guess, *count)
            }
            Learned::TotalMatches { guess, count } => {
                propagate_total_matches(doms, guess, *count)
            }
        }
    }
}

fn propagate_not_code(doms: &Domains, guess: &[u8]) -> Result<Vec<Prune>, String> {
    let forced: Vec<usize> = (0..6)
        .filter(|i| doms.0[*i].single() == Some(guess[*i]))
        .collect();
    if forced.len() == 6 {
        return Err(format!(
            "the domains force the code to be exactly {}, which was already rejected",
            fmt_code(guess)
        ));
    }
    if forced.len() == 5 {
        // One free position left: it must dodge the guess digit.
        let free = (0..6).find(|i| !forced.contains(i)).unwrap();
        if doms.0[free].contains(guess[free]) {
            return Ok(vec![Prune {
                pos: free,
                digits: vec![guess[free]],
                reason: format!(
                    "every other position already matches the rejected guess {}, so this one must differ",
                    fmt_code(guess)
                ),
            }]);
        }
    }
    Ok(vec![])
}

fn propagate_exact_matches(doms: &Domains, guess: &[u8], count: u8) -> Result<Vec<Prune>, String> {
    let count = count as usize;
    let fixed: Vec<usize> = (0..6)
        .filter(|i| doms.0[*i].single() == Some(guess[*i]))
        .collect();
    let possible: Vec<usize> = (0..6)
        .filter(|i| doms.0[*i].contains(guess[*i]))
        .collect();

    if fixed.len() > count {
        return Err(format!(
            "{} positions already agree with guess {}, but the feedback allows only {count}",
            fixed.len(),
            fmt_code(guess)
        ));
    }
    if possible.len() < count {
        return Err(format!(
            "only {} positions can still agree with guess {}, but the feedback requires {count}",
            possible.len(),
            fmt_code(guess)
        ));
    }

    let mut prunes = vec![];
    if fixed.len() == count {
        // Match quota reached: every other position must differ from the guess.
        for i in 0..6 {
            if !fixed.contains(&i) && doms.0[i].contains(guess[i]) {
                prunes.push(Prune {
                    pos: i,
                    digits: vec![guess[i]],
                    reason: format!(
                        "the {count} agreements with guess {} are already accounted for, so this position must differ from it",
                        fmt_code(guess)
                    ),
                });
            }
        }
    } else if possible.len() == count {
        // Every potential agreement is needed: force them all.
        for i in possible {
            if doms.0[i].single().is_none() {
                let others: Vec<u8> = doms.0[i].iter().filter(|d| *d != guess[i]).collect();
                prunes.push(Prune {
                    pos: i,
                    digits: others,
                    reason: format!(
                        "all remaining possible agreements with guess {} are needed to reach {count}, so this position must match it",
                        fmt_code(guess)
                    ),
                });
            }
        }
    }
    Ok(prunes)
}

fn propagate_total_matches(doms: &Domains, guess: &[u8], count: u8) -> Result<Vec<Prune>, String> {
    let mut guess_counts = [0u8; 10];
    for d in guess {
        guess_counts[*d as usize] += 1;
    }

    if count == 0 {
        // None of the guess's digits appear anywhere. Strong pruning.
        let mut prunes = vec![];
        for pos in 0..6 {
            let bad: Vec<u8> = doms.0[pos]
                .iter()
                .filter(|d| guess_counts[*d as usize] > 0)
                .collect();
            if !bad.is_empty() {
                if bad.len() as u32 == doms.0[pos].count() {
                    return Err(format!(
                        "position {} can only hold digits from the guess {}, but the code shares no digits with it",
                        pos + 1,
                        fmt_code(guess)
                    ));
                }
                prunes.push(Prune {
                    pos,
                    digits: bad,
                    reason: format!(
                        "the code shares no digits at all with the rejected guess {}",
                        fmt_code(guess)
                    ),
                });
            }
        }
        return Ok(prunes);
    }

    // Bounds on the multiset intersection with the guess.
    let mut forced_counts = [0u8; 10]; // digits locked in (singleton domains)
    let mut possible_counts = [0u8; 10]; // positions where the digit is still possible
    for pos in 0..6 {
        if let Some(d) = doms.0[pos].single() {
            forced_counts[d as usize] += 1;
        }
        for d in doms.0[pos].iter() {
            possible_counts[d as usize] += 1;
        }
    }
    let lower: u8 = (0..10).map(|d| forced_counts[d].min(guess_counts[d])).sum();
    let upper: u8 = (0..10).map(|d| possible_counts[d].min(guess_counts[d])).sum();

    if lower > count {
        return Err(format!(
            "the locked-in digits already share {lower} digits with guess {}, more than the {count} the feedback allows",
            fmt_code(guess)
        ));
    }
    if upper < count {
        return Err(format!(
            "at most {upper} digits can still be shared with guess {}, fewer than the required {count}",
            fmt_code(guess)
        ));
    }

    let mut prunes = vec![];
    if lower == count {
        // Shared-digit quota met: adding another copy of any guess digit whose
        // quota isn't already saturated would push the count over.
        for pos in 0..6 {
            if doms.0[pos].single().is_some() {
                continue;
            }
            let bad: Vec<u8> = doms.0[pos]
                .iter()
                .filter(|d| {
                    let d = *d as usize;
                    guess_counts[d] > 0 && forced_counts[d] < guess_counts[d]
                })
                .collect();
            if !bad.is_empty() {
                prunes.push(Prune {
                    pos,
                    digits: bad,
                    reason: format!(
                        "the {count} digits shared with guess {} are already accounted for; another one would exceed the feedback",
                        fmt_code(guess)
                    ),
                });
            }
        }
    }
    Ok(prunes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Domains;

    #[test]
    fn feedback_computation() {
        let secret = [1, 2, 3, 4, 5, 6];
        assert_eq!(compute_feedback(&secret, &[1, 2, 3, 4, 5, 6]), (6, 0));
        assert_eq!(compute_feedback(&secret, &[6, 5, 4, 3, 2, 1]), (0, 6));
        assert_eq!(compute_feedback(&secret, &[1, 2, 3, 9, 9, 9]), (3, 0));
        assert_eq!(compute_feedback(&secret, &[0, 0, 0, 0, 0, 0]), (0, 0));
        // Duplicates: secret has one 1; guess has three 1s -> only one shared.
        assert_eq!(compute_feedback(&secret, &[1, 1, 1, 0, 0, 0]), (1, 0));
    }

    #[test]
    fn check_constraints() {
        let g = vec![1, 2, 3, 4, 5, 6];
        assert!(Learned::NotCode { guess: g.clone() }.check(&[1, 2, 3, 4, 5, 6]).is_err());
        assert!(Learned::NotCode { guess: g.clone() }.check(&[1, 2, 3, 4, 5, 7]).is_ok());
        assert!(Learned::ExactMatches { guess: g.clone(), count: 3 }
            .check(&[1, 2, 3, 0, 0, 0])
            .is_ok());
        assert!(Learned::ExactMatches { guess: g.clone(), count: 3 }
            .check(&[1, 2, 0, 0, 0, 0])
            .is_err());
        assert!(Learned::TotalMatches { guess: g.clone(), count: 2 }
            .check(&[2, 1, 0, 0, 0, 0])
            .is_ok());
        assert!(Learned::TotalMatches { guess: g, count: 2 }
            .check(&[2, 1, 3, 0, 0, 0])
            .is_err());
    }

    fn apply(doms: &mut Domains, prunes: &[crate::rules::Prune]) {
        for p in prunes {
            for d in &p.digits {
                doms.0[p.pos].remove(*d);
            }
        }
    }

    #[test]
    fn total_zero_prunes_all_guess_digits() {
        let doms = Domains::full();
        let l = Learned::TotalMatches { guess: vec![1, 2, 3, 1, 2, 3], count: 0 };
        let prunes = l.propagate(&doms).unwrap();
        let mut doms2 = doms;
        apply(&mut doms2, &prunes);
        for pos in 0..6 {
            for d in [1u8, 2, 3] {
                assert!(!doms2.0[pos].contains(d));
            }
            for d in [0u8, 4, 5, 6, 7, 8, 9] {
                assert!(doms2.0[pos].contains(d));
            }
        }
    }

    #[test]
    fn exact_zero_prunes_diagonal() {
        let doms = Domains::full();
        let l = Learned::ExactMatches { guess: vec![1, 2, 3, 4, 5, 6], count: 0 };
        let prunes = l.propagate(&doms).unwrap();
        let mut doms2 = doms;
        apply(&mut doms2, &prunes);
        for (pos, d) in [1u8, 2, 3, 4, 5, 6].iter().enumerate() {
            assert!(!doms2.0[pos].contains(*d), "pos {pos} should exclude {d}");
        }
    }

    #[test]
    fn exact_quota_met_blocks_remaining() {
        let mut doms = Domains::full();
        doms.assign(0, 1);
        doms.assign(1, 2);
        let l = Learned::ExactMatches { guess: vec![1, 2, 3, 4, 5, 6], count: 2 };
        let prunes = l.propagate(&doms).unwrap();
        let mut doms2 = doms;
        apply(&mut doms2, &prunes);
        assert!(!doms2.0[2].contains(3));
        assert!(!doms2.0[3].contains(4));
        assert!(!doms2.0[4].contains(5));
        assert!(!doms2.0[5].contains(6));
    }

    #[test]
    fn exact_all_needed_forces_matches() {
        // Guess digit is only possible in `count` positions -> all must match.
        let mut doms = Domains::full();
        // Remove the guess digits from positions 2..6 so agreement is only
        // possible at positions 0 and 1.
        let guess = vec![1u8, 2, 3, 4, 5, 6];
        for pos in 2..6 {
            doms.0[pos].remove(guess[pos]);
        }
        let l = Learned::ExactMatches { guess: guess.clone(), count: 2 };
        let prunes = l.propagate(&doms).unwrap();
        let mut doms2 = doms;
        apply(&mut doms2, &prunes);
        assert_eq!(doms2.0[0].single(), Some(1));
        assert_eq!(doms2.0[1].single(), Some(2));
    }

    #[test]
    fn learned_constraints_accept_the_secret() {
        // Whatever the secret and guess, the constraints learned from the
        // feedback must accept the secret itself.
        use crate::rng::SplitMix64;
        let mut rng = SplitMix64::new(2024);
        for _ in 0..500 {
            let secret = crate::rules::int_to_code(rng.below(1_000_000) as u32);
            let guess = crate::rules::int_to_code(rng.below(1_000_000) as u32);
            let (exact, partial) = compute_feedback(&secret, &guess);
            if secret == guess {
                continue;
            }
            let fb = GuessFeedback { guess: guess.to_vec(), exact, partial };
            for l in learn(&fb) {
                assert!(
                    l.check(&secret).is_ok(),
                    "constraint {l:?} rejected the true secret {secret:?}"
                );
            }
        }
    }
}
