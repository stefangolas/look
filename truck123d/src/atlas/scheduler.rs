//! CT-000-ATLAS-CONTRACT-SHIM — the frozen Contact Atlas scheduler contract.
//!
//! The scheduler is deterministic best-first over descending residual width,
//! tie-broken by ascending `canonical_id`, with finite budget accounting. It is
//! total: an empty queue or an exhausted budget yields a typed refusal carrying
//! the current volume bracket (Theorem 26).
//!
//! Three [`Gate`] implementations freeze the acceptance criteria:
//!
//! * [`AbsoluteWidthGate`] — `W <= tau`;
//! * [`MixedWidthGate`] — `W <= eps_abs + eps_rel * max(V_lo, 0)` (Theorem 5);
//! * [`DecisionGate`] — the decision predicates `V_lo > X` / `V_hi <= X`
//!   (Theorem 5A).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};

use crate::atlas::contract::Residual;

/// A closed volume bracket `[v_lo, v_hi]`, `v_lo <= v_hi`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VolumeBracket {
    /// The certified lower bound.
    pub v_lo: f64,
    /// The certified upper bound.
    pub v_hi: f64,
}

impl VolumeBracket {
    /// Builds a bracket, asserting `v_lo <= v_hi` in debug builds.
    pub fn new(v_lo: f64, v_hi: f64) -> Self {
        debug_assert!(v_lo <= v_hi, "volume bracket out of order");
        VolumeBracket { v_lo, v_hi }
    }

    /// The bracket width `v_hi - v_lo`.
    pub fn width(&self) -> f64 {
        self.v_hi - self.v_lo
    }
}

/// One scheduler item: a residual together with its certified volume bracket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    /// The residual under refinement.
    pub residual: Residual,
    /// The residual's certified volume bracket.
    pub volume: VolumeBracket,
}

impl Candidate {
    /// Builds a candidate.
    pub fn new(residual: Residual, volume: VolumeBracket) -> Self {
        Candidate { residual, volume }
    }

    /// The residual's support width `W`.
    pub fn width(&self) -> f64 {
        let phi = self.residual.phi();
        phi[1] - phi[0]
    }

    /// The residual's deterministic identity.
    pub fn canonical_id(&self) -> u64 {
        self.residual.canonical_id()
    }
}

/// The acceptance gate the scheduler consults before refining.
pub trait Gate {
    /// Whether the candidate is already resolved at the gate's criterion.
    fn accepts(&self, candidate: &Candidate) -> bool;
}

/// Absolute gate: `W <= tau`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AbsoluteWidthGate {
    /// The absolute width tolerance.
    pub tau: f64,
}

impl Gate for AbsoluteWidthGate {
    fn accepts(&self, candidate: &Candidate) -> bool {
        candidate.width() <= self.tau
    }
}

/// Mixed gate: `W <= eps_abs + eps_rel * max(V_lo, 0)` (Theorem 5).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MixedWidthGate {
    /// The absolute tolerance term.
    pub eps_abs: f64,
    /// The relative tolerance term.
    pub eps_rel: f64,
}

impl Gate for MixedWidthGate {
    fn accepts(&self, candidate: &Candidate) -> bool {
        let threshold = self.eps_abs + self.eps_rel * candidate.volume.v_lo.max(0.0);
        candidate.width() <= threshold
    }
}

/// The three-valued decision of a [`DecisionGate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BracketDecision {
    /// `V_lo > X`: the bracket lies strictly above the threshold.
    Above,
    /// `V_hi <= X`: the bracket lies at or below the threshold.
    AtOrBelow,
    /// The threshold falls inside the bracket.
    Undecided,
}

/// Decision gate: accepts exactly when `V_lo > X` or `V_hi <= X`
/// (Theorem 5A).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DecisionGate {
    /// The decision threshold.
    pub x: f64,
}

impl DecisionGate {
    /// The three-valued decision of the candidate's bracket against `X`.
    pub fn decide(&self, candidate: &Candidate) -> BracketDecision {
        if candidate.volume.v_lo > self.x {
            BracketDecision::Above
        } else if candidate.volume.v_hi <= self.x {
            BracketDecision::AtOrBelow
        } else {
            BracketDecision::Undecided
        }
    }
}

impl Gate for DecisionGate {
    fn accepts(&self, candidate: &Candidate) -> bool {
        !matches!(self.decide(candidate), BracketDecision::Undecided)
    }
}

/// The finite scheduler budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleBudget {
    /// The maximum number of refinement steps.
    pub max_refinements: u64,
}

impl ScheduleBudget {
    /// Builds a budget of `max_refinements` refinement steps.
    pub fn new(max_refinements: u64) -> Self {
        ScheduleBudget { max_refinements }
    }
}

/// The typed scheduler refusal, always carrying the current volume bracket
/// (Theorem 26).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchedulerRefusal {
    /// The queue drained before the gate accepted.
    EmptyQueue {
        /// The current volume bracket.
        bracket: VolumeBracket,
    },
    /// The refinement budget was exhausted before the gate accepted.
    BudgetExhausted {
        /// The current volume bracket.
        bracket: VolumeBracket,
    },
}

impl SchedulerRefusal {
    /// The current volume bracket carried by this refusal.
    pub fn bracket(self) -> VolumeBracket {
        match self {
            SchedulerRefusal::EmptyQueue { bracket }
            | SchedulerRefusal::BudgetExhausted { bracket } => bracket,
        }
    }
}

/// A best-first queue entry: greater width pops first; equal widths pop by
/// ascending `canonical_id`.
#[derive(Debug, Clone)]
struct QueueEntry {
    candidate: Candidate,
}

impl PartialEq for QueueEntry {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for QueueEntry {}

impl PartialOrd for QueueEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for QueueEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.candidate
            .width()
            .total_cmp(&other.candidate.width())
            .then_with(|| {
                other
                    .candidate
                    .canonical_id()
                    .cmp(&self.candidate.canonical_id())
            })
    }
}

/// Deterministic best-first refinement scheduler.
#[derive(Debug, Clone)]
pub struct Scheduler<G: Gate> {
    gate: G,
    budget: ScheduleBudget,
    queue: BinaryHeap<QueueEntry>,
    spent: u64,
    current: VolumeBracket,
}

impl<G: Gate> Scheduler<G> {
    /// Builds an empty scheduler with a gate and a finite budget.
    pub fn new(gate: G, budget: ScheduleBudget) -> Self {
        Scheduler {
            gate,
            budget,
            queue: BinaryHeap::new(),
            spent: 0,
            current: VolumeBracket::new(0.0, 0.0),
        }
    }

    /// Pushes one candidate.
    pub fn push(&mut self, candidate: Candidate) {
        self.current = candidate.volume;
        self.queue.push(QueueEntry { candidate });
    }

    /// The number of queued candidates.
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Pops the best candidate (descending width, then ascending id).
    pub fn pop(&mut self) -> Option<Candidate> {
        let entry = self.queue.pop()?;
        self.current = entry.candidate.volume;
        Some(entry.candidate)
    }

    /// The scheduler's finite budget.
    pub fn budget(&self) -> ScheduleBudget {
        self.budget
    }

    /// The number of refinement steps spent.
    pub fn spent(&self) -> u64 {
        self.spent
    }

    /// The current volume bracket (the last popped or pushed candidate's).
    pub fn current_bracket(&self) -> VolumeBracket {
        self.current
    }

    /// Runs the scheduler: pop the best candidate, accept it if the gate does,
    /// otherwise refine it into children while the budget lasts. An empty queue
    /// or an exhausted budget is a typed refusal carrying the current bracket.
    pub fn run(&mut self) -> Result<Candidate, SchedulerRefusal> {
        loop {
            let Some(candidate) = self.pop() else {
                return Err(SchedulerRefusal::EmptyQueue {
                    bracket: self.current,
                });
            };
            if self.gate.accepts(&candidate) {
                return Ok(candidate);
            }
            if self.spent >= self.budget.max_refinements {
                return Err(SchedulerRefusal::BudgetExhausted {
                    bracket: candidate.volume,
                });
            }
            self.spent += 1;
            for child in candidate.residual.refine() {
                self.queue.push(QueueEntry {
                    candidate: Candidate {
                        residual: child,
                        volume: candidate.volume,
                    },
                });
            }
        }
    }
}
