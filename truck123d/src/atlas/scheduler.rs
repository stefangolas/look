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
//! * [`DecisionGate`] — the threshold decision predicate `V_lo > X` /
//!   `V_hi < X` (Theorem 5A), with the pairwise comparison `V_1 > V_2`
//!   ([`ComparisonGate`]) decided on the difference interval. A
//!   [`DecisionCertificate`] records the predicate and the answer, or the
//!   residual margin still required to decide.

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
    /// `V_hi < X`: the bracket lies strictly below the threshold. The exact
    /// boundary `V_hi == X` carries zero certified margin and refuses to
    /// decide (Theorem 5A's boundary case).
    AtOrBelow,
    /// The threshold falls inside the bracket.
    Undecided,
}

/// The strict three-valued decision of a bracket against the threshold `x`
/// (Theorem 5A).
///
/// Decides [`BracketDecision::Above`] exactly when `v_lo > x` and
/// [`BracketDecision::AtOrBelow`] exactly when `v_hi < x`; both carry a
/// strictly positive certified margin. Every other bracket is
/// [`BracketDecision::Undecided`], including the zero-margin boundary
/// `v_hi == x`, which refuses to decide.
pub fn decide_bracket(bracket: VolumeBracket, x: f64) -> BracketDecision {
    if bracket.v_lo > x {
        BracketDecision::Above
    } else if bracket.v_hi < x {
        BracketDecision::AtOrBelow
    } else {
        BracketDecision::Undecided
    }
}

/// The difference bracket `[L_1 - U_2, U_1 - L_2]` of the pairwise comparison
/// `V_1 > V_2`, with `V_1` in `left` and `V_2` in `right`.
pub fn difference_bracket(left: VolumeBracket, right: VolumeBracket) -> VolumeBracket {
    VolumeBracket::new(left.v_lo - right.v_hi, left.v_hi - right.v_lo)
}

/// The residual decision margin `W - |V(R) - X|` of a bracket (Theorem 5A),
/// with the bracket midpoint standing in for the certified value `V(R)`.
///
/// This is the width the caller must still remove before the predicate can be
/// decided, so an undecided caller can use it as the next refinement
/// tolerance. A decided bracket carries a strictly positive certified
/// separation and reports a margin of `0.0`.
pub fn residual_margin(bracket: VolumeBracket, x: f64) -> f64 {
    let width = bracket.width();
    let midpoint = bracket.v_lo + width * 0.5;
    (width - (midpoint - x).abs()).max(0.0)
}

/// The Theorem 5A predicate a [`DecisionCertificate`] answers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DecisionPredicate {
    /// The threshold predicate `V(R) > X`.
    Threshold {
        /// The decision threshold.
        x: f64,
    },
    /// The pairwise comparison `V_1 > V_2`.
    Comparison {
        /// The left bracket `V_1` in `[L_1, U_1]`.
        left: VolumeBracket,
        /// The right bracket `V_2` in `[L_2, U_2]`.
        right: VolumeBracket,
    },
}

/// A certified Theorem 5A decision: the predicate, the bracket it was tested
/// on, and either the answer or the residual margin still required.
///
/// `decided == Some(_)` records that the predicate was decided on this
/// bracket; `decided == None` records an undecided bracket that carries the
/// residual margin `delta_needed`. The flag exists so a caller cannot mistake
/// an early decision (which may be a wide, unconverged bracket) for a
/// numerically converged one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DecisionCertificate {
    /// The predicate that was tested.
    pub predicate: DecisionPredicate,
    /// The bracket the decision was tested on: `[V_lo, V_hi]` for a threshold,
    /// or the difference bracket `[L_1 - U_2, U_1 - L_2]` for a comparison.
    pub bracket: VolumeBracket,
    /// `Some(answer)` when the predicate is decided, `None` when undecided.
    pub decided: Option<bool>,
    /// `Some(margin)` when undecided: the residual margin the caller must
    /// still remove. `None` when decided.
    pub delta_needed: Option<f64>,
}

impl DecisionCertificate {
    /// Whether the predicate is decided.
    pub fn is_decided(&self) -> bool {
        self.decided.is_some()
    }

    /// The predicate's truth value when decided.
    pub fn answer(&self) -> Option<bool> {
        self.decided
    }
}

/// Builds the certificate for `bracket` against the threshold `x` under
/// `predicate`.
fn certificate(
    predicate: DecisionPredicate,
    bracket: VolumeBracket,
    x: f64,
) -> DecisionCertificate {
    match decide_bracket(bracket, x) {
        BracketDecision::Above => DecisionCertificate {
            predicate,
            bracket,
            decided: Some(true),
            delta_needed: None,
        },
        BracketDecision::AtOrBelow => DecisionCertificate {
            predicate,
            bracket,
            decided: Some(false),
            delta_needed: None,
        },
        BracketDecision::Undecided => DecisionCertificate {
            predicate,
            bracket,
            decided: None,
            delta_needed: Some(residual_margin(bracket, x)),
        },
    }
}

/// Decision gate: accepts exactly when `V_lo > X` or `V_hi < X`
/// (Theorem 5A). The boundary `V_lo <= X <= V_hi` is undecided, and the exact
/// zero-margin case `V_hi == X` refuses rather than deciding.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DecisionGate {
    /// The decision threshold.
    pub x: f64,
}

impl DecisionGate {
    /// The three-valued decision of the candidate's bracket against `X`.
    pub fn decide(&self, candidate: &Candidate) -> BracketDecision {
        decide_bracket(candidate.volume, self.x)
    }

    /// The certified decision of the candidate's bracket against `X`, carrying
    /// the residual margin when undecided (Theorem 5A).
    pub fn certify(&self, candidate: &Candidate) -> DecisionCertificate {
        certificate(
            DecisionPredicate::Threshold { x: self.x },
            candidate.volume,
            self.x,
        )
    }
}

impl Gate for DecisionGate {
    fn accepts(&self, candidate: &Candidate) -> bool {
        !matches!(self.decide(candidate), BracketDecision::Undecided)
    }
}

/// Comparison gate: the pairwise predicate `V_1 > V_2`, decided on the
/// difference interval `[L_1 - U_2, U_1 - L_2]` (Theorem 5A). The comparison
/// is certified TRUE when `L_1 > U_2` and FALSE when `U_1 < L_2`; a touching
/// difference endpoint (zero margin) refuses to decide.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ComparisonGate {
    /// The left bracket `V_1` in `[L_1, U_1]`.
    pub left: VolumeBracket,
    /// The right bracket `V_2` in `[L_2, U_2]`.
    pub right: VolumeBracket,
}

impl ComparisonGate {
    /// The difference bracket `[L_1 - U_2, U_1 - L_2]`.
    pub fn difference(&self) -> VolumeBracket {
        difference_bracket(self.left, self.right)
    }

    /// The three-valued decision of `V_1 > V_2` on the difference interval.
    pub fn decide(&self) -> BracketDecision {
        decide_bracket(self.difference(), 0.0)
    }

    /// The certified decision of `V_1 > V_2`, carrying the residual margin
    /// when undecided (Theorem 5A).
    pub fn certify(&self) -> DecisionCertificate {
        certificate(
            DecisionPredicate::Comparison {
                left: self.left,
                right: self.right,
            },
            self.difference(),
            0.0,
        )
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

impl Scheduler<DecisionGate> {
    /// Runs the scheduler to a threshold decision (Theorem 5A). The run stops
    /// the moment the bracket decides the predicate, which may be long before
    /// the bracket is numerically converged; an empty queue or an exhausted
    /// budget is still a typed refusal carrying the current bracket
    /// (Theorem 26).
    pub fn decide(&mut self) -> Result<DecisionCertificate, SchedulerRefusal> {
        let candidate = self.run()?;
        Ok(self.gate.certify(&candidate))
    }
}
