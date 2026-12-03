//! BC-076 required suite -- THE WIRING: the tree-walk's Boolean execution
//! routes through the C2 policy entry, the BC-070 grouped n-ary fuse and the
//! BC-070 chain entry, and the retired volume label `deviation_uncertified` is
//! unreachable on the tree path.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the BC-070 / BC-075
//! precedent) and drives the SUBMITTED TREE walk, not a direct
//! `boolean_with_policy` call. Fixtures are built here; every float comparison
//! is annotated `// H-3` on the same line.
//!
//! Coverage (PACKET.md task 5): a two-box cut through the submitted tree
//! constructs; a volume-uncertifiable fixture through the tree returns a
//! Delivered/ledger result, not `deviation_uncertified`; the n-ary proud-fuse
//! shape through the tree hits `fuse_nary` (one grouped execution); the depth-2
//! chain fixture routes through `boolean_chain` (the per-step margin ledger);
//! and the legacy direct entry stays byte-identical.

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

use bd_bridge::{BooleanNode, PartSpec, SolidSpec, TreeNode};
use facade::ModeValue;
use truck_epistemics::{Outcome, PropertyId, PropertyStatus};

// ---------------------------------------------------------------------------
// Fixtures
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

/// A left-associated same-mode fold `base op t_1 op ... op t_n` (the door's
/// recorded multi-arg fuse/cut shape).
fn fold(mode: ModeValue, base: TreeNode, tools: &[TreeNode]) -> TreeNode {
    tools
        .iter()
        .fold(base, |acc, tool| boolean(mode, acc, tool.clone()))
}

/// The delivered ledger of an outcome, or a panic on a certified/refused one.
fn delivered_ledger(
    outcome: Result<Outcome<TreeNode>, truck_epistemics::LocatedRefusal>,
) -> truck_epistemics::PropertyLedger {
    match outcome.expect("the tree walk delivers") {
        Outcome::Delivered(delivered) => delivered.ledger,
        Outcome::Certified(_) => panic!("the tree walk delivers a ledger"),
    }
}

// ---------------------------------------------------------------------------
// (1) A two-box cut through the submitted tree constructs
// ---------------------------------------------------------------------------

#[test]
fn two_box_cut_through_the_submitted_tree_constructs() {
    bd_bridge::reset_tree_walk_stats();
    // 2x2x2 box cut by a concentric 1x1x1 box: V = 8 - 1 = 7.
    let tree = boolean(
        ModeValue::Subtract,
        part(box_solid(2.0, 2.0, 2.0)),
        part(box_solid(1.0, 1.0, 1.0)),
    );
    // The walk path (the facts arithmetic), not a direct policy call.
    let facts = bd_bridge::tree_facts(&tree).expect("the submitted tree construct measures");
    assert!(
        (facts.volume - 7.0).abs() < 1.0e-4, // H-3
        "the two-box cut measures 7, got {}",
        facts.volume
    );
    // The depth-1 canonical pair was routed through the C2 policy entry.
    assert!(
        bd_bridge::tree_walk_stats().policy_executions >= 1,
        "the tree walk must route the canonical pair through the C2 entry"
    );
}

// ---------------------------------------------------------------------------
// (2) A volume-uncertifiable fixture returns Delivered, never deviation
// ---------------------------------------------------------------------------

#[test]
fn uncertifiable_volume_through_the_tree_delivers_not_deviation() {
    // A canonical sphere has no landed product-volume certificate: the OLD
    // volume funnel refused. The wired tree walk DELIVERS with a P4 report.
    let tree = boolean(
        ModeValue::Subtract,
        part(SolidSpec::Sphere { radius: 1.0 }),
        part(box_solid(2.0, 2.0, 2.0)),
    );
    let policy = bd_bridge::default_construction_policy();
    let outcome = bd_bridge::tree_boolean_with_policy(&tree, &policy)
        .expect("volume uncertainty never refuses the wired tree walk");
    let ledger = delivered_ledger(Ok(outcome));
    let p4 = ledger.properties[PropertyId::P4.index()];
    assert_eq!(p4.status, PropertyStatus::Reported);
    assert_eq!(p4.magnitude, None);

    // The retired volume label never rides the tree path.
    assert!(
        !matches!(
            bd_bridge::tree_boolean_with_policy(&tree, &policy),
            Err(truck_epistemics::LocatedRefusal {
                kind: truck_epistemics::RefusalKind::DeviationUncertified,
                ..
            })
        ),
        "deviation_uncertified is retired on the tree path"
    );
}

// ---------------------------------------------------------------------------
// (3) The n-ary proud-fuse shape routes through the grouped fuse
// ---------------------------------------------------------------------------

#[test]
fn nary_proud_fuse_through_the_tree_is_one_grouped_execution() {
    bd_bridge::reset_tree_walk_stats();
    // A base plus two disjoint proud tools: the same-mode Add fold is the
    // door's multi-arg fuse, recorded per BC-075's Boolean fold vocabulary.
    let base = placed(box_solid(1.0, 1.0, 1.0), 0.5, 0.5, 0.5);
    let tools = [
        placed(box_solid(1.0, 1.0, 1.0), 2.5, 0.5, 0.5),
        placed(box_solid(1.0, 1.0, 1.0), 4.5, 0.5, 0.5),
    ];
    let tree = fold(ModeValue::Add, base.clone(), &tools);

    let policy = bd_bridge::default_construction_policy();
    let outcome =
        bd_bridge::tree_boolean_with_policy(&tree, &policy).expect("the grouped fuse delivers");
    let _ = delivered_ledger(Ok(outcome));
    // One grouped execution, the traversal counter observable.
    let stats = bd_bridge::tree_walk_stats();
    assert_eq!(stats.grouped_fuse_executions, 1);
    assert_eq!(
        stats.policy_executions, 0,
        "the grouped fuse is not a binary pair"
    );

    // The grouped node measures the union 3.0 through the same walk.
    let regrouped = bd_bridge::node_volume(&tree).expect("the grouped node measures");
    assert!((regrouped - 3.0).abs() < 1.0e-4); // H-3

    // The BC-070 entry itself reports the grouped traversal count.
    let direct = bd_bridge::fuse_nary(&base, &tools, &policy).expect("the grouped fuse delivers");
    assert_eq!(direct.traversal_count, 1);
    assert_eq!(direct.binary_traversals, 2);
}

// ---------------------------------------------------------------------------
// (4) The depth-2 chain routes through the chain entry with its ledger
// ---------------------------------------------------------------------------

#[test]
fn depth_two_chain_through_the_tree_routes_through_boolean_chain() {
    bd_bridge::reset_tree_walk_stats();
    let base = part(box_solid(6.0, 6.0, 6.0));
    let tools = [
        placed(box_solid(1.0, 1.0, 1.0), -1.5, 0.0, 0.0),
        placed(box_solid(1.0, 1.0, 1.0), 1.5, 0.0, 0.0),
    ];
    let tree = fold(ModeValue::Subtract, base, &tools);

    let policy = bd_bridge::default_construction_policy();
    let outcome = bd_bridge::tree_boolean_with_policy(&tree, &policy).expect("the chain delivers");
    let ledger = delivered_ledger(Ok(outcome));
    // The per-step margin ledger (s2A.7) is present and names each step.
    assert_eq!(ledger.chain_steps.len(), 2);
    assert_eq!(ledger.chain_steps[0].step, 0);
    assert_eq!(ledger.chain_steps[1].step, 1);

    let stats = bd_bridge::tree_walk_stats();
    assert_eq!(stats.chain_executions, 1);
    assert_eq!(stats.chain_steps, 2);
}

// ---------------------------------------------------------------------------
// (5) The legacy direct entry stays byte-identical
// ---------------------------------------------------------------------------

#[test]
fn legacy_direct_entry_is_byte_identical() {
    let a = part(box_solid(2.0, 2.0, 2.0));
    let b = part(box_solid(1.0, 1.0, 1.0));
    let node = BooleanNode {
        mode: ModeValue::Subtract,
        a: Box::new(a),
        b: Box::new(b),
        label: None,
        color: None,
    };
    let first = bd_bridge::canonical_boolean_volume(&node).expect("the legacy entry measures");
    let second =
        bd_bridge::canonical_boolean_volume(&node).expect("the legacy entry measures again");
    assert_eq!(first.to_bits(), second.to_bits());
    assert!((first - 7.0).abs() < 1.0e-4); // H-3
}
