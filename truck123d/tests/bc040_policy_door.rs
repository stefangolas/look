//! BC-040 required suite -- the policy door on the canonical boolean path.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-PAR-ENV-1 /
//! LP-ENV-SPLINE-1 precedent) and exercises the C2
//! [`truck_epistemics::BooleanWithPolicy`] entry over the landed canonical
//! evaluation.
//!
//! Coverage (PACKET.md Task 6): (i) a canonical boolean through the new path
//! returns `Delivered` with a P4 ledger record whose value equals the old
//! path's volume (bit-identical); (ii) volume uncertainty does not refuse the
//! new path; (iii) a P1 failure produces a `LocatedRefusal` naming the
//! invariant; (iv) the old path is byte-identical; (v) the door record carries
//! property / where / magnitude / resolution for a new-path refusal and the
//! ledger for a delivery; plus the D7 grade consult (a float-decided decision
//! refuses under `CertifiedMinimum`).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    dead_code,
    unused_imports
)]

#[path = "../src/atlas/mod.rs"]
mod atlas;
#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/exceptions.rs"]
mod exceptions;
#[path = "../src/facade.rs"]
mod facade;
#[path = "../src/gil.rs"]
mod gil;
#[path = "../src/glb_emit.rs"]
mod glb_emit;
#[path = "../src/marshal.rs"]
mod marshal;
#[path = "../src/python.rs"]
mod python;

pub use exceptions::{Refused, TruckError, Unresolved};

use bd_bridge::{BooleanNode, PartSpec, SolidSpec, TreeNode};
use facade::ModeValue;
use truck_epistemics::{
    Outcome, P2GradeRequirement, Policy, PropertyId, PropertyStatus, RefusalKind,
};

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// A placed construction part at the local origin.
fn part(solid: SolidSpec) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            solid,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

/// A canonical box solid.
fn box_solid(length: f64, width: f64, height: f64) -> SolidSpec {
    SolidSpec::Box {
        length,
        width,
        height,
    }
}

/// A canonical pair the landed MONO-6 certificate measures exactly
/// (`2x2x2 - 1x1x1 = 7`).
fn canonical_box_pair() -> (TreeNode, TreeNode) {
    (
        part(box_solid(2.0, 2.0, 2.0)),
        part(box_solid(1.0, 1.0, 1.0)),
    )
}

fn drain_ledger(outcome: Outcome<TreeNode>) -> truck_epistemics::PropertyLedger {
    match outcome {
        Outcome::Delivered(delivered) => delivered.ledger,
        Outcome::Certified(_) => panic!("the canonical policy door always delivers a ledger"),
    }
}

// ---------------------------------------------------------------------------
// (i) canonical delivery: P4 ledger equals the old path volume, bit-identical
// ---------------------------------------------------------------------------

#[test]
fn canonical_boolean_delivers_with_p4_identical_to_the_old_path() {
    let (a, b) = canonical_box_pair();
    let policy = Policy::default_construction();
    let outcome = bd_bridge::canonical_boolean_with_policy(&a, ModeValue::Subtract, &b, &policy)
        .expect("a canonical x canonical pair delivers");
    let ledger = drain_ledger(outcome);

    let p4 = ledger.properties[PropertyId::P4.index()];
    assert_eq!(p4.status, PropertyStatus::Reported);

    let node = BooleanNode {
        mode: ModeValue::Subtract,
        a: Box::new(a.clone()),
        b: Box::new(b.clone()),
    };
    let old = bd_bridge::canonical_boolean_volume(&node).expect("the old path measures");
    assert_eq!(p4.magnitude, Some(old)); // H-3: bit-identical to the old path
    assert!((old - 7.0).abs() < 1.0e-4, "the canonical cut measures 7"); // H-3
}

// ---------------------------------------------------------------------------
// (ii) volume uncertainty never refuses the new path
// ---------------------------------------------------------------------------

#[test]
fn uncertain_volume_does_not_refuse_the_new_path() {
    // A canonical sphere has no landed product-volume certificate, so the old
    // volume path refuses. The policy door still delivers: P4 is a report.
    let a = part(SolidSpec::Sphere { radius: 1.0 });
    let b = part(box_solid(2.0, 2.0, 2.0));
    let policy = Policy::default_construction();
    let outcome = bd_bridge::canonical_boolean_with_policy(&a, ModeValue::Subtract, &b, &policy)
        .expect("volume uncertainty never refuses the new path");
    let ledger = drain_ledger(outcome);
    let p4 = ledger.properties[PropertyId::P4.index()];
    assert_eq!(p4.status, PropertyStatus::Reported);
    assert_eq!(p4.magnitude, None);

    let node = BooleanNode {
        mode: ModeValue::Subtract,
        a: Box::new(a),
        b: Box::new(b),
    };
    assert!(
        bd_bridge::canonical_boolean_volume(&node).is_err(),
        "the old volume path refuses the same pair"
    );
}

// ---------------------------------------------------------------------------
// (iii) a P1 failure produces LocatedRefusal{P1} naming the invariant
// ---------------------------------------------------------------------------

#[test]
fn p1_failure_refuses_located_naming_the_invariant() {
    let a = part(box_solid(2.0, 2.0, 0.0)); // a degenerate (zero-volume) wedge
    let b = part(box_solid(1.0, 1.0, 1.0));
    let policy = Policy::default_construction();
    let refusal = bd_bridge::canonical_boolean_with_policy(&a, ModeValue::Subtract, &b, &policy)
        .expect_err("a degenerate operand refuses P1");
    assert_eq!(refusal.property, PropertyId::P1);
    match refusal.kind {
        RefusalKind::InvalidSolid { invariant } => {
            assert_eq!(invariant, "wedge_non_degeneracy");
        }
        other => panic!("expected InvalidSolid, got {other:?}"),
    }
    assert!(!refusal.cause.is_empty());
    assert!(!refusal.resolution.is_empty());
}

// ---------------------------------------------------------------------------
// (iv) old-path byte identity
// ---------------------------------------------------------------------------

#[test]
fn old_canonical_path_is_bit_identical() {
    let (a, b) = canonical_box_pair();
    let node = BooleanNode {
        mode: ModeValue::Subtract,
        a: Box::new(a),
        b: Box::new(b),
    };
    let first = bd_bridge::canonical_boolean_volume(&node).expect("measures");
    let second = bd_bridge::canonical_boolean_volume(&node).expect("measures again");
    assert_eq!(first.to_bits(), second.to_bits());
    assert!((first - 7.0).abs() < 1.0e-4); // H-3
}

// ---------------------------------------------------------------------------
// (v) the door record carries the located refusal fields / the delivered ledger
// ---------------------------------------------------------------------------

#[test]
fn door_record_carries_the_located_refusal_fields() {
    // A swept-carrier pair reaches the new entry before the spline pipeline is
    // wired: it refuses LOCATED at P2, never with the borrowed volume label.
    let a = part(SolidSpec::Prism {
        profile: Vec::new(),
        amount: 1.0,
        both: false,
    });
    let b = part(box_solid(1.0, 1.0, 1.0));
    let row = python::binding::PolicyBooleanRow {
        a,
        mode: ModeValue::Add,
        b,
        policy: Policy::default_construction(),
    };
    let json = python::binding::policy_boolean_record(&row).expect("door record");
    let value: serde_json::Value = serde_json::from_str(&json).expect("record json");
    assert_eq!(value["ok"], serde_json::Value::Bool(false));
    assert_eq!(value["verdict"], "refused");
    assert_eq!(value["refusal"]["property"], "p2");
    assert_eq!(value["refusal"]["resolution"], "land BC-020/BC-030");
    assert!(value["refusal"]["where_"].is_object());
    assert!(value["refusal"]["cause"].is_string());
}

#[test]
fn door_record_carries_the_delivered_ledger() {
    let (a, b) = canonical_box_pair();
    let row = python::binding::PolicyBooleanRow {
        a,
        mode: ModeValue::Subtract,
        b,
        policy: Policy::default_construction(),
    };
    let json = python::binding::policy_boolean_record(&row).expect("door record");
    let value: serde_json::Value = serde_json::from_str(&json).expect("record json");
    assert_eq!(value["ok"], serde_json::Value::Bool(true));
    assert_eq!(value["verdict"], "delivered");
    assert!(value["ledger"]["properties"].is_array());
}

// ---------------------------------------------------------------------------
// D7: the required P2 grade is consulted on the new path
// ---------------------------------------------------------------------------

#[test]
fn d7_grade_gap_refuses_located_p2() {
    // A canonical sphere decides in float (no landed certificate), which is
    // below `CertifiedMinimum`: the new path refuses LOCATED at P2.
    let a = part(SolidSpec::Sphere { radius: 1.0 });
    let b = part(box_solid(2.0, 2.0, 2.0));
    let mut policy = Policy::default_construction();
    policy.required_p2_grade = P2GradeRequirement::CertifiedMinimum;
    let refusal = bd_bridge::canonical_boolean_with_policy(&a, ModeValue::Subtract, &b, &policy)
        .expect_err("a float-decided decision is below the certified minimum");
    assert_eq!(refusal.property, PropertyId::P2);
}

// ---------------------------------------------------------------------------
// Door-level smoke: one canonical boolean row produces a ledger payload.
// ---------------------------------------------------------------------------

#[test]
fn bc040_smoke_records_a_ledger_payload() {
    let (a, b) = canonical_box_pair();
    let row = python::binding::PolicyBooleanRow {
        a,
        mode: ModeValue::Subtract,
        b,
        policy: Policy::default_construction(),
    };
    let json = python::binding::policy_boolean_record(&row).expect("door record");
    assert!(json.contains("\"ledger\""));

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("probe_out")
        .join("bc040_smoke");
    std::fs::create_dir_all(&dir).expect("smoke output directory");
    std::fs::write(dir.join("run_record.json"), format!("{json}\n")).expect("smoke record");
}
