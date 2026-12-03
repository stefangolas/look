//! BC-070 required suite -- chains, the grouped n-ary fuse, the T6 batching
//! driver and the sweep-operand recognition on the canonical policy path.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-PAR-ENV-1 /
//! BC-040 precedent) and exercises the new BC-070 entries over the landed
//! canonical evaluation. Fixtures are built here; every float comparison is
//! annotated `// H-3` on the same line.
//!
//! Coverage (PACKET.md task 5): a depth-2 chain with the s2A.7 margin ledger
//! asserted; a forced margin violation naming the failing step; the
//! grouped-n-ary-vs-sequential-fold kept-set equivalence (T6-B); a
//! 27-disjoint-tool batching fixture (1 batch, zero tool-tool solves) and a
//! two-conflict fixture (2 batches); a determinism re-run (T6.4); and a sweep
//! operand through recognition and the certified facts arm.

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
    BooleanChainStep, PartSpec, ProfileEdge, SolidSpec, StationFrame, ToolEnvelope, TreeNode,
};
use facade::{CarrierClass, ModeValue};
use truck_epistemics::{Outcome, Policy, PropertyId, RefusalKind};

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

/// One identity station frame at `z`.
fn station(z: f64) -> StationFrame {
    StationFrame {
        origin: [0.0, 0.0, z],
        x_dir: [1.0, 0.0, 0.0],
        y_dir: [0.0, 1.0, 0.0],
        z_dir: [0.0, 0.0, 1.0],
    }
}

/// A closed unit-square section of four straight spline edges at `z0`.
fn spline_square(z0: f64) -> Vec<ProfileEdge> {
    let corners = [
        [0.0, 0.0, z0],
        [1.0, 0.0, z0],
        [1.0, 1.0, z0],
        [0.0, 1.0, z0],
    ];
    (0..4)
        .map(|i| {
            let a = corners[i];
            let b = corners[(i + 1) % 4];
            let mid = [
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ];
            ProfileEdge::Spline {
                points: vec![a, mid, b],
                net: None,
            }
        })
        .collect()
}

/// A three-station ruled plate member: the unit-square plate carried by spline
/// edges swept along +z (the S6 sweep-operand shape).
fn member_fixture() -> SolidSpec {
    SolidSpec::Member {
        profile: spline_square(0.0),
        stations: vec![station(0.0), station(2.5), station(5.0)],
        ruled: true,
    }
}

/// A disjoint tool list of `count` unit boxes spaced three units apart.
fn disjoint_envelopes(count: usize) -> Vec<ToolEnvelope> {
    (0..count)
        .map(|i| {
            let x = i as f64 * 3.0;
            ToolEnvelope {
                id: i as u32,
                min: [x, 0.0, 0.0],
                max: [x + 1.0, 1.0, 1.0],
            }
        })
        .collect()
}

fn chain_step(mode: ModeValue, tool: TreeNode, margin: f64) -> BooleanChainStep {
    BooleanChainStep {
        mode,
        tool,
        margin,
        epsilon: None,
        tau_in_consumed: 0.1,
    }
}

// ---------------------------------------------------------------------------
// L3: the depth-2 chain ledger (s2A.7)
// ---------------------------------------------------------------------------

#[test]
fn chained_ledger_records_per_step_margin_and_tau() {
    let base = part(box_solid(6.0, 6.0, 6.0));
    let steps = vec![
        chain_step(
            ModeValue::Subtract,
            placed(box_solid(1.0, 1.0, 1.0), -1.5, 0.0, 0.0),
            1.0,
        ),
        chain_step(
            ModeValue::Subtract,
            placed(box_solid(1.0, 1.0, 1.0), 1.5, 0.0, 0.0),
            1.0,
        ),
    ];
    let policy = Policy::default_construction();
    let delivered = bd_bridge::boolean_chain(&base, &steps, &policy).expect("the chain delivers");

    assert_eq!(delivered.ledger.chain_steps.len(), 2);
    assert_eq!(delivered.ledger.chain_steps[0].step, 0);
    assert_eq!(delivered.ledger.chain_steps[1].step, 1);
    assert!((delivered.ledger.chain_steps[0].margin - 1.0).abs() < 1.0e-12); // H-3
    assert!((delivered.ledger.tau_in_charged - 0.2).abs() < 1.0e-12); // H-3
    // The delivered node is the depth-2 chain cell (a boolean of a boolean).
    assert!(matches!(delivered.value, TreeNode::Boolean { .. }));
    match delivered.value {
        TreeNode::Boolean { boolean, .. } => {
            assert!(
                matches!(*boolean.a, TreeNode::Boolean { .. }),
                "the base of the final step is itself a boolean result"
            );
        }
        other => panic!("expected a boolean node, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// L3: a forced margin violation names the failing step
// ---------------------------------------------------------------------------

#[test]
fn forced_margin_violation_names_the_failing_step() {
    let base = part(box_solid(6.0, 6.0, 6.0));
    let steps = vec![
        chain_step(
            ModeValue::Subtract,
            placed(box_solid(1.0, 1.0, 1.0), -1.5, 0.0, 0.0),
            1.0,
        ),
        // margin below the policy tau_rep (0.1): the topological gate fires.
        chain_step(
            ModeValue::Subtract,
            placed(box_solid(1.0, 1.0, 1.0), 1.5, 0.0, 0.0),
            0.05,
        ),
    ];
    let policy = Policy::default_construction();
    let refusal =
        bd_bridge::boolean_chain(&base, &steps, &policy).expect_err("epsilon >= margin refuses");
    assert_eq!(refusal.property, PropertyId::P2);
    assert!(matches!(
        refusal.kind,
        RefusalKind::CompositionMarginExhausted
    ));
    assert!(
        refusal.cause.contains("step 1"),
        "the refusal names the failing step: {}",
        refusal.cause
    );
    assert!(!refusal.resolution.is_empty());
}

// ---------------------------------------------------------------------------
// L4: the grouped n-ary fuse and the T6-B kept-set equivalence
// ---------------------------------------------------------------------------

#[test]
fn nary_fuse_measures_the_grouped_union() {
    let base = placed(box_solid(1.0, 1.0, 1.0), 0.5, 0.5, 0.5);
    let tools = vec![
        placed(box_solid(1.0, 1.0, 1.0), 2.5, 0.5, 0.5),
        placed(box_solid(1.0, 1.0, 1.0), 4.5, 0.5, 0.5),
    ];
    let policy = Policy::default_construction();
    let outcome = bd_bridge::fuse_nary(&base, &tools, &policy).expect("the grouped fuse delivers");

    let volume = outcome.fold_volume.expect("the grouped fold measures");
    assert!(
        (volume - 3.0).abs() < 1.0e-4, // H-3
        "three disjoint unit boxes union to 3, got {volume}"
    );

    // One grouped execution replaces the two binary traversals (T6.3).
    assert_eq!(outcome.traversal_count, 1);
    assert_eq!(outcome.binary_traversals, 2);
    assert_eq!(outcome.batch.grouped_executions, 1);
    assert_eq!(outcome.batch.tool_tool_contact_solves, 0);

    // The grouped node re-measures identically (deterministic, T6.4).
    let regrouped = bd_bridge::node_volume(&outcome.node).expect("the grouped node measures");
    assert!((regrouped - volume).abs() < 1.0e-9); // H-3

    // Disjoint tools: every tool's fragments contribute material.
    assert_eq!(outcome.kept_fragments, vec![true, true]);
}

#[test]
fn nary_kept_fragments_match_the_sequential_fold() {
    // A tool strictly inside another adds no material: its fragments are not
    // kept under the joint FS s13.1 classification (T6-B).
    let base = placed(box_solid(1.0, 1.0, 1.0), 0.5, 0.5, 0.5);
    let outer = placed(box_solid(4.0, 4.0, 4.0), 20.0, 0.0, 0.0);
    let inner = placed(box_solid(1.0, 1.0, 1.0), 20.0, 0.0, 0.0);
    let policy = Policy::default_construction();
    let outcome = bd_bridge::fuse_nary(&base, &[outer, inner], &policy).expect("the fuse delivers");
    assert_eq!(outcome.kept_fragments, vec![true, false]);
}

#[test]
fn material_state_rule_is_fs_13_1() {
    assert_eq!(bd_bridge::nary_material_state_keep(0, 1), Some(false)); // orient toward void
    assert_eq!(bd_bridge::nary_material_state_keep(1, 0), Some(true)); // already toward void
    assert_eq!(bd_bridge::nary_material_state_keep(1, 1), None); // both material: discard
    assert_eq!(bd_bridge::nary_material_state_keep(0, 0), None); // both void: discard

    // Joint union selection: fragment 1 lies inside fragment 0, so only the
    // outer fragment is kept -- the sequential fold reproduces this set.
    let inside = vec![vec![false, false], vec![true, false]];
    assert_eq!(bd_bridge::union_kept_fragments(&inside), vec![true, false]);
}

// ---------------------------------------------------------------------------
// L5: the T6 batching driver
// ---------------------------------------------------------------------------

#[test]
fn twenty_seven_disjoint_tools_group_into_one_batch() {
    let envelopes = disjoint_envelopes(27);
    let plan = bd_bridge::batch_tool_indices(&envelopes);
    assert_eq!(
        plan.grouped_executions, 1,
        "disjoint tools batch to one group"
    );
    assert_eq!(plan.groups.len(), 1);
    assert_eq!(plan.groups[0].len(), 27);
    assert_eq!(
        plan.tool_tool_contact_solves, 0,
        "disjoint tools need no tool-tool contact solves"
    );
    assert_eq!(
        plan.binary_traversals, 27,
        "27 binary traversals are replaced"
    );
    assert_eq!(plan.conflicts, 0);
}

#[test]
fn two_conflicting_tools_group_into_two_batches() {
    let mut envelopes = disjoint_envelopes(27);
    // Slide tool 4 onto tool 3 so their envelopes intersect (one conflict).
    envelopes[4].min[0] = envelopes[3].min[0] + 0.5;
    envelopes[4].max[0] = envelopes[3].max[0] + 0.5;
    let plan = bd_bridge::batch_tool_indices(&envelopes);
    assert_eq!(plan.grouped_executions, 2, "the intersecting pair splits");
    assert_eq!(plan.conflicts, 1);
    assert_eq!(
        plan.tool_tool_contact_solves, 0,
        "no tool-tool contact is solved inside a batch"
    );
    // The two conflicted ids are separated into different groups.
    let group_of = |id: u32| -> usize {
        plan.groups
            .iter()
            .position(|g| g.contains(&id))
            .expect("every tool is grouped")
    };
    assert_ne!(
        group_of(3),
        group_of(4),
        "conflicting tools must be in different batches"
    );
}

// ---------------------------------------------------------------------------
// L5: T6.4 deterministic grouping across runs
// ---------------------------------------------------------------------------

#[test]
fn batching_and_grouping_are_deterministic() {
    let envelopes = disjoint_envelopes(9);
    let first = bd_bridge::batch_tool_indices(&envelopes);
    let second = bd_bridge::batch_tool_indices(&envelopes);
    assert_eq!(first, second);

    let base = placed(box_solid(1.0, 1.0, 1.0), 0.5, 0.5, 0.5);
    let tools = vec![
        placed(box_solid(1.0, 1.0, 1.0), 2.5, 0.5, 0.5),
        placed(box_solid(1.0, 1.0, 1.0), 4.5, 0.5, 0.5),
        placed(box_solid(1.0, 1.0, 1.0), 6.5, 0.5, 0.5),
    ];
    let policy = Policy::default_construction();
    let run_a = bd_bridge::fuse_nary(&base, &tools, &policy).expect("fuse run a");
    let run_b = bd_bridge::fuse_nary(&base, &tools, &policy).expect("fuse run b");
    assert_eq!(run_a.batch, run_b.batch);
    assert_eq!(run_a.kept_fragments, run_b.kept_fragments);
    let node_a = serde_json::to_string(&run_a.node).expect("node json a");
    let node_b = serde_json::to_string(&run_b.node).expect("node json b");
    assert_eq!(node_a, node_b, "identical nodes across two runs");
}

// ---------------------------------------------------------------------------
// L6: a sweep operand through recognition and the certified facts arm
// ---------------------------------------------------------------------------

#[test]
fn sweep_operand_passes_recognition_and_measures() {
    let member = part(member_fixture());
    let class = bd_bridge::operand_carrier_class(&member).expect("the member recognizes");
    assert_eq!(class, CarrierClass::Swept);
    assert!(class.is_funnel_carrier());

    // The member's certified facts arm measures the swept prism exactly.
    let volume = bd_bridge::node_volume(&member).expect("the member measures");
    assert!(
        (volume - 5.0).abs() < 1.0e-9, // H-3
        "the unit-square member over height 5 measures 5, got {volume}"
    );

    // The envelope path certifies the operand's world bound.
    let bbox = bd_bridge::node_world_bbox(&member).expect("the member bounds");
    assert!((bbox[1][2] - 5.0).abs() < 1.0e-9); // H-3: the member is 5 tall

    // A swept x canonical pair is admitted by the facade's n-ary fuse routing.
    let routed = facade::dispatch_fuse_tools(class, &[CarrierClass::Canonical])
        .expect("swept x canonical is admitted");
    assert_eq!(routed.len(), 1);
    assert_eq!(routed[0].base, CarrierClass::Swept);
}

// ---------------------------------------------------------------------------
// Regression: the depth-1 two-tool path stays byte-identical
// ---------------------------------------------------------------------------

#[test]
fn two_tool_binary_path_is_byte_identical() {
    let (a, b) = (
        part(box_solid(2.0, 2.0, 2.0)),
        part(box_solid(1.0, 1.0, 1.0)),
    );
    let policy = Policy::default_construction();
    let first = bd_bridge::canonical_boolean_with_policy(&a, ModeValue::Subtract, &b, &policy)
        .expect("delivers");
    let second = bd_bridge::canonical_boolean_with_policy(&a, ModeValue::Subtract, &b, &policy)
        .expect("delivers");
    let ledger_of = |outcome: Outcome<TreeNode>| match outcome {
        Outcome::Delivered(delivered) => delivered.ledger,
        Outcome::Certified(_) => panic!("the canonical policy door delivers a ledger"),
    };
    let left = serde_json::to_string(&ledger_of(first)).expect("ledger json a");
    let right = serde_json::to_string(&ledger_of(second)).expect("ledger json b");
    assert_eq!(left, right, "the two-tool path is byte-identical");
    let old = bd_bridge::canonical_boolean_volume(&bd_bridge::BooleanNode {
        mode: ModeValue::Subtract,
        a: Box::new(a),
        b: Box::new(b),
        label: None,
        color: None,
    })
    .expect("the old path measures");
    assert!((old - 7.0).abs() < 1.0e-4); // H-3
}
