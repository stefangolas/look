//! BC-SHIM-1 contract tests: the fixture kit parses and asserts, every
//! refusing constructor refuses, and the `DeviationUncertified` P5-only pin is
//! machine-checked. No solver is called to build or check a fixture.
#![deny(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use truck_epistemics::fixture::{BcFixture, ExpectedOutcome, SCHEMA_V1, Scenario};
use truck_epistemics::{
    BooleanWithPolicy, LocatedRefusal, LocationBox, OperandSide, Outcome, P2Grade,
    P2GradeRequirement, PerProperty, Policy, PropertyId, PropertyLedger, RefusalKind,
    RefusalLocation, Requirement, SeamPair, TrimEdge, TrimLoop, TrimmedFace, VertexId,
};

fn load(name: &str) -> BcFixture {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(format!("{name}.json"));
    let text = fs::read_to_string(&path).expect("fixture file is readable");
    let fixture: BcFixture = serde_json::from_str(&text).expect("fixture parses as bc_fixture.v1");
    assert_eq!(fixture.schema, SCHEMA_V1);
    fixture
}

fn round_trip(fixture: &BcFixture) {
    let text = serde_json::to_string(fixture).expect("fixture re-serializes");
    let again: BcFixture = serde_json::from_str(&text).expect("fixture re-parses");
    assert_eq!(*fixture, again); // H-3: exact round-trip equality is the fixture ground truth
}

fn round_trip_ledger(ledger: &PropertyLedger) {
    let text = serde_json::to_string(ledger).expect("ledger serializes");
    let again: PropertyLedger = serde_json::from_str(&text).expect("ledger re-parses");
    assert_eq!(*ledger, again); // H-3: ledger skeleton round-trip equality
}

fn param_box() -> LocationBox {
    LocationBox::Param {
        u: (0.0, 1.0),
        v: (0.0, 1.0),
    }
}

fn refusal_location() -> RefusalLocation {
    RefusalLocation {
        side: OperandSide::A,
        face: None,
        patch_pair: None,
        at: param_box(),
    }
}

fn closed_loop() -> TrimLoop<()> {
    let edges = (0..4)
        .map(|_| TrimEdge {
            pcurve: (),
            world: (),
            twin: None,
        })
        .collect();
    let vertices = vec![
        VertexId(0),
        VertexId(1),
        VertexId(2),
        VertexId(3),
        VertexId(0),
    ];
    TrimLoop { edges, vertices }
}

// ---------------------------------------------------------------------------
// Part D - the fixture kit
// ---------------------------------------------------------------------------

#[test]
fn crossing_pair_asserts_types_and_ledger_round_trips() {
    let fx = load("crossing_pair");
    fx.policy.validate().expect("policy validates");
    round_trip(&fx);
    round_trip_ledger(&fx.expected.ledger);
    assert!(matches!(fx.expected.outcome, ExpectedOutcome::Delivered));
    assert!(!fx.expected.ledger.decisions.is_empty());
    assert!(
        fx.expected
            .ledger
            .decisions
            .iter()
            .all(|d| d.grade == P2Grade::Certified)
    );
}

#[test]
fn tangential_pair_within_budget_snaps() {
    let fx = load("tangential_pair_within_budget");
    fx.policy.validate().expect("policy validates");
    round_trip(&fx);
    round_trip_ledger(&fx.expected.ledger);
    let decision = fx
        .expected
        .ledger
        .decisions
        .first()
        .expect("one snap decision");
    let gap = match &fx.scenario {
        Scenario::TangentialPairWithinBudget { gap, .. } => *gap,
        other => panic!("expected a tangential-within-budget scenario, got {other:?}"),
    };
    match &decision.grade {
        // H-3: eta equals the fixture's declared gap (the machine-checked ground truth).
        P2Grade::Snapped { eta } => assert_eq!(*eta, gap),
        other => panic!("expected Snapped, got {other:?}"),
    }
    assert!(gap < fx.policy.tau_in);
}

#[test]
fn tangential_pair_above_budget_refuses() {
    let fx = load("tangential_pair_above_budget");
    fx.policy.validate().expect("policy validates");
    round_trip(&fx);
    round_trip_ledger(&fx.expected.ledger);
    assert!(matches!(fx.expected.outcome, ExpectedOutcome::Refused));
    let gap = match &fx.scenario {
        Scenario::TangentialPairAboveBudget { gap, .. } => *gap,
        other => panic!("expected a tangential-above-budget scenario, got {other:?}"),
    };
    let refusal = fx.expected.refusal.as_ref().expect("a located refusal");
    match &refusal.kind {
        RefusalKind::SnapExceedsBackwardBudget { eta } => assert_eq!(*eta, gap), // H-3: eta equals the gap
        other => panic!("expected SnapExceedsBackwardBudget, got {other:?}"),
    }
    assert_eq!(refusal.property, PropertyId::P2);
    assert_eq!(refusal.magnitude, Some(gap)); // H-3: magnitude equals the gap
}

#[test]
fn coincident_pair_records_class() {
    let fx = load("coincident_pair");
    fx.policy.validate().expect("policy validates");
    round_trip(&fx);
    assert!(matches!(
        fx.expected.outcome,
        ExpectedOutcome::CoincidentRecorded
    ));
    assert_eq!(fx.expected.decision_class.as_deref(), Some("coincident"));
    match &fx.scenario {
        Scenario::CoincidentPair { shared_support, .. } => {
            // FS s13.1: two cubes sharing a face give (m_A^-, m_A^+, m_B^-, m_B^+) = (1,0,0,1).
            assert_eq!(shared_support.material_state, [1, 0, 0, 1]);
        }
        other => panic!("expected a coincident scenario, got {other:?}"),
    }
}

#[test]
fn closed_section_seam_accepts_double_traversal() {
    let fx = load("closed_section_seam");
    fx.policy.validate().expect("policy validates");
    round_trip(&fx);
    let (traversals, seam_pair) = match &fx.scenario {
        Scenario::ClosedSectionSeam {
            traversals,
            seam_pair,
        } => (*traversals, *seam_pair),
        other => panic!("expected a seam scenario, got {other:?}"),
    };
    assert_eq!(traversals, 2);
    let face = TrimmedFace::<(), ()>::try_new(
        (),
        vec![closed_loop()],
        vec![seam_pair],
        None,
        None,
        true,
        Some(true),
    )
    .expect("the seam pair is consumed");
    assert_eq!(face.seam_edges.len(), 1);
}

#[test]
fn closed_section_seam_missing_traversal_refuses() {
    // A variant whose seam pair names one coedge twice: the loop does not
    // traverse the seam edge twice, so the constructor refuses.
    let broken = SeamPair {
        first: 0,
        second: 0,
    };
    let result = TrimmedFace::<(), ()>::try_new_seam_traversal(
        (),
        vec![closed_loop()],
        vec![broken],
        None,
        None,
        true,
        None,
    );
    assert!(result.is_err());
    let refusal = result.expect_err("a refusal");
    assert_eq!(refusal.property, PropertyId::P3);
}

// ---------------------------------------------------------------------------
// Part A/B/C - refusing constructors and the C2 trait signature
// ---------------------------------------------------------------------------

#[test]
fn p2grade_snapped_refuses_nonpositive_or_nonfinite_eta() {
    assert!(P2Grade::snapped(0.0).is_err());
    assert!(P2Grade::snapped(-1.0).is_err());
    assert!(P2Grade::snapped(f64::INFINITY).is_err());
    assert!(P2Grade::snapped(f64::NAN).is_err());
    assert_eq!(
        P2Grade::snapped(1.0e-3).expect("positive finite eta"), // H-3: snap charge
        P2Grade::Snapped { eta: 1.0e-3 }                        // H-3: snap charge
    );
}

#[test]
fn policy_refuses_invalid_budgets() {
    let required = PerProperty {
        p1: Requirement::Required,
        p2: Requirement::Required,
        p3: Requirement::Required,
        p4: Requirement::Reported,
        p5: Requirement::Required,
    };
    assert!(Policy::new(0.1, 0.1, 0.1, required, P2GradeRequirement::SnappedAllowed).is_ok());
    assert!(Policy::new(0.0, 0.1, 0.1, required, P2GradeRequirement::SnappedAllowed).is_err());
    assert!(Policy::new(0.1, -0.1, 0.1, required, P2GradeRequirement::SnappedAllowed).is_err());
    assert!(
        Policy::new(
            0.1,
            0.1,
            f64::NAN,
            required,
            P2GradeRequirement::SnappedAllowed
        )
        .is_err()
    );
}

#[test]
fn policy_default_construction_is_d4_d5_d7() {
    let policy = Policy::default_construction();
    policy.validate().expect("default validates");
    assert_eq!(policy.tau_in, 0.1); // H-3: D4 absolute mm
    assert_eq!(policy.tau_rep, 0.1); // H-3: D4 absolute mm
    assert_eq!(policy.tau_col, 0.1); // H-3: D4 absolute mm
    assert_eq!(policy.required.p1, Requirement::Required);
    assert_eq!(policy.required.p2, Requirement::Required);
    assert_eq!(policy.required.p3, Requirement::Required);
    assert_eq!(policy.required.p4, Requirement::Reported);
    assert_eq!(policy.required.p5, Requirement::Required);
    assert_eq!(policy.required_p2_grade, P2GradeRequirement::SnappedAllowed);
}

#[test]
fn located_refusal_refuses_empty_cause_or_resolution() {
    let at = refusal_location();
    assert!(
        LocatedRefusal::new(
            PropertyId::P3,
            RefusalKind::ReachLowerBoundTooSmall,
            at,
            None,
            None,
            "",
            "refine",
        )
        .is_err()
    );
    assert!(
        LocatedRefusal::new(
            PropertyId::P3,
            RefusalKind::ReachLowerBoundTooSmall,
            at,
            None,
            None,
            "cause",
            "",
        )
        .is_err()
    );
    assert!(
        LocatedRefusal::new(
            PropertyId::P3,
            RefusalKind::ReachLowerBoundTooSmall,
            at,
            None,
            None,
            "cause",
            "refine",
        )
        .is_ok()
    );
}

#[test]
fn trimmed_face_requires_boundary_loops() {
    let result = TrimmedFace::<(), ()>::try_new_loops_present_and_closed(
        (),
        Vec::new(),
        Vec::new(),
        None,
        None,
        true,
        None,
    );
    assert!(result.is_err());
    assert_eq!(result.expect_err("a refusal").property, PropertyId::P3);
}

#[test]
fn trimmed_face_requires_closed_loops() {
    let mut loop_ = closed_loop();
    loop_.vertices = vec![
        VertexId(0),
        VertexId(1),
        VertexId(2),
        VertexId(3),
        VertexId(4),
    ];
    let result = TrimmedFace::<(), ()>::try_new_loops_present_and_closed(
        (),
        vec![loop_],
        Vec::new(),
        None,
        None,
        true,
        None,
    );
    assert!(result.is_err());
}

#[test]
fn trimmed_face_requires_fidelity_ordering() {
    // one_sheet_discharged == false combined with a set tube_bound refuses.
    let result = TrimmedFace::<(), ()>::try_new_fidelity_ordering(
        (),
        vec![closed_loop()],
        Vec::new(),
        Some(0.1),
        None,
        false,
        None,
    );
    assert!(result.is_err());
    // The same face with the one-sheet condition discharged accepts.
    assert!(
        TrimmedFace::<(), ()>::try_new(
            (),
            vec![closed_loop()],
            Vec::new(),
            Some(0.1),
            None,
            true,
            None,
        )
        .is_ok()
    );
}

#[test]
fn deviation_uncertified_is_p5_only() {
    let at = refusal_location();
    let p5 = LocatedRefusal::new(
        PropertyId::P5,
        RefusalKind::DeviationUncertified,
        at,
        None,
        None,
        "tessellation deviation not certified",
        "refine the tessellation tolerance",
    )
    .expect("non-empty fields");
    assert_eq!(p5.property, PropertyId::P5);
    assert!(!p5.is_retired_volume_label());
    // P4 + DeviationUncertified is the pair the pipeline must refuse to
    // produce: the retired volume label (build spec s2A.8).
    let p4 = LocatedRefusal::new(
        PropertyId::P4,
        RefusalKind::DeviationUncertified,
        at,
        None,
        None,
        "retired volume label",
        "volume is reported as a P4 ledger entry, never this label",
    )
    .expect("non-empty fields");
    assert_eq!(p4.property, PropertyId::P4);
    assert!(p4.is_retired_volume_label());
}

#[test]
fn c2_entry_signature_is_implementable() {
    // Test-local shim proving the frozen C2 signature is implementable. The
    // crate itself ships the trait only; BC-040 provides the real impl.
    struct Shim;
    impl<Op, T> BooleanWithPolicy<Op, T> for Shim {
        fn boolean_with_policy(
            &self,
            _a: &T,
            _op: Op,
            _b: &T,
            _policy: &Policy,
        ) -> Result<Outcome<T>, LocatedRefusal> {
            unreachable!("test-local C2 shim; never called")
        }
    }
    let _ = core::mem::size_of::<Shim>();
}
