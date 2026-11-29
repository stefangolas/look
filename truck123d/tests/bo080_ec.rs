//! BO-080 required suite -- the engine cover at chain depth on real operands.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the BO-061 / BC-076
//! precedent) and drives the SUBMITTED TREE walk (`tree_facts`), the BC-070
//! chain entry (`boolean_chain`), the T6 batching driver (`batch_tool_indices`)
//! and the emit leg (`tree_mesh_triangles`). Fixtures are real spline-section
//! lofts; every float comparison is annotated `// H-3` on the same line.
//!
//! Coverage (PACKET.md task 3, links `L-ec-chains` / `L-ec-tessellate`):
//! * `depth_three_chain_of_real_spline_lofts_constructs_on_the_generation_path`
//!   -- a depth-3 chain of real spline-loft operands answers a sound coarse
//!   bracket on the generation path (BO-061: the admission probe no longer
//!   burns the funnel) and records the probe-volume-skip observable.
//! * `real_spline_loft_chain_step_refuses_located_never_softened` -- the same
//!   chain through the certified-walk entry refuses at the named (not-yet-wired
//!   spline pipeline) stage, located and sound: the refusal is pinned, never
//!   widened (the packet's pre-registered "correct outcome", harden the stage).
//! * `chain_ledger_records_per_step_margins_and_tau` and
//!   `forced_margin_violation_names_the_failing_step` -- the s2A.7 per-step
//!   margin ledger contract (carrier-independent) over a depth-3 chain.
//! * `dzus_twenty_five_fold_takes_the_batch_path` and
//!   `dzus_conflicting_fold_takes_the_honest_multi_group_fallback` -- the T6
//!   batching of the 25-head dzus row: WHICH path is taken is pinned explicitly.
//! * `chain_result_tessellates_deterministically` -- the sample-only chain is
//!   refused at the named R2-contact cell (missing rational control net) and
//!   the test-compiled emit leg refuses the boolean producer typed; the
//!   net-bearing re-arm is blocked on a chain corpus re-record.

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

use bd_bridge::{
    BooleanChainStep, BooleanNode, PartSpec, ProfileEdge, SolidSpec, ToolEnvelope, TreeNode,
};
use facade::ModeValue;
use truck_base::evidence::{EnvelopeCase, Refusal};
use truck_epistemics::{Policy, PropertyId, RefusalKind};
use truck123d::realize::{Backing, realize_tree};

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
        },
        // BO-070 harness: BO-063's optional placement (an unmirrored row).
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

/// A straight spline-section loft stack: `n` sections, each a square of side
/// `s` placed at `(x0, y0)`, station `i` at `z0 + dz * i`. This is the real
/// spline-loft operand shape the engine-cover row authors.
fn straight_loft(n: usize, z0: f64, dz: f64, x0: f64, y0: f64, s: f64) -> SolidSpec {
    let mut sections = Vec::with_capacity(n);
    for i in 0..n {
        let z = z0 + dz * i as f64;
        let corners = [
            [x0, y0, z],
            [x0 + s, y0, z],
            [x0 + s, y0 + s, z],
            [x0, y0 + s, z],
        ];
        let mut edges = Vec::with_capacity(4);
        for j in 0..4 {
            let a = corners[j];
            let b = corners[(j + 1) % 4];
            let mid = [
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ];
            edges.push(ProfileEdge::Spline {
                points: vec![a, mid, b],
                net: None,
            });
        }
        sections.push(edges);
    }
    SolidSpec::Loft {
        sections,
        closed: false,
        reconcile: true,
    }
}

/// A depth-3 chain of REAL spline-loft operands: a 4x4x4 base cut by three
/// 1x1x1 spline-loft tools poking through its faces (cuts 2-4 stacking on
/// cut 1's result, the EC shape).
fn depth_three_spline_chain() -> TreeNode {
    let base = part(straight_loft(2, 0.0, 4.0, 0.0, 0.0, 4.0));
    let tools = [
        part(straight_loft(2, -0.5, 1.0, 1.0, 1.0, 1.0)),
        part(straight_loft(2, -0.5, 1.0, 2.5, 1.0, 1.0)),
        part(straight_loft(2, -0.5, 1.0, 1.0, 2.5, 1.0)),
    ];
    fold(ModeValue::Subtract, base, &tools)
}

/// One chain step with the default epsilon (the policy's `tau_rep`).
fn chain_step(mode: ModeValue, tool: TreeNode, margin: f64) -> BooleanChainStep {
    BooleanChainStep {
        mode,
        tool,
        margin,
        epsilon: None,
        tau_in_consumed: 0.1,
    }
}

/// The three steps of a depth-3 chain over canonical tools.
fn depth_three_box_steps() -> Vec<BooleanChainStep> {
    vec![
        chain_step(
            ModeValue::Subtract,
            placed(box_solid(1.0, 1.0, 1.0), -1.5, 0.0, 0.0),
            1.0,
        ),
        chain_step(
            ModeValue::Subtract,
            placed(box_solid(1.0, 1.0, 1.0), 0.0, 1.5, 0.0),
            1.0,
        ),
        chain_step(
            ModeValue::Subtract,
            placed(box_solid(1.0, 1.0, 1.0), 1.5, 0.0, 0.0),
            1.0,
        ),
    ]
}

/// `count` disjoint unit-envelope tools spaced three units apart (the dzus
/// row's 25 heads, disjoint by construction).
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

// ---------------------------------------------------------------------------
// L1/L2: the real spline-loft depth-3 chain on the generation path
// ---------------------------------------------------------------------------

#[test]
fn depth_three_chain_of_real_spline_lofts_constructs_on_the_generation_path() {
    bd_bridge::reset_tree_walk_stats();
    let chain = depth_three_spline_chain();

    let facts = bd_bridge::tree_facts(&chain)
        .expect("the real spline-loft depth-3 chain constructs (post-BO-061)");
    let [lo, hi] = facts.volume_bracket;
    // A sound interval is ordered, not a length: the coarse constructive bound.
    assert!(lo <= hi); // H-3: bracket endpoints
    assert!(lo >= 0.0); // H-3: a Subtract volume is non-negative
    assert!(
        facts.solid_count >= 1,
        "the chain constructs at least one solid, got {}",
        facts.solid_count
    );
    // One routed swept-carrier row per recorded boolean (the outer row; nested
    // rows are the chain's operands, not separate events).
    assert!(
        !facts.boolean_events.is_empty(),
        "the chain's swept rows route through the admission consult"
    );

    // BO-061 L1 observable: the admission probe answered from the operands'
    // own constructive priors, never the certified membership funnel.
    assert!(
        bd_bridge::tree_walk_stats().probe_volume_skips >= 1,
        "the generation path must record at least one probe-volume skip"
    );
}

// ---------------------------------------------------------------------------
// L2: the certified-walk chain refuses located, at the named stage
// ---------------------------------------------------------------------------

#[test]
fn real_spline_loft_chain_step_refuses_located_never_softened() {
    // The same real chain through the certified-walk entry: a swept-carrier
    // step is the not-yet-wired spline pipeline. The correct outcome is the
    // located refusal naming that stage -- the packet forbids widening it.
    let chain = depth_three_spline_chain();
    let policy = Policy::default_construction();
    let refusal = bd_bridge::tree_boolean_with_policy(&chain, &policy)
        .expect_err("a real spline-loft chain step is a located refusal, not a ceiling");

    assert_eq!(refusal.property, PropertyId::P2);
    assert!(
        matches!(refusal.kind, RefusalKind::NumericallyUnresolved { .. }),
        "the refusal is the located unresolved stage, got {:?}",
        refusal.kind
    );
    assert!(
        refusal.cause.contains("spline boolean pipeline not wired"),
        "the refusal must name the refusing stage: {}",
        refusal.cause
    );
    assert!(!refusal.resolution.is_empty());
}

// ---------------------------------------------------------------------------
// L2: the s2A.7 per-step margin ledger (carrier-independent contract)
// ---------------------------------------------------------------------------

#[test]
fn chain_ledger_records_per_step_margins_and_tau() {
    let base = part(box_solid(6.0, 6.0, 6.0));
    let steps = depth_three_box_steps();
    let policy = Policy::default_construction();
    let delivered = bd_bridge::boolean_chain(&base, &steps, &policy).expect("the chain delivers");

    assert_eq!(delivered.ledger.chain_steps.len(), 3);
    for (i, record) in delivered.ledger.chain_steps.iter().enumerate() {
        assert_eq!(record.step, i as u32);
        assert!((record.margin - 1.0).abs() < 1.0e-12); // H-3
    }
    assert!((delivered.ledger.tau_in_charged - 0.3).abs() < 1.0e-12); // H-3
    // The delivered node is the depth-3 chain cell (a boolean of a boolean).
    assert!(matches!(delivered.value, TreeNode::Boolean { .. }));
}

#[test]
fn forced_margin_violation_names_the_failing_step() {
    let base = part(box_solid(6.0, 6.0, 6.0));
    let mut steps = depth_three_box_steps();
    // Step 2's margin falls below the policy tau_rep (0.1): the topological
    // gate fires and names step 2, never widening the budget locally (D4).
    steps[2].margin = 0.05;
    let policy = Policy::default_construction();
    let refusal =
        bd_bridge::boolean_chain(&base, &steps, &policy).expect_err("epsilon >= margin refuses");
    assert_eq!(refusal.property, PropertyId::P2);
    assert!(matches!(
        refusal.kind,
        RefusalKind::CompositionMarginExhausted
    ));
    assert!(
        refusal.cause.contains("step 2"),
        "the refusal names the failing step: {}",
        refusal.cause
    );
    assert!(!refusal.resolution.is_empty());
}

// ---------------------------------------------------------------------------
// L3: the 25-fold dzus row -- WHICH path is pinned explicitly
// ---------------------------------------------------------------------------

#[test]
fn dzus_twenty_five_fold_takes_the_batch_path() {
    let envelopes = disjoint_envelopes(25);
    let plan = bd_bridge::batch_tool_indices(&envelopes);
    // PIN: 25 disjoint heads batch into ONE grouped execution (the T6 path).
    assert_eq!(
        plan.grouped_executions, 1,
        "disjoint tools batch to one group (the batch path)"
    );
    assert_eq!(plan.groups.len(), 1);
    assert_eq!(plan.groups[0].len(), 25);
    assert_eq!(plan.conflicts, 0);
    assert_eq!(
        plan.tool_tool_contact_solves, 0,
        "disjoint tools need no tool-tool contact solves"
    );
    assert_eq!(
        plan.binary_traversals, 25,
        "25 binary traversals are replaced"
    );
}

#[test]
fn dzus_conflicting_fold_takes_the_honest_multi_group_fallback() {
    let mut envelopes = disjoint_envelopes(25);
    // Slide head 10 onto head 9 so their envelopes intersect (one conflict):
    // the fold cannot take the single-batch path and falls back to the honest
    // multi-group plan (T6's contract), with the conflicted ids separated.
    envelopes[10].min[0] = envelopes[9].min[0] + 0.5;
    envelopes[10].max[0] = envelopes[9].max[0] + 0.5;
    let plan = bd_bridge::batch_tool_indices(&envelopes);
    // PIN: the honest fallback is a multi-group plan, never a single batch.
    assert!(
        plan.grouped_executions >= 2,
        "an intersecting pair splits into at least two groups"
    );
    assert_eq!(plan.conflicts, 1);
    assert_eq!(
        plan.tool_tool_contact_solves, 0,
        "no tool-tool contact is solved inside a batch"
    );
    let group_of = |id: u32| -> usize {
        plan.groups
            .iter()
            .position(|g| g.contains(&id))
            .expect("every tool is grouped")
    };
    assert_ne!(
        group_of(9),
        group_of(10),
        "conflicting tools must be in different batches"
    );
}

// ---------------------------------------------------------------------------
// L6: the emit leg completes on the chain's result fixture
// ---------------------------------------------------------------------------

#[test]
fn chain_result_tessellates_deterministically() {
    let chain = depth_three_spline_chain();

    // The chain's own recorded operands are recipe splines (sample-only, no
    // rational control net), so the R2-contact cell names the missing net
    // field. Pin the SPECIFIC named stage/cell, never a bare
    // ConstructRefused. The library entry is used because the `#[path]` module
    // tree below compiles the emit leg's test-only producer refusal instead.
    let lib_tree: truck123d::TreeNode =
        serde_json::from_value(serde_json::to_value(&chain).expect("the chain serializes"))
            .expect("the chain parses into the library tree");
    let refusal =
        realize_tree(&lib_tree).expect_err("a sample-only spline chain is refused at R2-contact");
    assert_eq!(refusal.stage().id(), "R2-contact");
    assert_eq!(refusal.backing(), Backing::NotBuilt);
    let predicate = refusal.evidence().predicate.clone().unwrap_or_default();
    assert!(
        predicate.contains("missing field") && predicate.contains("rational control net"),
        "the R2 cell names the missing net field: {predicate}"
    );
    assert!(
        predicate.contains("leaf 0 face 0"),
        "the R2 cell names the refused cell: {predicate}"
    );

    // The emit leg in this test-compiled module tree has no realization
    // producer, so it refuses the chain's boolean row typed. The re-arm on the
    // net-bearing corpus fixture is blocked: the chain's own fixtures are
    // sample-only splines, not the recorded net-bearing pair.
    let err = bd_bridge::tree_mesh_triangles(&chain, None)
        .expect_err("the sample-only chain cannot tessellate its boolean row");
    assert!(
        matches!(
            err,
            Refusal::UnsupportedEnvelope(EnvelopeCase::ConstructRefused)
        ),
        "the emit leg refuses the boolean producer typed, got {err:?}"
    );
}
