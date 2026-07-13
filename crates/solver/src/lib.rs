//! WASM API surface. Everything here is a thin, stateless wrapper around the
//! core modules: JS passes plain JSON-ish values in, gets JSON-ish values out.
//! The secret code never crosses into `crack_step` — only feedback does.

mod cnf;
mod domain;
mod engine;
mod feedback;
mod narrate;
mod rng;
mod rules;
mod trace;

use engine::Constraint;
use feedback::{learn, GuessFeedback};
use rng::SplitMix64;
use rules::{count_funnel, sample_rules, Rule};
use serde::{Deserialize, Serialize};
use trace::{Stats, TraceEvent};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn init() {
    console_error_panic_hook::set_once();
}

/// Trace events per crack step; beyond this the engine summarizes.
const TRACE_CAP: usize = 3000;

#[derive(Serialize)]
struct RuleOut {
    rule: Rule,
    description: String,
    short: String,
}

#[derive(Serialize)]
struct PuzzleOut {
    rules: Vec<RuleOut>,
    /// Codes surviving rule 1, rules 1–2, all 3 (out of 1,000,000).
    funnel: Vec<u32>,
    total_space: u32,
    /// How many rule triples were sampled before one qualified.
    attempts: u32,
    crosscheck: cnf::CnfReport,
}

fn generate_puzzle_core(seed: u64) -> PuzzleOut {
    let mut rng = SplitMix64::new(seed ^ 0xD1B5_4A32_D192_ED03);
    let mut attempts = 0u32;
    let mut chosen: Option<(Vec<Rule>, Vec<u32>)> = None;
    for _ in 0..200 {
        attempts += 1;
        let rules = sample_rules(&mut rng);
        let funnel = count_funnel(&rules);
        // A good puzzle: every rule visibly carves the space down, and enough
        // codes survive that the user has real freedom picking one.
        if funnel[2] >= 100
            && funnel[2] <= 400_000
            && funnel[0] < 1_000_000
            && funnel[1] < funnel[0]
            && funnel[2] < funnel[1]
        {
            chosen = Some((rules, funnel));
            break;
        }
    }
    let (rules, funnel) = chosen.unwrap_or_else(|| {
        // Statistically unreachable, but never leave the UI without a puzzle.
        let rules = vec![
            Rule::SumEquals { target: 21 },
            Rule::MaxRepeat2,
            Rule::ContainsDigit { digit: 3 },
        ];
        let funnel = count_funnel(&rules);
        (rules, funnel)
    });
    let crosscheck = cnf::check_sat(&rules, &[], None);
    PuzzleOut {
        rules: rules
            .into_iter()
            .map(|r| RuleOut {
                description: r.description(),
                short: r.short_label(),
                rule: r,
            })
            .collect(),
        funnel,
        total_space: 1_000_000,
        attempts,
        crosscheck,
    }
}

#[wasm_bindgen]
pub fn generate_puzzle(seed: u32) -> JsValue {
    serde_wasm_bindgen::to_value(&generate_puzzle_core(seed as u64)).unwrap()
}

#[derive(Serialize)]
struct RuleVerdict {
    pass: bool,
    detail: String,
}

#[derive(Serialize)]
struct CheckOut {
    valid_format: bool,
    accepted: bool,
    per_rule: Vec<RuleVerdict>,
}

fn parse_code(code: &str) -> Option<[u8; 6]> {
    let digits: Vec<u8> = code
        .chars()
        .filter_map(|c| c.to_digit(10).map(|d| d as u8))
        .collect();
    if digits.len() == 6 && code.chars().count() == 6 {
        let mut out = [0u8; 6];
        out.copy_from_slice(&digits);
        Some(out)
    } else {
        None
    }
}

fn check_code_core(code: &str, rules: &[Rule]) -> CheckOut {
    match parse_code(code) {
        None => CheckOut {
            valid_format: false,
            accepted: false,
            per_rule: rules
                .iter()
                .map(|_| RuleVerdict {
                    pass: false,
                    detail: "enter all six digits first".to_string(),
                })
                .collect(),
        },
        Some(c) => {
            let per_rule: Vec<RuleVerdict> = rules
                .iter()
                .map(|r| match r.check(&c) {
                    Ok(()) => RuleVerdict {
                        pass: true,
                        detail: "satisfied".to_string(),
                    },
                    Err(reason) => RuleVerdict {
                        pass: false,
                        detail: reason,
                    },
                })
                .collect();
            CheckOut {
                valid_format: true,
                accepted: per_rule.iter().all(|v| v.pass),
                per_rule,
            }
        }
    }
}

#[wasm_bindgen]
pub fn check_code(code: &str, rules: JsValue) -> Result<JsValue, JsValue> {
    let rules: Vec<Rule> =
        serde_wasm_bindgen::from_value(rules).map_err(|e| JsValue::from_str(&e.to_string()))?;
    Ok(serde_wasm_bindgen::to_value(&check_code_core(code, &rules)).unwrap())
}

#[derive(Serialize)]
struct StepOut {
    event: TraceEvent,
    text: String,
}

#[derive(Serialize)]
struct ConstraintOut {
    short: String,
    description: String,
    learned: bool,
}

#[derive(Serialize)]
struct CrackOut {
    /// The solver's next guess, or None if the constraints admit no code.
    guess: Option<String>,
    steps: Vec<StepOut>,
    stats: Stats,
    constraints: Vec<ConstraintOut>,
    crosscheck: cnf::CnfReport,
}

#[derive(Deserialize)]
struct CrackIn {
    rules: Vec<Rule>,
    history: Vec<GuessFeedback>,
    seed: u32,
}

fn crack_step_core(input: CrackIn) -> CrackOut {
    let mut constraints: Vec<Constraint> =
        input.rules.iter().cloned().map(Constraint::Rule).collect();
    let mut learned_all = vec![];
    for fb in &input.history {
        for l in learn(fb) {
            learned_all.push(l.clone());
            constraints.push(Constraint::Learned(l));
        }
    }

    // Distinct deterministic seed per round.
    let seed = (input.seed as u64) ^ ((input.history.len() as u64 + 1).wrapping_mul(0x9E37_79B9));
    let outcome = engine::solve(&constraints, seed, TRACE_CAP);

    let labels: Vec<String> = constraints.iter().map(|c| c.short_label()).collect();
    let steps = outcome
        .trace
        .into_iter()
        .map(|event| StepOut {
            text: narrate::text(&event, &labels),
            event,
        })
        .collect();

    let crosscheck = cnf::check_sat(&input.rules, &learned_all, outcome.solution.as_ref());

    CrackOut {
        guess: outcome
            .solution
            .map(|c| c.iter().map(|d| d.to_string()).collect()),
        steps,
        stats: outcome.stats,
        constraints: constraints
            .iter()
            .map(|c| ConstraintOut {
                short: c.short_label(),
                description: c.description(),
                learned: c.is_learned(),
            })
            .collect(),
        crosscheck,
    }
}

#[wasm_bindgen]
pub fn crack_step(input: JsValue) -> Result<JsValue, JsValue> {
    let input: CrackIn =
        serde_wasm_bindgen::from_value(input).map_err(|e| JsValue::from_str(&e.to_string()))?;
    Ok(serde_wasm_bindgen::to_value(&crack_step_core(input)).unwrap())
}

#[derive(Serialize)]
struct FeedbackOut {
    exact: u8,
    partial: u8,
}

/// Feedback for a guess against a secret — used by the UI's feedback pegs.
/// (This runs in JS-land conceptually; it lives here so the multiset logic
/// exists exactly once.)
#[wasm_bindgen]
pub fn feedback_for(secret: &str, guess: &str) -> Result<JsValue, JsValue> {
    let s = parse_code(secret).ok_or_else(|| JsValue::from_str("bad secret"))?;
    let g = parse_code(guess).ok_or_else(|| JsValue::from_str("bad guess"))?;
    let (exact, partial) = feedback::compute_feedback(&s, &g);
    Ok(serde_wasm_bindgen::to_value(&FeedbackOut { exact, partial }).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_puzzles_are_valid() {
        for seed in 0..10u64 {
            let p = generate_puzzle_core(seed);
            assert_eq!(p.rules.len(), 3);
            assert!(p.funnel[2] >= 100, "seed {seed}: funnel {:?}", p.funnel);
            assert!(p.crosscheck.sat, "seed {seed}: varisat says unsat");
        }
    }

    #[test]
    fn check_code_explains_failures() {
        let rules = vec![
            Rule::SumEquals { target: 21 },
            Rule::ContainsDigit { digit: 3 },
        ];
        let out = check_code_core("123456", &rules);
        assert!(out.valid_format && out.accepted);
        let out = check_code_core("111111", &rules);
        assert!(!out.accepted);
        assert!(!out.per_rule[0].pass);
        assert!(!out.per_rule[1].pass);
        assert!(out.per_rule[0].detail.contains("6"));
        let out = check_code_core("12345", &rules);
        assert!(!out.valid_format);
    }

    #[test]
    fn crack_step_round_trip() {
        let rules = vec![
            Rule::SumEquals { target: 24 },
            Rule::MaxRepeat2,
            Rule::NoAdjacentEqual,
        ];
        let secret = [3u8, 5, 3, 8, 1, 4]; // sums to 24, obeys the rest
        for r in &rules {
            assert!(r.check(&secret).is_ok());
        }
        let mut history = vec![];
        for round in 0..25 {
            let out = crack_step_core(CrackIn {
                rules: rules.clone(),
                history: history.clone(),
                seed: 12345,
            });
            let guess_str = out.guess.unwrap_or_else(|| {
                panic!("solver gave up at round {round} — feedback made puzzle unsat?")
            });
            assert!(out.crosscheck.sat, "varisat rejected guess {guess_str}");
            assert!(!out.steps.is_empty());
            let guess = parse_code(&guess_str).unwrap();
            let (exact, partial) = feedback::compute_feedback(&secret, &guess);
            if exact == 6 {
                assert!(round < 24, "took too many guesses");
                return;
            }
            history.push(GuessFeedback {
                guess: guess.to_vec(),
                exact,
                partial,
            });
        }
        panic!("failed to crack the code in 25 rounds");
    }
}
