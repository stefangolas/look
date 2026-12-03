//! BO-010 required suite -- honest verdicts on the probe path: the swept and
//! canonical boolean arms demote a funnel budget-kind exhaustion to a coarse
//! certified bracket, so the retired `deviation_uncertified` label is
//! unreachable from `tree_boolean_bracket`.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the BC-076 / LP-ADM-1B
//! precedent) and drives the SUBMITTED TREE walk through `tree_facts`. Fixtures
//! are real spline-section lofts (the LP-ADM-1 straight-loft shapes); every
//! float comparison is annotated `// H-3` on the same line.
//!
//! Coverage (PACKET.md task 4):
//! * `budget_exhausted_spline_loft_pair_demotes_to_a_coarse_bracket` -- a real
//!   `Loft x Loft` cut whose funnel drains above tolerance (the scheduler depth
//!   ceiling is forced to zero) returns a coarse bracket through `tree_facts`,
//!   never `deviation_uncertified`.
//! * `two_box_cut_through_the_submitted_tree_still_delivers` -- the canonical
//!   two-box cut through the same walk is unchanged (no regression).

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

use bd_bridge::{BooleanNode, PartSpec, ProfileEdge, SolidSpec, TreeNode};
use facade::ModeValue;

/// `LOOK_SCHED_MAX_DEPTH` is process-global; only one test here mutates it, but
/// the lock keeps a future second mutator serialized (the LP-DEPTH-LIFT-1
/// precedent).
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Sets/clears `LOOK_SCHED_MAX_DEPTH` (edition 2024: environment mutation is
/// `unsafe`).
unsafe fn set_depth_env(value: Option<&str>) {
    unsafe {
        match value {
            Some(value) => std::env::set_var("LOOK_SCHED_MAX_DEPTH", value),
            None => std::env::remove_var("LOOK_SCHED_MAX_DEPTH"),
        }
    }
}

// ---------------------------------------------------------------------------
// Fixtures (the LP-ADM-1 straight spline-loft shapes).
// ---------------------------------------------------------------------------

/// A straight spline-section loft stack: `n` sections, each a square of side
/// `s` placed at `(x0, y0)`, station `i` at `z0 + dz * i`. A two-station stack
/// is the exact box `[x0, x0+s] x [y0, y0+s] x [z0, z0+dz]`.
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
            label: None,
            color: None,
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

// ---------------------------------------------------------------------------
// (1) A real spline-loft pair whose funnel exhausts budget demotes to a bracket
// ---------------------------------------------------------------------------

#[test]
fn budget_exhausted_spline_loft_pair_demotes_to_a_coarse_bracket() {
    let _guard = ENV_LOCK.lock().expect("the env lock is not poisoned");
    // A real crossing spline-loft pair, the shape that genuinely runs contact
    // refinement (the LP-DEPTH-LIFT-1 crossing-box pair): base = the box
    // [0,2]^3 (V = 8), tool = the box [0.5,1.5]^2 x [1.5,2.5] (V = 1) poking
    // through the base's top face. At the landed ceiling the certified funnel
    // closes the bracket; forcing the scheduler depth ceiling to zero makes the
    // drain exit fire above tolerance with a budget kind
    // (`RefinementBudgetExceeded`), which BO-010 demotes to the operands' own
    // certified volumes.
    let tree = boolean(
        ModeValue::Subtract,
        part(straight_loft(2, 0.0, 2.0, 0.0, 0.0, 2.0), 0.0, 0.0, 0.0),
        part(straight_loft(2, 1.5, 1.0, 0.5, 0.5, 1.0), 0.0, 0.0, 0.0),
    );

    unsafe {
        set_depth_env(Some("0"));
    }
    let facts = bd_bridge::tree_facts(&tree);
    unsafe {
        set_depth_env(None);
    }

    // The demotion returns OK: the retired `deviation_uncertified` label never
    // rides `tree_boolean_bracket`.
    let facts = facts.expect("a budget-exhausted spline-loft pair demotes to a coarse bracket");
    let [lo, hi] = facts.volume_bracket;
    let analytic = 7.5f64;
    // Soundness: A \ B is contained in A and at least V(A) - V(B).
    assert!(
        lo <= analytic + 1.0e-6 && analytic - 1.0e-6 <= hi, // H-3: float slack between the coarse bracket and the analytic volume, not a length
        "the coarse bracket {lo:?}..{hi:?} must contain {analytic}"
    );
    assert!(
        lo >= -1.0e-6 && hi <= 8.0 + 1.0e-6, // H-3: float slack on the operand-volume bounds, not a length
        "the coarse bracket must be bounded by the operands' volumes, got {lo:?}..{hi:?}"
    );
    // The observable that this is the DEMOTED coarse bracket, not a tightly
    // certified one: [`swept_budget_bracket`] returns [V(A) - V(B), V(A)] for a
    // subtract, a width of V(B) = 1, while the certified bracket is < 1e-3.
    assert!(
        hi - lo > 0.5, // H-3: the coarse bracket width is a volume, not a length
        "the fixture must exercise the coarse bracket, got a width of {}",
        hi - lo
    );
}

// ---------------------------------------------------------------------------
// (2) A two-box cut through the submitted tree still delivers (no regression)
// ---------------------------------------------------------------------------

#[test]
fn two_box_cut_through_the_submitted_tree_still_delivers() {
    // 2x2x2 box cut by a concentric 1x1x1 box: V = 8 - 1 = 7. This is the
    // landed canonical path; the BO-010 demotion must not disturb it.
    let tree = boolean(
        ModeValue::Subtract,
        part(box_solid(2.0, 2.0, 2.0), 0.0, 0.0, 0.0),
        part(box_solid(1.0, 1.0, 1.0), 0.0, 0.0, 0.0),
    );
    let facts = bd_bridge::tree_facts(&tree).expect("the canonical two-box cut measures");
    assert!(
        (facts.volume - 7.0).abs() < 1.0e-4, // H-3: float tolerance against the analytic cut volume, not a length
        "the two-box cut measures 7, got {}",
        facts.volume
    );
}
