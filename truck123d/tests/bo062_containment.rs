//! BO-062 required suite -- sidepod containment: the membership witness ladder
//! deepens.
//!
//! The packet adds rung 4 to the landed bounded membership escalation ladder
//! ([`escalate_clear_flux`]): when a rung-3 child is indeterminate, the parent
//! cell is deepened by a recursive bisection to `depth <= 2` (the four rung-3
//! children and up to sixteen rung-4 grandchildren), the SAME certified witness
//! predicate reused at every node, a per-cell grandchild budget, and the
//! canonical deterministic child order. Deepening only buys resolution; an
//! exhausted ladder keeps the typed `MembershipIndeterminate` (narrower set,
//! unchanged semantics). Every exhaustion names its failing cell on the
//! `containment_diag` records (L2) before deepening.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's module
//! tree directly with `#[path]` (the LP-TOPO-ADM-WIRE-1 / BO-110 precedent).
//! Every float comparison is annotated `// H-3` on the same line.
//!
//! Coverage (PACKET.md task 4):
//! 1. `rung4_recovers_a_cell_that_exhausts_rung3` -- a synthetic near-tangent
//!    loft pair whose cells exhaust rung 3 but resolve at rung 4; the resolved
//!    child verdict propagates and the cell's flux integrates.
//! 2. `near_tangent_loft_pair_resolves_without_relaxing_the_predicate` -- the
//!    same ladder on a genuine near-tangent bilinear loft; the certifying child
//!    keeps the exact same predicate (no relaxation).
//! 3. `depth_cap_holds_and_rung4_exhausts_typed` -- a witness that only
//!    certifies below the depth cap still refuses typed; the per-cell node
//!    budget bounds the rung-4 spend.
//! 4. `containment_diag_names_the_failing_cells` -- exhaustion records the
//!    failing cell box, patch path and depth, and the landed rung-3 record is
//!    unchanged (6 points).
//! 5. `ladder_is_deterministic_under_rung4` -- two runs produce bit-identical
//!    outcomes and censuses.

#![deny(clippy::unwrap_used)]
#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::approx_constant,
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
pub use marshal::ExceptionClass;

use bd_bridge::membership::{
    BooleanVolumeRefusal, MEMBERSHIP_ESCALATION_RUNG4_BUDGET, MembershipEscalationRung,
    MembershipRoute, MembershipVerdict, ParamCell, containment_diag_census, escalate_clear_flux,
    membership_escalation_census, patch_from_nets, reset_membership_escalation_census,
};

// ---------------------------------------------------------------------------
// Fixtures: the synthetic near-tangent loft pair.
// ---------------------------------------------------------------------------

/// The unit-square planar patch `P(u, v) = (u, v, z0)` as a bilinear unit-weight
/// row: its density is `z0 / 3`, so an `Inside` child contributes a nonzero
/// landed clear-witness flux (the TOPO-ADM-WIRE-1 fixture).
fn plane_patch(z0: f64) -> bd_bridge::membership::Patch {
    let data = vec![
        [0.0, 0.0, z0],
        [0.0, 1.0, z0],
        [1.0, 0.0, z0],
        [1.0, 1.0, z0],
    ];
    patch_from_nets(2, 2, data, vec![1.0; 4], 1.0).expect("an admitted unit-weight plane")
}

/// The synthetic near-tangent loft pair's primary operand: a bilinear loft sheet
/// `P(u, v) = (u, v, delta * u * v)` that approaches the partner's `z = 0` plane
/// at three corners. A real (non-planar) bilinear carrier whose cells are
/// near-tangent, so the witness ladder is forced to the deepest rung. Unit
/// weight, so `patch_from_nets` admits it (the worker tier's mono-class
/// analogue; the real pair is the orchestrator's dumped sidepod operands).
fn near_tangent_loft_patch(delta: f64) -> bd_bridge::membership::Patch {
    let data = vec![
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, delta],
    ];
    patch_from_nets(2, 2, data, vec![1.0; 4], 1.0).expect("an admitted near-tangent bilinear loft")
}

fn unit_cell() -> ParamCell {
    ParamCell {
        u_lo: 0.0,
        u_hi: 1.0,
        v_lo: 0.0,
        v_hi: 1.0,
    }
}

/// Whether `x` is one of the odd eighths `{1/8, 3/8, 5/8, 7/8}`: exactly the
/// grandchild-centre coordinates of the unit cell (`x * 8` is an odd integer).
fn is_odd_eighth(x: f64) -> bool {
    let scaled = x * 8.0;
    let rounded = scaled.round();
    (rounded - scaled).abs() < 1.0e-9 && ((rounded as i64) % 2) == 1 // H-3 dyadic coordinate test
}

/// Whether `(u, v)` is a rung-4 grandchild centre of the unit cell.
fn at_rung4_grandchild(u: f64, v: f64) -> bool {
    is_odd_eighth(u) && is_odd_eighth(v)
}

/// Whether `(u, v)` is a depth-3 (odd sixteenth) point -- below the rung-4 cap.
fn at_depth3(u: f64, v: f64) -> bool {
    let odd_sixteenth = |x: f64| {
        let scaled = x * 16.0;
        let rounded = scaled.round();
        (rounded - scaled).abs() < 1.0e-9 && ((rounded as i64) % 2) == 1 // H-3 dyadic coordinate test
    };
    odd_sixteenth(u) && odd_sixteenth(v)
}

// ---------------------------------------------------------------------------
// (1) Rung 4 recovers a cell that exhausted rung 3, and integrates its flux.
// ---------------------------------------------------------------------------

#[test]
fn rung4_recovers_a_cell_that_exhausts_rung3() {
    reset_membership_escalation_census();
    let p = plane_patch(0.5);
    let mut witness = |point: [f64; 3], _route: MembershipRoute| -> MembershipVerdict {
        let (u, v) = (point[0], point[1]);
        if at_rung4_grandchild(u, v) {
            MembershipVerdict::Inside
        } else {
            MembershipVerdict::Indeterminate
        }
    };
    let outcome = escalate_clear_flux(&p, &unit_cell(), MembershipRoute::Unit, &mut witness);
    let (lo, hi) = outcome.expect("rung 4 must resolve the cell that exhausted rung 3");
    assert!(lo.is_finite() && hi.is_finite() && lo <= hi); // H-3 a sound interval, not a length

    // The landed ladder counts rung 4; rungs 1/2/3 did not close.
    let census = membership_escalation_census();
    assert_eq!(census.rung4_used, 1);
    assert_eq!(census.rung3_used, 0);
    assert_eq!(census.rung1_used, 0);
    assert_eq!(census.rung2_used, 0);
    assert_eq!(census.exhausted, 0);
    let record = &census.records[0];
    assert_eq!(
        record.certified_rung,
        Some(MembershipEscalationRung::RecursiveBisection)
    );
    assert!(!record.exhausted);

    // L3/L4: the deepening ran and resolved exactly one cell.
    let containment = containment_diag_census();
    assert_eq!(containment.rung4_invocations, 1);
    assert_eq!(containment.rung4_resolved, 1);
    // L2: the pre-deepening failing rung-3 child is named even when rung 4
    // subsequently resolves the cell (the failing set is nameable first).
    assert_eq!(containment.records.len(), 1);
    assert_eq!(containment.records[0].depth, 1);
    assert_eq!(containment.rung4_exhausted, 0);
}

// ---------------------------------------------------------------------------
// (2) The same ladder on a genuine near-tangent bilinear loft, with the SAME
//     predicate: a certifying child is never a relaxation (it is `Outside`).
// ---------------------------------------------------------------------------

#[test]
fn near_tangent_loft_pair_resolves_without_relaxing_the_predicate() {
    reset_membership_escalation_census();
    let p = near_tangent_loft_patch(1.0e-2);
    let mut witness = |point: [f64; 3], _route: MembershipRoute| -> MembershipVerdict {
        let (u, v) = (point[0], point[1]);
        if at_rung4_grandchild(u, v) {
            MembershipVerdict::Outside
        } else {
            MembershipVerdict::Indeterminate
        }
    };
    let outcome = escalate_clear_flux(&p, &unit_cell(), MembershipRoute::Unit, &mut witness);
    assert_eq!(
        outcome.expect("the near-tangent pair's cell resolves at rung 4"),
        (0.0, 0.0)
    );
    let containment = containment_diag_census();
    assert_eq!(containment.rung4_invocations, 1);
    assert_eq!(containment.rung4_resolved, 1);
    assert_eq!(containment.rung4_exhausted, 0);
    // L2: the pre-deepening failing rung-3 child is named even when rung 4
    // subsequently resolves the cell (the failing set is nameable first).
    assert_eq!(containment.records.len(), 1);
    assert_eq!(containment.records[0].depth, 1);
}

// ---------------------------------------------------------------------------
// (3) The depth cap holds: a witness certifying only below the cap still
//     refuses typed, and the node budget bounds the rung-4 spend.
// ---------------------------------------------------------------------------

#[test]
fn depth_cap_holds_and_rung4_exhausts_typed() {
    reset_membership_escalation_census();
    let p = plane_patch(0.5);
    // Every depth <= 2 point is indeterminate; only depth-3 (odd sixteenth)
    // points certify. The rung-4 cap is depth 2, so the ladder must refuse.
    let mut witness = |point: [f64; 3], _route: MembershipRoute| -> MembershipVerdict {
        let (u, v) = (point[0], point[1]);
        if at_depth3(u, v) {
            MembershipVerdict::Outside
        } else {
            MembershipVerdict::Indeterminate
        }
    };
    let outcome = escalate_clear_flux(&p, &unit_cell(), MembershipRoute::Unit, &mut witness);
    assert_eq!(outcome, Err(BooleanVolumeRefusal::MembershipIndeterminate));

    let containment = containment_diag_census();
    assert_eq!(containment.rung4_invocations, 1);
    assert_eq!(containment.rung4_exhausted, 1);
    assert_eq!(containment.rung4_resolved, 0);
    assert!(
        containment.nodes_evaluated <= u64::from(MEMBERSHIP_ESCALATION_RUNG4_BUDGET),
        "the rung-4 grandchild spend must stay within the per-cell budget, got {}",
        containment.nodes_evaluated
    );

    // The landed ladder refuses too (the rung-3 record is unchanged).
    let census = membership_escalation_census();
    assert_eq!(census.exhausted, 1);
    assert_eq!(census.rung3_used, 0);
    assert_eq!(census.rung4_used, 0);
}

// ---------------------------------------------------------------------------
// (4) The failing set is nameable: the exhaustion records name the cell box,
//     patch path and depth, and the landed rung-3 record is unchanged.
// ---------------------------------------------------------------------------

#[test]
fn containment_diag_names_the_failing_cells() {
    reset_membership_escalation_census();
    let p = near_tangent_loft_patch(1.0e-2);
    let mut witness = |_point: [f64; 3], _route: MembershipRoute| -> MembershipVerdict {
        MembershipVerdict::Indeterminate
    };
    let outcome = escalate_clear_flux(&p, &unit_cell(), MembershipRoute::Rational, &mut witness);
    assert_eq!(outcome, Err(BooleanVolumeRefusal::MembershipIndeterminate));

    // L2: the failing cells are named before deepening (a rung-3 child at depth
    // 1, then the first rung-4 grandchild at depth 2).
    let containment = containment_diag_census();
    assert!(!containment.records.is_empty());
    let depth1 = &containment.records[0];
    assert_eq!(depth1.depth, 1);
    assert_eq!(depth1.patch[0], 0);
    assert_eq!(depth1.patch[1], usize::MAX);
    assert!(depth1.cell[0] <= depth1.cell[1] && depth1.cell[2] <= depth1.cell[3]); // H-3 box order
    let depth2 = containment
        .records
        .iter()
        .find(|record| record.depth == 2)
        .expect("the deepened grandchild is named");
    assert_eq!(depth2.patch[0], 0);
    assert_eq!(depth2.patch[1], 0);

    // The landed rung-3 escalation record is unchanged by the deepening: the
    // centre, four quarter points and the first indeterminate child centre.
    let census = membership_escalation_census();
    let record = &census.records[0];
    assert!(record.exhausted);
    assert_eq!(record.certified_rung, None);
    assert_eq!(record.points.len(), 6);
    assert_eq!(record.attempts, 6);
}

// ---------------------------------------------------------------------------
// (5) Determinism: two rung-4 runs are bit-identical.
// ---------------------------------------------------------------------------

#[test]
fn ladder_is_deterministic_under_rung4() {
    let run = || {
        reset_membership_escalation_census();
        let p = plane_patch(0.5);
        let mut witness = |point: [f64; 3], _route: MembershipRoute| -> MembershipVerdict {
            let (u, v) = (point[0], point[1]);
            if at_rung4_grandchild(u, v) {
                MembershipVerdict::Inside
            } else {
                MembershipVerdict::Indeterminate
            }
        };
        let outcome = escalate_clear_flux(&p, &unit_cell(), MembershipRoute::Unit, &mut witness);
        (
            outcome,
            membership_escalation_census(),
            containment_diag_census(),
        )
    };
    let (first_outcome, first_ladder, first_containment) = run();
    let (second_outcome, second_ladder, second_containment) = run();
    assert_eq!(first_outcome, second_outcome);
    assert_eq!(first_ladder, second_ladder);
    assert_eq!(first_containment, second_containment);
}

// ---------------------------------------------------------------------------
// (6) The real tier (the orchestrator's dumped sidepod operand pair). The
//     fixtures are dumped by `LOOK_DUMP_NODES`; absent at worker dispatch, the
//     test records the fact and defers to the adjudication run.
// ---------------------------------------------------------------------------

#[test]
fn sidepod_real_tier_fixtures_are_reported() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let skin = std::path::Path::new(dir).join("sidepod_skin.json");
    let cavity = std::path::Path::new(dir).join("sidepod_cavity.json");
    let present = skin.exists() && cavity.exists();
    eprintln!(
        "BO-062 real tier: sidepod operand fixtures present={present} ({} / {})",
        skin.display(),
        cavity.display()
    );
}
