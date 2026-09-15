//! CT-103-DECISION-GATES required suite — the certified threshold and
//! pairwise-comparison early-exit predicates of Theorem 5A.
//!
//! The suite pins the decision-directed gates added to the Contact Atlas
//! scheduler (`truck123d/src/atlas/scheduler.rs`):
//!
//! * the strict threshold decision `V(R) > X` — decide-TRUE (`V_lo > X`),
//!   decide-FALSE (`V_hi < X`), undecided otherwise;
//! * the pairwise comparison `V_1 > V_2` decided on the difference interval
//!   `[L_1 - U_2, U_1 - L_2]` — decide / undecided;
//! * the zero-margin boundary refusal: a bracket whose certified separation is
//!   exactly zero (a value at the threshold, or touching comparison brackets)
//!   refuses to decide;
//! * the certificate carrying the predicate, the tested bracket, the answer,
//!   and the residual margin `delta_needed` when undecided;
//! * preserved scheduler totality: a finite budget still refuses typed.

use truck123d::atlas::contract::{Residual, TraceSpanResidual};
use truck123d::atlas::scheduler::{
    BracketDecision, Candidate, ComparisonGate, DecisionGate, DecisionPredicate, Gate,
    ScheduleBudget, Scheduler, SchedulerRefusal, VolumeBracket,
};

/// A scheduler candidate with support width `width` and the given volume
/// bracket.
fn candidate(width: f64, id: u64, volume: VolumeBracket) -> Candidate {
    Candidate::new(
        Residual::TraceSpan(TraceSpanResidual::new(0.0, width, id, 0)),
        volume,
    )
}

/// A volume bracket, asserting the ordering through the contract constructor.
fn bracket(v_lo: f64, v_hi: f64) -> VolumeBracket {
    VolumeBracket::new(v_lo, v_hi)
}

// ---------------------------------------------------------------------------
// Threshold predicate `V(R) > X`.
// ---------------------------------------------------------------------------

#[test]
fn threshold_decides_true_false_and_undecided() {
    let gate = DecisionGate { x: 5.0 };

    // V_lo = 6 > 5: the bracket is strictly above the threshold.
    assert_eq!(
        gate.decide(&candidate(1.0, 1, bracket(6.0, 7.0))),
        BracketDecision::Above
    );
    // V_hi = 4 < 5: the bracket is strictly below the threshold.
    assert_eq!(
        gate.decide(&candidate(1.0, 1, bracket(3.0, 4.0))),
        BracketDecision::AtOrBelow
    );
    // 4 <= X = 5 <= 6: the threshold falls inside the bracket.
    assert_eq!(
        gate.decide(&candidate(1.0, 1, bracket(4.0, 6.0))),
        BracketDecision::Undecided
    );

    // The gate accepts exactly the decided brackets.
    assert!(gate.accepts(&candidate(1.0, 1, bracket(6.0, 7.0))));
    assert!(gate.accepts(&candidate(1.0, 1, bracket(3.0, 4.0))));
    assert!(!gate.accepts(&candidate(1.0, 1, bracket(4.0, 6.0))));
}

#[test]
fn threshold_certificate_records_the_predicate_and_answer() {
    let gate = DecisionGate { x: 5.0 };

    let true_certificate = gate.certify(&candidate(1.0, 1, bracket(6.0, 7.0)));
    assert_eq!(true_certificate.decided, Some(true));
    assert_eq!(true_certificate.answer(), Some(true));
    assert!(true_certificate.is_decided());
    assert_eq!(true_certificate.bracket, bracket(6.0, 7.0));
    assert_eq!(true_certificate.delta_needed, None);
    assert!(matches!(
        true_certificate.predicate,
        DecisionPredicate::Threshold { x } if x == 5.0
    ));

    let false_certificate = gate.certify(&candidate(1.0, 1, bracket(3.0, 4.0)));
    assert_eq!(false_certificate.decided, Some(false));
    assert_eq!(false_certificate.answer(), Some(false));
    assert_eq!(false_certificate.delta_needed, None);
}

#[test]
fn threshold_undecided_certificate_carries_bracket_and_margin() {
    let gate = DecisionGate { x: 5.0 };
    let certificate = gate.certify(&candidate(1.0, 1, bracket(4.0, 6.0)));

    assert_eq!(certificate.decided, None);
    assert!(!certificate.is_decided());
    assert_eq!(certificate.answer(), None);
    assert_eq!(certificate.bracket, bracket(4.0, 6.0));
    // W = 2, bracket midpoint = 5, |V - X| = 0 -> delta_needed = 2 - 0 = 2.
    assert_eq!(certificate.delta_needed, Some(2.0));

    // An asymmetric bracket: W = 3, midpoint = 5.5, |5.5 - 5| = 0.5.
    let asymmetric = gate.certify(&candidate(1.0, 1, bracket(4.0, 7.0)));
    assert_eq!(asymmetric.decided, None);
    assert_eq!(asymmetric.delta_needed, Some(2.5));
}

// ---------------------------------------------------------------------------
// Zero-margin boundary refusal.
// ---------------------------------------------------------------------------

#[test]
fn threshold_zero_margin_refuses_to_decide() {
    let gate = DecisionGate { x: 5.0 };

    // The value exactly at the threshold: a degenerate bracket.
    assert_eq!(
        gate.decide(&candidate(0.0, 1, bracket(5.0, 5.0))),
        BracketDecision::Undecided
    );
    assert!(!gate.accepts(&candidate(0.0, 1, bracket(5.0, 5.0))));

    // A bracket whose upper bound touches the threshold also has zero margin.
    assert_eq!(
        gate.decide(&candidate(1.0, 1, bracket(4.0, 5.0))),
        BracketDecision::Undecided
    );

    let certificate = gate.certify(&candidate(0.0, 1, bracket(5.0, 5.0)));
    assert_eq!(certificate.decided, None);
    assert_eq!(certificate.bracket, bracket(5.0, 5.0));
    assert_eq!(certificate.delta_needed, Some(0.0));
}

// ---------------------------------------------------------------------------
// Pairwise comparison predicate `V_1 > V_2`.
// ---------------------------------------------------------------------------

#[test]
fn comparison_decides_on_the_difference_interval() {
    // V_1 in [6, 7] > V_2 in [3, 4]: difference [2, 4], lower bound 2 > 0.
    let decided_true = ComparisonGate {
        left: bracket(6.0, 7.0),
        right: bracket(3.0, 4.0),
    };
    assert_eq!(decided_true.difference(), bracket(2.0, 4.0));
    assert_eq!(decided_true.decide(), BracketDecision::Above);
    let certificate = decided_true.certify();
    assert_eq!(certificate.decided, Some(true));
    assert_eq!(certificate.bracket, bracket(2.0, 4.0));
    assert_eq!(certificate.delta_needed, None);
    assert!(matches!(
        certificate.predicate,
        DecisionPredicate::Comparison { .. }
    ));

    // V_1 in [3, 4] <= V_2 in [6, 7]: difference [-4, -2], upper bound < 0.
    let decided_false = ComparisonGate {
        left: bracket(3.0, 4.0),
        right: bracket(6.0, 7.0),
    };
    assert_eq!(decided_false.difference(), bracket(-4.0, -2.0));
    assert_eq!(decided_false.decide(), BracketDecision::AtOrBelow);
    assert_eq!(decided_false.certify().decided, Some(false));
}

#[test]
fn comparison_undecided_carries_difference_bracket_and_margin() {
    // V_1 in [4, 6], V_2 in [5, 5]: difference [-1, 1] straddles zero.
    let gate = ComparisonGate {
        left: bracket(4.0, 6.0),
        right: bracket(5.0, 5.0),
    };
    assert_eq!(gate.difference(), bracket(-1.0, 1.0));
    assert_eq!(gate.decide(), BracketDecision::Undecided);

    let certificate = gate.certify();
    assert_eq!(certificate.decided, None);
    assert_eq!(certificate.bracket, bracket(-1.0, 1.0));
    // Combined width 2, difference midpoint 0 -> delta_needed = 2.
    assert_eq!(certificate.delta_needed, Some(2.0));
}

#[test]
fn comparison_zero_margin_refuses_to_decide() {
    // Identical certified quantities: difference [0, 0], zero separation.
    let identical = ComparisonGate {
        left: bracket(5.0, 5.0),
        right: bracket(5.0, 5.0),
    };
    assert_eq!(identical.difference(), bracket(0.0, 0.0));
    assert_eq!(identical.decide(), BracketDecision::Undecided);
    assert_eq!(identical.certify().decided, None);

    // Touching brackets (L_1 == U_2): difference [-1, 0], zero margin.
    let touching = ComparisonGate {
        left: bracket(4.0, 5.0),
        right: bracket(5.0, 5.0),
    };
    assert_eq!(touching.difference(), bracket(-1.0, 0.0));
    assert_eq!(touching.decide(), BracketDecision::Undecided);
    assert_eq!(touching.certify().decided, None);
}

// ---------------------------------------------------------------------------
// Scheduler integration and preserved totality.
// ---------------------------------------------------------------------------

#[test]
fn scheduler_decision_stops_early_without_convergence() {
    // Width 1.0 is far above any numerical tolerance, but the threshold is
    // already decided, so the run stops before spending a single refinement.
    let mut scheduler = Scheduler::new(DecisionGate { x: 5.0 }, ScheduleBudget::new(4));
    scheduler.push(candidate(1.0, 1, bracket(6.0, 7.0)));

    let certificate = scheduler
        .decide()
        .expect("the threshold decides immediately");
    assert_eq!(certificate.decided, Some(true));
    assert_eq!(certificate.bracket, bracket(6.0, 7.0));
    assert_eq!(scheduler.spent(), 0);
}

#[test]
fn scheduler_totality_preserved_on_undecided_bracket() {
    // An undecided bracket consumes the finite budget and then refuses typed,
    // carrying the current bracket (Theorem 26).
    let mut scheduler = Scheduler::new(DecisionGate { x: 5.0 }, ScheduleBudget::new(3));
    scheduler.push(candidate(1.0, 1, bracket(4.0, 6.0)));

    let refusal = scheduler
        .decide()
        .expect_err("the predicate never decides within the budget");
    match refusal {
        SchedulerRefusal::BudgetExhausted { bracket: current } => {
            assert_eq!(current, bracket(4.0, 6.0));
        }
        SchedulerRefusal::EmptyQueue { .. } => panic!("expected budget exhaustion"),
    }
    assert_eq!(scheduler.spent(), 3);
}

#[test]
fn scheduler_zero_margin_bracket_refuses_typed() {
    // A degenerate zero-margin bracket cannot refine, so the queue drains and
    // the scheduler refuses typed instead of deciding the boundary.
    let mut scheduler = Scheduler::new(DecisionGate { x: 5.0 }, ScheduleBudget::new(3));
    scheduler.push(candidate(0.0, 1, bracket(5.0, 5.0)));

    let refusal = scheduler
        .decide()
        .expect_err("the zero margin refuses to decide");
    assert!(matches!(refusal, SchedulerRefusal::EmptyQueue { .. }));
    assert_eq!(refusal.bracket(), bracket(5.0, 5.0));
    assert_eq!(scheduler.spent(), 1);
}
