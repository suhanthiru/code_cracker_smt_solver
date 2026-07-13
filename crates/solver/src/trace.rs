//! Trace events — the explainability backbone. The engine emits one event per
//! internal step; the frontend replays them to animate the grid, tree, graph
//! and narration.

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TraceEvent {
    /// Search begins. Carries a label per active constraint (index = id).
    Start {
        constraints: Vec<String>,
    },
    /// The solver commits a trial assignment (a branch in the search tree).
    Decide {
        level: u32,
        pos: usize,
        digit: u8,
        why: String,
    },
    /// A constraint eliminated digits from a position's domain.
    Prune {
        level: u32,
        constraint: usize,
        pos: usize,
        digits: Vec<u8>,
        reason: String,
    },
    /// Pruning left exactly one digit: the position was deduced, not guessed.
    Implied {
        level: u32,
        constraint: usize,
        pos: usize,
        digit: u8,
    },
    /// A dead end: a constraint is unsatisfiable or a domain ran empty.
    Conflict {
        level: u32,
        constraint: Option<usize>,
        pos: Option<usize>,
        reason: String,
    },
    /// The solver undoes a failed decision.
    Backtrack {
        from_level: u32,
        to_level: u32,
        pos: usize,
        digit: u8,
    },
    /// Every position is down to one digit: a full candidate code.
    CandidateFound {
        level: u32,
        code: Vec<u8>,
    },
    /// The active constraints admit no code at all.
    Unsatisfiable {},
    /// Trace was capped; this many further events were elided.
    Summarized {
        suppressed: u32,
    },
}

/// Search statistics for the stats readout in the UI.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Stats {
    pub decisions: u32,
    pub prunes: u32,
    pub pruned_digits: u32,
    pub implications: u32,
    pub conflicts: u32,
    pub backtracks: u32,
    pub max_depth: u32,
}
