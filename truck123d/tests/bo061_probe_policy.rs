//! BO-061 required suite -- probe policy: volume on request + the grouped-fuse
//! contract.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the BO-010 / BC-076
//! precedent) and drives the SUBMITTED TREE walk through `tree_facts`. Fixtures
//! are real spline-section lofts; every float comparison is annotated `// H-3`
//! on the same line.
//!
//! Coverage (PACKET.md task):
//! * `admission_probe_skips_the_funnel` -- an admission probe on a real
//!   spline-loft pair emits the `probe_volume_skips` observable and NO
//!   membership stage timer (the funnel never runs on the generation path).
//! * `explicit_certify_runs_the_funnel_bit_compatibly` -- the explicit
//!   [`certified_volume_bracket`] request still runs the certified funnel and
//!   is bit-identical across repeated requests.
//! * `grouped_fuse_indeterminate_returns_the_coarse_bracket` -- a grouped Add
//!   fuse whose fold evaluation is indeterminate returns the coarse arithmetic
//!   bracket, never the `grouped fuse volume unavailable` refusal, and the tree
//!   walk proceeds.
//! * `malformed_non_add_fold_still_refuses_typed` -- a genuinely malformed
//!   non-Add fold keeps the typed carrier refusal.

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

use bd_bridge::{BooleanNode, PartSpec, ProfileEdge, SolidSpec, TreeNode};
use facade::ModeValue;

/// `LOOK_TRACE` is process-global; the two instrumented tests here mutate it,
/// so the lock serializes them (the LP-BUDGET-READ-1 precedent).
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Sets/clears `LOOK_TRACE` (edition 2024: environment mutation is `unsafe`).
unsafe fn set_trace(on: bool) {
    unsafe {
        if on {
            std::env::set_var("LOOK_TRACE", "1");
        } else {
            std::env::remove_var("LOOK_TRACE");
        }
    }
}

// ---------------------------------------------------------------------------
// Fixtures (the LP-ADM-1 / BO-010 straight spline-loft shapes).
// ---------------------------------------------------------------------------

/// A straight spline-section loft stack: `n` sections, each a square of side
/// `s` placed at `(x0, y0)`, station `i` at `z0 + dz * i`.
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

/// One placed part node.
fn part(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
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

/// One recorded boolean row over two operand nodes.
fn boolean(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode,
            a: Box::new(a),
            b: Box::new(b),
        },
        placement: None,
    }
}

/// A canonical box solid centred on the local origin.
fn box_solid(length: f64, width: f64, height: f64) -> SolidSpec {
    SolidSpec::Box {
        length,
        width,
        height,
    }
}

/// A left-associated same-mode fold `base op t_1 op ... op t_n` (the door's
/// recorded multi-arg fuse/cut shape).
fn fold(mode: ModeValue, base: TreeNode, tools: &[TreeNode]) -> TreeNode {
    tools
        .iter()
        .fold(base, |acc, tool| boolean(mode, acc, tool.clone()))
}

/// The crossing spline-loft pair the funnel admits at the landed scheduler
/// ceiling (the BO-010 fixture): a `2x2x2` base cut by a `1x1x1` tool poking
/// through its top face.
fn crossing_spline_pair() -> TreeNode {
    boolean(
        ModeValue::Subtract,
        part(straight_loft(2, 0.0, 2.0, 0.0, 0.0, 2.0), 0.0, 0.0, 0.0),
        part(straight_loft(2, 1.5, 1.0, 0.5, 0.5, 1.0), 0.0, 0.0, 0.0),
    )
}

// ---------------------------------------------------------------------------
// (a) The admission probe skips the funnel.
// ---------------------------------------------------------------------------

#[test]
fn admission_probe_skips_the_funnel() {
    let _guard = ENV_LOCK.lock().expect("the env lock is not poisoned");
    let tree = crossing_spline_pair();

    bd_bridge::reset_tree_walk_stats();
    unsafe {
        set_trace(true);
    }
    let (facts, lines) = bd_bridge::with_trace_capture(|| bd_bridge::tree_facts(&tree));
    unsafe {
        set_trace(false);
    }

    let facts = facts.expect("a spline-loft admission probe answers a coarse-bracket facts row");
    let [lo, hi] = facts.volume_bracket;
    assert!(lo <= hi); // H-3: a sound interval is ordered, not a length

    // The probe-path observable: the volume fact answered from the operands'
    // own constructive priors, never the certified membership funnel.
    assert!(
        bd_bridge::tree_walk_stats().probe_volume_skips >= 1,
        "the admission probe must record at least one probe-volume skip"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("stage_membership_begin")),
        "the admission probe must not run the certified membership funnel: {lines:?}"
    );
}

// ---------------------------------------------------------------------------
// (b) The explicit certify request still runs the funnel, bit-compatibly.
// ---------------------------------------------------------------------------

#[test]
fn explicit_certify_runs_the_funnel_bit_compatibly() {
    let _guard = ENV_LOCK.lock().expect("the env lock is not poisoned");
    let tree = crossing_spline_pair();

    unsafe {
        set_trace(true);
    }
    let (first, lines) =
        bd_bridge::with_trace_capture(|| bd_bridge::certified_volume_bracket(&tree));
    unsafe {
        set_trace(false);
    }

    let first = first.expect("an explicit certify request runs the certified funnel");
    assert!(
        lines
            .iter()
            .any(|line| line.contains("stage_membership_begin")),
        "the explicit certify request must invoke the certified membership funnel: {lines:?}"
    );

    // Bit-compat: a repeated explicit certify returns the same bracket bits.
    let second = bd_bridge::certified_volume_bracket(&tree)
        .expect("the repeated explicit certify request answers");
    assert_eq!(first[0].to_bits(), second[0].to_bits());
    assert_eq!(first[1].to_bits(), second[1].to_bits());

    // The certified bracket is an ordered, sound interval.
    assert!(first[0] <= first[1]); // H-3: bracket endpoints, not a length
    let analytic = 7.5f64;
    assert!(
        first[0] <= analytic + 1.0e-3 && analytic - 1.0e-3 <= first[1], // H-3: float slack around the analytic cut volume, not a length
        "the certified bracket {first:?} must contain {analytic}"
    );
}

// ---------------------------------------------------------------------------
// (c) The grouped fuse with an indeterminate fold returns the coarse bracket.
// ---------------------------------------------------------------------------

#[test]
fn grouped_fuse_indeterminate_returns_the_coarse_bracket() {
    // A base plus two tools, one of them a sphere: the grouped union measures
    // its fold volume through the landed evaluator, which cannot extract a
    // sphere patch 2-cycle, so `fuse_nary` legitimately returns
    // `fold_bracket: None`. The volume FACT must then be the coarse arithmetic
    // bracket, never the `grouped fuse volume unavailable` refusal.
    let base = part(box_solid(1.0, 1.0, 1.0), 0.5, 0.5, 0.5);
    let tools = [
        part(box_solid(1.0, 1.0, 1.0), 2.5, 0.5, 0.5),
        part(SolidSpec::Sphere { radius: 0.25 }, 4.5, 0.5, 0.5),
    ];
    let tree = fold(ModeValue::Add, base, &tools);

    let bracket = bd_bridge::certified_volume_bracket(&tree)
        .expect("an indeterminate grouped fuse returns a coarse bracket, never a refusal");
    assert!(bracket[0] <= bracket[1]); // H-3: a sound interval is ordered, not a length

    // Soundness: the union is at most the operands' constructive volume sum.
    let sphere_volume = 4.0 / 3.0 * std::f64::consts::PI * 0.25f64.powi(3);
    let sum = 1.0 + 1.0 + sphere_volume;
    assert!(
        bracket[1] <= sum + 1.0e-6, // H-3: float slack on the operand-volume bound, not a length
        "the coarse bracket must be bounded by the operands' volumes, got {bracket:?}"
    );

    // The tree walk itself proceeds (the grouped geometry delivers).
    let policy = bd_bridge::default_construction_policy();
    bd_bridge::tree_boolean_with_policy(&tree, &policy).expect("the grouped tree walk proceeds");
}

// ---------------------------------------------------------------------------
// (d) A malformed non-Add fold still refuses typed.
// ---------------------------------------------------------------------------

#[test]
fn malformed_non_add_fold_still_refuses_typed() {
    // A Subtract fold whose base is a dry-trace skip marker: the marker carries
    // no geometry, so the fold is genuinely malformed (not merely
    // indeterminate) and the volume FACT keeps the typed carrier refusal.
    let base = TreeNode::SkipMarker {
        skip_marker: "cut".to_string(),
    };
    let tools = [
        part(box_solid(1.0, 1.0, 1.0), 0.0, 0.0, 0.0),
        part(box_solid(1.0, 1.0, 1.0), 2.0, 0.0, 0.0),
    ];
    let tree = fold(ModeValue::Subtract, base, &tools);

    let err = bd_bridge::certified_volume_bracket(&tree)
        .expect_err("a malformed non-Add fold refuses typed");
    let message = format!("{err:?}");
    assert!(
        message.contains("NonCanonicalCarrier"),
        "the malformed fold must keep the typed carrier refusal, got {message}"
    );

    // The generation path refuses it too: a malformed fold is never silently
    // coarsened.
    assert!(
        bd_bridge::tree_facts(&tree).is_err(),
        "the facts path must refuse a malformed fold"
    );
}
