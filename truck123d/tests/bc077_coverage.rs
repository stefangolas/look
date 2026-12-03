//! BC-077 required suite -- THE COVERAGE-FRONTIER RECORDER: R2's preview-tier
//! bookkeeping becomes real.
//!
//! The audit finding this packet closes: `CoverageFrontier` had zero consumers.
//! The recorder now rides the BC-076-routed tree-walk execution site and builds
//! ONE frontier per boolean realization over the realized pair domains (S6).
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the BC-070 / BC-075 /
//! BC-076 precedent) and drives the recorder through the routed execution. The
//! fixture kit covers the packet's task 4: a two-box cut whose frontier closes
//! emits `constructed`; an unresolved region emits `constructed_with_notes`
//! naming the obligation; a split without a verified partition refuses typed;
//! and a determinism re-run produces identical frontier serialization. Every
//! float comparison is annotated `// H-3` on the same line.

#![deny(clippy::unwrap_used)]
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

use truck123d::test_internals::bd_bridge;
use truck123d::test_internals::exceptions;
use truck123d::test_internals::facade;
use truck123d::test_internals::gil;
use truck123d::test_internals::glb_emit;
use truck123d::test_internals::marshal;
use truck123d::test_internals::python;

pub use exceptions::{Refused, TruckError, Unresolved};

use bd_bridge::{
    BooleanNode, CoverageRecorder, CoverageVerdictLabel, PartSpec, SolidSpec, TreeNode,
};
use facade::ModeValue;
use truck_epistemics::{CoverageError, LocationBox, ModelRef, Region, RegionState};

// ---------------------------------------------------------------------------
// Fixtures (the BC-076 shape)
// ---------------------------------------------------------------------------

/// A placed construction part at `(x, y, z)`.
fn placed(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid,
            x,
            y,
            z,
            rz: 0.0,
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

/// A placed construction part at the local origin.
fn part(solid: SolidSpec) -> TreeNode {
    placed(solid, 0.0, 0.0, 0.0)
}

/// A canonical box solid centered on the local origin.
fn box_solid(length: f64, width: f64, height: f64) -> SolidSpec {
    SolidSpec::Box {
        length,
        width,
        height,
    }
}

/// One recorded boolean row over two operand nodes.
fn boolean(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode,
            a: Box::new(a),
            b: Box::new(b),
            label: None,
            color: None,
        },
        placement: None,
    }
}

/// A unit world box, the canonical domain of a recorder fixture.
fn unit_box() -> LocationBox {
    LocationBox::World {
        min: (0.0, 0.0, 0.0),
        max: (1.0, 1.0, 1.0),
    }
}

// ---------------------------------------------------------------------------
// (1) A two-box cut whose frontier closes emits `constructed`
// ---------------------------------------------------------------------------

#[test]
fn closed_two_box_cut_frontier_constructs() {
    // 2x2x2 box cut by a concentric 1x1x1 box: the certified chart closes the
    // interaction domain, so the frontier has no pending leaves.
    let tree = boolean(
        ModeValue::Subtract,
        part(box_solid(2.0, 2.0, 2.0)),
        part(box_solid(1.0, 1.0, 1.0)),
    );
    let verdict = bd_bridge::realization_coverage(&tree).expect("the realization reports");
    assert_eq!(verdict.label, CoverageVerdictLabel::Constructed);
    assert!(verdict.is_complete());
    assert!(verdict.frontier.pending().is_empty());
    assert!(
        !verdict.frontier.terminal().is_empty(),
        "the closed frontier carries its terminal solved region"
    );
    assert!(verdict.obligations().is_empty());
}

// ---------------------------------------------------------------------------
// (2) An unresolved region emits `constructed_with_notes` naming it
// ---------------------------------------------------------------------------

#[test]
fn unresolved_region_is_constructed_with_notes() {
    // A canonical sphere has no landed product-volume certificate: the routed
    // walk delivers with a float-decided (Reported) P2 decision, leaving the
    // realized region Pending -- the coverage obligation.
    let tree = boolean(
        ModeValue::Subtract,
        part(SolidSpec::Sphere { radius: 1.0 }),
        part(box_solid(2.0, 2.0, 2.0)),
    );
    let verdict = bd_bridge::realization_coverage(&tree).expect("the realization reports");
    assert_eq!(verdict.label, CoverageVerdictLabel::ConstructedWithNotes);
    assert!(!verdict.is_complete());
    assert_eq!(verdict.frontier.pending().len(), 1);
    assert!(
        verdict
            .notes
            .iter()
            .any(|note| note.starts_with("pending region 0")),
        "the obligation names the pending region: {:?}",
        verdict.notes
    );
    assert_eq!(verdict.obligations(), vec!["pending region 0".to_string()]);
}

// ---------------------------------------------------------------------------
// (3) A split without a verified partition refuses typed
// ---------------------------------------------------------------------------

#[test]
fn split_without_a_verified_partition_refuses_typed() {
    let mut recorder = CoverageRecorder::new();
    let root = recorder.insert_pending(unit_box());
    assert_eq!(root, 0);
    assert_eq!(recorder.frontier().pending().len(), 1);

    // The children do not cover the parent: `CoveringPartition::verify` refuses
    // typed, and the frontier is left un-split (a split is never a shortcut).
    let child = Region {
        id: root,
        domain: LocationBox::World {
            min: (0.0, 0.0, 0.0),
            max: (0.5, 1.0, 1.0),
        },
        state: RegionState::Solved(ModelRef(0)),
    };
    let refusal = recorder
        .split_verified(root, vec![child], |_parent, _children| false)
        .expect_err("an unverified union refuses");
    assert_eq!(refusal, CoverageError::PartitionDoesNotCover(root));

    // An empty partition refuses typed too.
    let empty = recorder
        .split_verified(root, Vec::new(), |_parent, _children| true)
        .expect_err("an empty partition refuses");
    assert_eq!(empty, CoverageError::EmptyPartition);

    // An unknown region refuses typed.
    let unknown = recorder
        .split_verified(99, Vec::new(), |_parent, _children| true)
        .expect_err("an unknown region refuses");
    assert_eq!(unknown, CoverageError::UnknownRegion(99));

    // The root is still pending: neither refusal mutated the frontier.
    assert_eq!(recorder.frontier().pending().len(), 1);
    assert_eq!(recorder.frontier().pending()[0].id, root);
}

#[test]
fn verified_split_advances_the_pending_region() {
    let mut recorder = CoverageRecorder::new();
    let root = recorder.insert_pending(unit_box());
    let children = vec![
        Region {
            id: 1,
            domain: LocationBox::World {
                min: (0.0, 0.0, 0.0),
                max: (0.5, 1.0, 1.0),
            },
            state: RegionState::Solved(ModelRef(0)),
        },
        Region {
            id: 2,
            domain: LocationBox::World {
                min: (0.5, 0.0, 0.0),
                max: (1.0, 1.0, 1.0),
            },
            state: RegionState::Excluded(truck_epistemics::CertificateRef(0)),
        },
    ];
    // A verified union covers the parent and routes the children by state.
    recorder
        .split_verified(root, children, |parent, kids| {
            kids.len() == 2 && kids[0].domain != parent.domain
        })
        .expect("the verified union splits");
    assert!(recorder.frontier().pending().is_empty());
    assert_eq!(recorder.frontier().terminal().len(), 2);
    let verdict = recorder.verdict();
    assert_eq!(verdict.label, CoverageVerdictLabel::Constructed);
    assert!(verdict.is_complete());
}

// ---------------------------------------------------------------------------
// (4) Determinism: identical frontier serialization across two runs
// ---------------------------------------------------------------------------

#[test]
fn frontier_serialization_is_deterministic() {
    let tree = boolean(
        ModeValue::Subtract,
        part(SolidSpec::Sphere { radius: 1.0 }),
        part(box_solid(2.0, 2.0, 2.0)),
    );
    let first = bd_bridge::realization_coverage(&tree).expect("run one");
    let second = bd_bridge::realization_coverage(&tree).expect("run two");
    let first_json = serde_json::to_string(&first).expect("serialize one");
    let second_json = serde_json::to_string(&second).expect("serialize two");
    assert_eq!(first_json, second_json);
    assert_eq!(first, second);

    // The closed frontier is deterministic too.
    let closed = boolean(
        ModeValue::Subtract,
        part(box_solid(2.0, 2.0, 2.0)),
        part(box_solid(1.0, 1.0, 1.0)),
    );
    let a = bd_bridge::realization_coverage(&closed).expect("closed run one");
    let b = bd_bridge::realization_coverage(&closed).expect("closed run two");
    assert_eq!(
        serde_json::to_string(&a).expect("serialize a"),
        serde_json::to_string(&b).expect("serialize b")
    );
}

// ---------------------------------------------------------------------------
// (5) The recorder rides the BC-076-routed path (regression on the wiring)
// ---------------------------------------------------------------------------

#[test]
fn coverage_recorder_rides_the_routed_execution() {
    bd_bridge::reset_tree_walk_stats();
    let tree = boolean(
        ModeValue::Subtract,
        part(box_solid(2.0, 2.0, 2.0)),
        part(box_solid(1.0, 1.0, 1.0)),
    );
    let policy = bd_bridge::default_construction_policy();
    let (_outcome, coverage) =
        bd_bridge::tree_boolean_with_coverage(&tree, &policy).expect("the routed walk delivers");
    assert!(coverage.is_complete());
    assert!(
        bd_bridge::tree_walk_stats().policy_executions >= 1,
        "the recorder rides the C2 policy execution"
    );
}
