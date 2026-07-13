//! The rule pool. Each rule knows how to:
//!  - describe itself in plain English,
//!  - `check` a complete code (with an explanation on failure), and
//!  - `propagate`: prune impossible digits from position domains, giving a
//!    human-readable reason for every pruning (this drives the visualization).

use crate::domain::{Domains, EVEN_MASK, ODD_MASK};
use crate::rng::SplitMix64;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Rule {
    /// The six digits add up to exactly `target`.
    SumEquals { target: u8 },
    /// No digit appears more than twice.
    MaxRepeat2,
    /// Digit `digit` appears at least once.
    ContainsDigit { digit: u8 },
    /// Digit `digit` never appears.
    ExcludesDigit { digit: u8 },
    /// The digit at `pos` (0-based) has the given parity.
    PositionParity { pos: usize, even: bool },
    /// First digit strictly greater than last digit.
    FirstGreaterThanLast,
    /// Exactly `count` of the six digits are even.
    ExactlyKEven { count: u8 },
    /// No two neighbouring digits are equal.
    NoAdjacentEqual,
}

/// A proposed domain pruning: remove `digits` from position `pos`.
#[derive(Clone, Debug)]
pub struct Prune {
    pub pos: usize,
    pub digits: Vec<u8>,
    pub reason: String,
}

impl Rule {
    pub fn description(&self) -> String {
        match self {
            Rule::SumEquals { target } => {
                format!("The six digits must add up to exactly {target}.")
            }
            Rule::MaxRepeat2 => "No digit may appear more than twice.".to_string(),
            Rule::ContainsDigit { digit } => {
                format!("The code must contain the digit {digit} at least once.")
            }
            Rule::ExcludesDigit { digit } => {
                format!("The digit {digit} must not appear anywhere in the code.")
            }
            Rule::PositionParity { pos, even } => format!(
                "Digit #{} must be {}.",
                pos + 1,
                if *even { "even" } else { "odd" }
            ),
            Rule::FirstGreaterThanLast => {
                "The first digit must be strictly greater than the last digit.".to_string()
            }
            Rule::ExactlyKEven { count } => {
                format!("Exactly {count} of the six digits must be even.")
            }
            Rule::NoAdjacentEqual => "No two neighbouring digits may be equal.".to_string(),
        }
    }

    /// Compact label for chips/graph nodes.
    pub fn short_label(&self) -> String {
        match self {
            Rule::SumEquals { target } => format!("SUM = {target}"),
            Rule::MaxRepeat2 => "MAX 2 REPEATS".to_string(),
            Rule::ContainsDigit { digit } => format!("HAS A {digit}"),
            Rule::ExcludesDigit { digit } => format!("NO {digit}S"),
            Rule::PositionParity { pos, even } => format!(
                "#{} {}",
                pos + 1,
                if *even { "EVEN" } else { "ODD" }
            ),
            Rule::FirstGreaterThanLast => "FIRST > LAST".to_string(),
            Rule::ExactlyKEven { count } => format!("{count} EVEN DIGITS"),
            Rule::NoAdjacentEqual => "NO TWINS".to_string(),
        }
    }

    /// Verify a complete code. `Err` carries a plain-English reason.
    pub fn check(&self, code: &[u8; 6]) -> Result<(), String> {
        match self {
            Rule::SumEquals { target } => {
                let sum: u32 = code.iter().map(|d| *d as u32).sum();
                if sum == *target as u32 {
                    Ok(())
                } else {
                    Err(format!("the digits add up to {sum}, not {target}"))
                }
            }
            Rule::MaxRepeat2 => {
                let mut counts = [0u8; 10];
                for d in code {
                    counts[*d as usize] += 1;
                }
                match counts.iter().position(|c| *c > 2) {
                    None => Ok(()),
                    Some(d) => Err(format!(
                        "the digit {d} appears {} times — more than twice",
                        counts[d]
                    )),
                }
            }
            Rule::ContainsDigit { digit } => {
                if code.contains(digit) {
                    Ok(())
                } else {
                    Err(format!("the digit {digit} never appears"))
                }
            }
            Rule::ExcludesDigit { digit } => {
                match code.iter().position(|d| d == digit) {
                    None => Ok(()),
                    Some(i) => Err(format!("the digit {digit} appears at position {}", i + 1)),
                }
            }
            Rule::PositionParity { pos, even } => {
                let d = code[*pos];
                if (d % 2 == 0) == *even {
                    Ok(())
                } else {
                    Err(format!(
                        "digit #{} is {d}, which is {}",
                        pos + 1,
                        if d % 2 == 0 { "even, not odd" } else { "odd, not even" }
                    ))
                }
            }
            Rule::FirstGreaterThanLast => {
                if code[0] > code[5] {
                    Ok(())
                } else {
                    Err(format!(
                        "the first digit {} is not greater than the last digit {}",
                        code[0], code[5]
                    ))
                }
            }
            Rule::ExactlyKEven { count } => {
                let evens = code.iter().filter(|d| **d % 2 == 0).count() as u8;
                if evens == *count {
                    Ok(())
                } else {
                    Err(format!("there are {evens} even digits, not {count}"))
                }
            }
            Rule::NoAdjacentEqual => {
                match (0..5).find(|i| code[*i] == code[i + 1]) {
                    None => Ok(()),
                    Some(i) => Err(format!(
                        "positions {} and {} are both {}",
                        i + 1,
                        i + 2,
                        code[i]
                    )),
                }
            }
        }
    }

    /// Propose domain prunings given the current domains.
    /// `Err` means the rule proves the current state unsatisfiable outright.
    pub fn propagate(&self, doms: &Domains) -> Result<Vec<Prune>, String> {
        // A rule stays quiet if some domain is already empty; the engine
        // reports that conflict itself.
        if doms.0.iter().any(|d| d.is_empty()) {
            return Ok(vec![]);
        }
        match self {
            Rule::SumEquals { target } => propagate_sum(doms, *target),
            Rule::MaxRepeat2 => propagate_max_repeat(doms),
            Rule::ContainsDigit { digit } => propagate_contains(doms, *digit),
            Rule::ExcludesDigit { digit } => {
                let mut prunes = vec![];
                for pos in 0..6 {
                    if doms.0[pos].contains(*digit) {
                        prunes.push(Prune {
                            pos,
                            digits: vec![*digit],
                            reason: format!("the code may not contain the digit {digit}"),
                        });
                    }
                }
                Ok(prunes)
            }
            Rule::PositionParity { pos, even } => {
                let bad_mask = if *even { ODD_MASK } else { EVEN_MASK };
                let bad: Vec<u8> = doms.0[*pos].iter().filter(|d| {
                    (1u16 << d) & bad_mask != 0
                }).collect();
                if bad.is_empty() {
                    Ok(vec![])
                } else {
                    Ok(vec![Prune {
                        pos: *pos,
                        digits: bad,
                        reason: format!(
                            "digit #{} must be {}",
                            pos + 1,
                            if *even { "even" } else { "odd" }
                        ),
                    }])
                }
            }
            Rule::FirstGreaterThanLast => propagate_first_gt_last(doms),
            Rule::ExactlyKEven { count } => propagate_exactly_k_even(doms, *count),
            Rule::NoAdjacentEqual => propagate_no_adjacent(doms),
        }
    }
}

fn propagate_sum(doms: &Domains, target: u8) -> Result<Vec<Prune>, String> {
    let target = target as i32;
    let mins: Vec<i32> = doms.0.iter().map(|d| d.min().unwrap() as i32).collect();
    let maxs: Vec<i32> = doms.0.iter().map(|d| d.max().unwrap() as i32).collect();
    let min_total: i32 = mins.iter().sum();
    let max_total: i32 = maxs.iter().sum();

    if min_total > target {
        return Err(format!(
            "even with the smallest remaining digit in every position, the sum is already {min_total} > {target}"
        ));
    }
    if max_total < target {
        return Err(format!(
            "even with the largest remaining digit in every position, the sum only reaches {max_total} < {target}"
        ));
    }

    let mut prunes = vec![];
    for pos in 0..6 {
        let rest_min = min_total - mins[pos];
        let rest_max = max_total - maxs[pos];
        let mut too_big = vec![];
        let mut too_small = vec![];
        for d in doms.0[pos].iter() {
            let d = d as i32;
            if d + rest_min > target {
                too_big.push(d as u8);
            } else if d + rest_max < target {
                too_small.push(d as u8);
            }
        }
        if !too_big.is_empty() {
            prunes.push(Prune {
                pos,
                digits: too_big,
                reason: format!(
                    "the other positions add up to at least {rest_min}, so anything this large would overshoot the target sum {target}"
                ),
            });
        }
        if !too_small.is_empty() {
            prunes.push(Prune {
                pos,
                digits: too_small,
                reason: format!(
                    "the other positions can add up to at most {rest_max}, so anything this small could never reach the target sum {target}"
                ),
            });
        }
    }
    Ok(prunes)
}

fn propagate_max_repeat(doms: &Domains) -> Result<Vec<Prune>, String> {
    let mut prunes = vec![];
    for digit in 0..10u8 {
        let fixed = (0..6)
            .filter(|p| doms.0[*p].single() == Some(digit))
            .count();
        if fixed > 2 {
            return Err(format!(
                "the digit {digit} is already locked into {fixed} positions — more than twice"
            ));
        }
        if fixed == 2 {
            for pos in 0..6 {
                if doms.0[pos].single() != Some(digit) && doms.0[pos].contains(digit) {
                    prunes.push(Prune {
                        pos,
                        digits: vec![digit],
                        reason: format!("the digit {digit} is already used twice, so no other position may take it"),
                    });
                }
            }
        }
    }
    Ok(prunes)
}

fn propagate_contains(doms: &Domains, digit: u8) -> Result<Vec<Prune>, String> {
    let holders: Vec<usize> = (0..6).filter(|p| doms.0[*p].contains(digit)).collect();
    if holders.is_empty() {
        return Err(format!(
            "the code needs a {digit}, but no position can hold one any more"
        ));
    }
    if holders.len() == 1 {
        let pos = holders[0];
        if doms.0[pos].single().is_none() {
            let others: Vec<u8> = doms.0[pos].iter().filter(|d| *d != digit).collect();
            return Ok(vec![Prune {
                pos,
                digits: others,
                reason: format!(
                    "position {} is the only place left that can hold the required digit {digit}, so it must be {digit}",
                    pos + 1
                ),
            }]);
        }
    }
    Ok(vec![])
}

fn propagate_first_gt_last(doms: &Domains) -> Result<Vec<Prune>, String> {
    let mut prunes = vec![];
    let last_min = doms.0[5].min().unwrap();
    let first_max = doms.0[0].max().unwrap();

    let bad_first: Vec<u8> = doms.0[0].iter().filter(|d| *d <= last_min).collect();
    if bad_first.len() as u32 == doms.0[0].count() {
        return Err(format!(
            "the first digit can be at most {first_max}, but the last digit is at least {last_min} — 'first > last' is impossible"
        ));
    }
    if !bad_first.is_empty() {
        prunes.push(Prune {
            pos: 0,
            digits: bad_first,
            reason: format!(
                "the last digit is at least {last_min}, so the first digit must be larger than that"
            ),
        });
    }
    let bad_last: Vec<u8> = doms.0[5].iter().filter(|d| *d >= first_max).collect();
    if !bad_last.is_empty() {
        prunes.push(Prune {
            pos: 5,
            digits: bad_last,
            reason: format!(
                "the first digit is at most {first_max}, so the last digit must be smaller than that"
            ),
        });
    }
    Ok(prunes)
}

fn propagate_exactly_k_even(doms: &Domains, count: u8) -> Result<Vec<Prune>, String> {
    let count = count as usize;
    let must_even: Vec<usize> = (0..6).filter(|p| doms.0[*p].0 & ODD_MASK == 0).collect();
    let must_odd: Vec<usize> = (0..6).filter(|p| doms.0[*p].0 & EVEN_MASK == 0).collect();
    let mixed: Vec<usize> = (0..6)
        .filter(|p| !must_even.contains(p) && !must_odd.contains(p))
        .collect();

    if must_even.len() > count {
        return Err(format!(
            "{} positions are already forced to be even — more than the {count} allowed",
            must_even.len()
        ));
    }
    if must_even.len() + mixed.len() < count {
        return Err(format!(
            "at most {} positions can still be even — fewer than the required {count}",
            must_even.len() + mixed.len()
        ));
    }

    let mut prunes = vec![];
    if must_even.len() == count {
        // Quota met: everything still flexible must be odd.
        for pos in mixed {
            let evens: Vec<u8> = doms.0[pos].iter().filter(|d| d % 2 == 0).collect();
            prunes.push(Prune {
                pos,
                digits: evens,
                reason: format!(
                    "the quota of {count} even digits is already met, so this position must be odd"
                ),
            });
        }
    } else if must_even.len() + mixed.len() == count {
        // Every flexible position is needed as an even digit.
        for pos in mixed {
            let odds: Vec<u8> = doms.0[pos].iter().filter(|d| d % 2 == 1).collect();
            prunes.push(Prune {
                pos,
                digits: odds,
                reason: format!(
                    "every position that can still be even is needed to reach {count} even digits"
                ),
            });
        }
    }
    Ok(prunes)
}

fn propagate_no_adjacent(doms: &Domains) -> Result<Vec<Prune>, String> {
    let mut prunes = vec![];
    for i in 0..5 {
        if let Some(d) = doms.0[i].single() {
            if doms.0[i + 1].contains(d) && doms.0[i + 1].single() != Some(d) {
                prunes.push(Prune {
                    pos: i + 1,
                    digits: vec![d],
                    reason: format!("its neighbour, position {}, is already {d}", i + 1),
                });
            }
        }
        if let Some(d) = doms.0[i + 1].single() {
            if doms.0[i].contains(d) && doms.0[i].single() != Some(d) {
                prunes.push(Prune {
                    pos: i,
                    digits: vec![d],
                    reason: format!("its neighbour, position {}, is already {d}", i + 2),
                });
            }
        }
    }
    Ok(prunes)
}

/// Sample 3 rules of distinct kinds (parameters randomized).
/// Satisfiability/quality of the triple is enforced by the caller.
pub fn sample_rules(rng: &mut SplitMix64) -> Vec<Rule> {
    let mut kinds: Vec<u8> = (0..8).collect();
    rng.shuffle(&mut kinds);
    kinds[..3]
        .iter()
        .map(|k| match k {
            0 => Rule::SumEquals {
                target: (18 + rng.below(19)) as u8, // 18..=36, comfortably mid-range
            },
            1 => Rule::MaxRepeat2,
            2 => Rule::ContainsDigit {
                digit: rng.below(10) as u8,
            },
            3 => Rule::ExcludesDigit {
                digit: rng.below(10) as u8,
            },
            4 => Rule::PositionParity {
                pos: rng.below(6) as usize,
                even: rng.below(2) == 0,
            },
            5 => Rule::FirstGreaterThanLast,
            6 => Rule::ExactlyKEven {
                count: (2 + rng.below(3)) as u8, // 2..=4
            },
            _ => Rule::NoAdjacentEqual,
        })
        .collect()
}

/// Decompose 0..=999_999 into its six digits, most significant first.
pub fn int_to_code(mut n: u32) -> [u8; 6] {
    let mut code = [0u8; 6];
    for i in (0..6).rev() {
        code[i] = (n % 10) as u8;
        n /= 10;
    }
    code
}

/// Brute-force funnel over the whole 1,000,000-code space:
/// how many codes satisfy rule 1, rules 1-2, and all 3 rules.
pub fn count_funnel(rules: &[Rule]) -> Vec<u32> {
    let mut counts = vec![0u32; rules.len()];
    for n in 0..1_000_000u32 {
        let code = int_to_code(n);
        for (i, rule) in rules.iter().enumerate() {
            if rule.check(&code).is_err() {
                break;
            }
            counts[i] += 1;
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Domain;

    #[test]
    fn check_sum() {
        let r = Rule::SumEquals { target: 21 };
        assert!(r.check(&[1, 2, 3, 4, 5, 6]).is_ok());
        assert!(r.check(&[9, 9, 9, 9, 9, 9]).is_err());
    }

    #[test]
    fn check_max_repeat() {
        let r = Rule::MaxRepeat2;
        assert!(r.check(&[1, 1, 2, 2, 3, 4]).is_ok());
        assert!(r.check(&[7, 7, 7, 1, 2, 3]).is_err());
    }

    #[test]
    fn check_contains_excludes() {
        assert!(Rule::ContainsDigit { digit: 5 }.check(&[1, 2, 5, 4, 4, 9]).is_ok());
        assert!(Rule::ContainsDigit { digit: 5 }.check(&[1, 2, 3, 4, 4, 9]).is_err());
        assert!(Rule::ExcludesDigit { digit: 9 }.check(&[1, 2, 3, 4, 4, 9]).is_err());
        assert!(Rule::ExcludesDigit { digit: 9 }.check(&[1, 2, 3, 4, 4, 8]).is_ok());
    }

    #[test]
    fn check_parity_and_comparisons() {
        assert!(Rule::PositionParity { pos: 2, even: true }.check(&[1, 1, 4, 1, 1, 1]).is_ok());
        assert!(Rule::PositionParity { pos: 2, even: true }.check(&[1, 1, 5, 1, 1, 1]).is_err());
        assert!(Rule::FirstGreaterThanLast.check(&[5, 0, 0, 0, 0, 4]).is_ok());
        assert!(Rule::FirstGreaterThanLast.check(&[4, 0, 0, 0, 0, 4]).is_err());
        assert!(Rule::ExactlyKEven { count: 3 }.check(&[2, 4, 6, 1, 3, 5]).is_ok());
        assert!(Rule::ExactlyKEven { count: 3 }.check(&[2, 4, 6, 8, 3, 5]).is_err());
        assert!(Rule::NoAdjacentEqual.check(&[1, 2, 1, 2, 1, 2]).is_ok());
        assert!(Rule::NoAdjacentEqual.check(&[1, 2, 2, 3, 1, 2]).is_err());
    }

    /// Apply prunes to domains, for testing propagation.
    fn apply(doms: &mut Domains, prunes: &[Prune]) {
        for p in prunes {
            for d in &p.digits {
                doms.0[p.pos].remove(*d);
            }
        }
    }

    #[test]
    fn propagate_sum_bounds() {
        // Five positions locked at 9; target 54 forces the sixth to 9.
        let mut doms = Domains::full();
        for i in 0..5 {
            doms.assign(i, 9);
        }
        let r = Rule::SumEquals { target: 54 };
        let prunes = r.propagate(&doms).unwrap();
        let mut doms2 = doms;
        apply(&mut doms2, &prunes);
        assert_eq!(doms2.0[5].single(), Some(9));
    }

    #[test]
    fn propagate_sum_conflict() {
        let mut doms = Domains::full();
        for i in 0..6 {
            doms.assign(i, 0);
        }
        assert!(Rule::SumEquals { target: 10 }.propagate(&doms).is_err());
    }

    #[test]
    fn propagate_contains_forces_last_holder() {
        // Digit 7 pruned everywhere except position 3.
        let mut doms = Domains::full();
        for pos in [0usize, 1, 2, 4, 5] {
            doms.0[pos].remove(7);
        }
        let r = Rule::ContainsDigit { digit: 7 };
        let prunes = r.propagate(&doms).unwrap();
        let mut doms2 = doms;
        apply(&mut doms2, &prunes);
        assert_eq!(doms2.0[3].single(), Some(7));
    }

    #[test]
    fn propagate_first_gt_last_prunes_bounds() {
        let doms = Domains::full();
        let prunes = Rule::FirstGreaterThanLast.propagate(&doms).unwrap();
        let mut doms2 = doms;
        apply(&mut doms2, &prunes);
        // First digit can't be 0 (nothing smaller exists for the last digit).
        assert!(!doms2.0[0].contains(0));
        // Last digit can't be 9 (nothing larger exists for the first digit).
        assert!(!doms2.0[5].contains(9));
    }

    #[test]
    fn propagate_exactly_k_even_quota_met() {
        let mut doms = Domains::full();
        doms.assign(0, 2);
        doms.assign(1, 4);
        let prunes = Rule::ExactlyKEven { count: 2 }.propagate(&doms).unwrap();
        let mut doms2 = doms;
        apply(&mut doms2, &prunes);
        for pos in 2..6 {
            assert_eq!(doms2.0[pos].0 & EVEN_MASK, 0, "position {pos} should be odd-only");
        }
    }

    #[test]
    fn propagate_max_repeat_blocks_third() {
        let mut doms = Domains::full();
        doms.assign(0, 5);
        doms.assign(1, 5);
        let prunes = Rule::MaxRepeat2.propagate(&doms).unwrap();
        let mut doms2 = doms;
        apply(&mut doms2, &prunes);
        for pos in 2..6 {
            assert!(!doms2.0[pos].contains(5));
        }
    }

    #[test]
    fn propagate_no_adjacent() {
        let mut doms = Domains::full();
        doms.assign(2, 8);
        let prunes = Rule::NoAdjacentEqual.propagate(&doms).unwrap();
        let mut doms2 = doms;
        apply(&mut doms2, &prunes);
        assert!(!doms2.0[1].contains(8));
        assert!(!doms2.0[3].contains(8));
        assert!(doms2.0[0].contains(8));
    }

    #[test]
    fn int_to_code_roundtrip() {
        assert_eq!(int_to_code(0), [0, 0, 0, 0, 0, 0]);
        assert_eq!(int_to_code(123456), [1, 2, 3, 4, 5, 6]);
        assert_eq!(int_to_code(999999), [9, 9, 9, 9, 9, 9]);
    }

    #[test]
    fn funnel_monotone() {
        let rules = vec![
            Rule::SumEquals { target: 21 },
            Rule::MaxRepeat2,
            Rule::ContainsDigit { digit: 3 },
        ];
        let f = count_funnel(&rules);
        assert_eq!(f.len(), 3);
        assert!(f[0] >= f[1] && f[1] >= f[2]);
        assert!(f[2] > 0);
    }

    #[test]
    fn sample_rules_distinct_kinds() {
        let mut rng = SplitMix64::new(1234);
        for _ in 0..50 {
            let rules = sample_rules(&mut rng);
            assert_eq!(rules.len(), 3);
            let kinds: Vec<std::mem::Discriminant<Rule>> =
                rules.iter().map(std::mem::discriminant).collect();
            assert!(kinds[0] != kinds[1] && kinds[1] != kinds[2] && kinds[0] != kinds[2]);
        }
    }

    #[test]
    fn full_domain_propagation_never_conflicts() {
        // On untouched domains, no rule may claim unsatisfiability.
        let mut rng = SplitMix64::new(99);
        let doms = Domains::full();
        for _ in 0..100 {
            for rule in sample_rules(&mut rng) {
                assert!(rule.propagate(&doms).is_ok(), "rule {rule:?} conflicted on full domains");
            }
        }
    }
}
