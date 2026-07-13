//! Turns trace events into the plain-English sentences shown in the
//! narration panel. `labels` maps constraint ids to their short names.

use crate::trace::TraceEvent;

fn fmt_code(code: &[u8]) -> String {
    code.iter().map(|d| d.to_string()).collect()
}

fn fmt_digits(digits: &[u8]) -> String {
    match digits {
        [] => String::new(),
        [d] => d.to_string(),
        [rest @ .., last] => format!(
            "{} and {last}",
            rest.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(", ")
        ),
    }
}

fn label(labels: &[String], i: usize) -> String {
    labels.get(i).cloned().unwrap_or_else(|| format!("constraint {i}"))
}

pub fn text(ev: &TraceEvent, labels: &[String]) -> String {
    match ev {
        TraceEvent::Start { constraints } => format!(
            "The solver starts with every digit 0–9 open in all six positions — 1,000,000 possible codes — and {} constraints to honour: {}.",
            constraints.len(),
            constraints.join(" · ")
        ),
        TraceEvent::Decide { level, why, .. } => format!(
            "No more forced moves, so the solver makes a guess (decision level {level}): {why}. This opens a new branch of the search tree."
        ),
        TraceEvent::Prune { constraint, pos, digits, reason, .. } => {
            let many = digits.len() != 1;
            format!(
                "[{}] rules out {} {} for position {}: {}.",
                label(labels, *constraint),
                if many { "digits" } else { "the digit" },
                fmt_digits(digits),
                pos + 1,
                reason
            )
        }
        TraceEvent::Implied { constraint, pos, digit, .. } => format!(
            "That pruning leaves exactly one option: position {} must be {digit}. The solver deduced this — no guessing involved (credit: [{}]).",
            pos + 1,
            label(labels, *constraint)
        ),
        TraceEvent::Conflict { constraint, reason, .. } => match constraint {
            Some(c) => format!(
                "Dead end — [{}] can no longer be satisfied: {}. The solver must undo a guess.",
                label(labels, *c),
                reason
            ),
            None => format!("Dead end: {reason}. The solver must undo a guess."),
        },
        TraceEvent::Backtrack { pos, digit, to_level, .. } => format!(
            "Backtracking: the guess “position {} = {digit}” led nowhere, so it is undone and the search returns to level {to_level}.",
            pos + 1
        ),
        TraceEvent::CandidateFound { code, .. } => format!(
            "All six positions are pinned down — candidate code {} satisfies every active constraint.",
            fmt_code(code)
        ),
        TraceEvent::Unsatisfiable {} => {
            "The search space is exhausted: the solver has PROVEN that no code can satisfy every constraint at once.".to_string()
        }
        TraceEvent::Summarized { suppressed } => format!(
            "…{suppressed} further micro-steps were fast-forwarded to keep the story readable."
        ),
    }
}
