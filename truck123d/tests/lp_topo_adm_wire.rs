//! TOPO-ADM-WIRE-1 required suite -- the membership escalation ladder.
//!
//! The packet wires the certified membership escalation into `clear_flux`'s
//! previously immediate `Indeterminate` refusal: rung 1 (the alternate landed
//! route at the centre), rung 2 (the canonical quarter-point sweep), rung 3
//! (one certified bisection, each child centre re-witnessed with the rung-1
//! logic), and typed recorded exhaustion. This suite pins the flag-off ladder
//! mechanics:
//!
//! 1. `rung2_quarter_sweep_closes` -- the centre witness is indeterminate on
//!    both routes but the first canonical quarter point certifies; the cell
//!    bracket is the landed clear-witness flux.
//! 2. `rung3_bisection_closes` -- every quarter-point primary witness is
//!    indeterminate, but the four child centres certify through the rung-1
//!    alternate logic; the parent bracket is the union of the children's.
//! 3. `all_rungs_exhausted_is_the_unchanged_typed_refusal` -- every rung is
//!    indeterminate; the result is the landed typed
//!    `MembershipIndeterminate` with a populated record.
//! 4. `ladder_is_deterministic` -- two calls produce bit-identical records.
//! 5. `production_clear_flux_flag_off_path_is_unchanged` -- the real landed
//!    classification path (no scripted oracle) still answers a clear cell and
//!    never escalates it.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-ADM-2G / TOPO-LOCAL /
//! TOPO-PROBE-3 precedent).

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
    BooleanVolumeOptions, BooleanVolumeRefusal, COVER_WORK_MAX, MembershipEscalationRung,
    MembershipRoute, MembershipVerdict, ParamCell, clear_flux, compute_cover_work_budget,
    cover_work_budget_census, escalate_clear_flux, format_cover_work_diag,
    membership_escalation_census, patch_from_nets, record_cover_work_budget,
    reset_cover_work_budget, reset_membership_escalation_census, reset_work_budget, work_limit,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// The unit-square planar patch `P(u, v) = (u, v, z0)` as a bilinear unit-weight
/// row: its density is `z0 / 3`, so an `Inside` child contributes a nonzero
/// landed clear-witness flux.
fn plane_patch(z0: f64) -> bd_bridge::membership::Patch {
    let data = vec![
        [0.0, 0.0, z0],
        [0.0, 1.0, z0],
        [1.0, 0.0, z0],
        [1.0, 1.0, z0],
    ];
    patch_from_nets(2, 2, data, vec![1.0; 4], 1.0).expect("an admitted unit-weight plane")
}

fn unit_cell() -> ParamCell {
    ParamCell {
        u_lo: 0.0,
        u_hi: 1.0,
        v_lo: 0.0,
        v_hi: 1.0,
    }
}

/// One unit-weight patch row from a row-major numerator grid.
fn patch_row(numerator: Vec<Vec<[f64; 3]>>) -> VolumeRow {
    let rows = numerator.len();
    let cols = numerator.first().map_or(0, Vec::len);
    VolumeRow {
        numerator,
        weights: vec![vec![1.0f64; cols]; rows],
        orientation: 1.0,
    }
}

/// The bicubic elevation of the bilinear face through the four corners.
fn quad_patch(c00: [f64; 3], c10: [f64; 3], c11: [f64; 3], c01: [f64; 3]) -> VolumeRow {
    let e0 = [1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0];
    let e1 = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
    let corners = [[c00, c01], [c10, c11]];
    let mut numerator = vec![vec![[0.0f64; 3]; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            let mut acc = [0.0f64; 3];
            for (a, pair) in corners.iter().enumerate() {
                for (b, corner) in pair.iter().enumerate() {
                    let wa = if a == 0 { e0[i] } else { e1[i] };
                    let wb = if b == 0 { e0[j] } else { e1[j] };
                    let coeff = wa * wb;
                    for (slot, value) in acc.iter_mut().zip(corner.iter()) {
                        *slot += coeff * value;
                    }
                }
            }
            numerator[i][j] = acc;
        }
    }
    patch_row(numerator)
}

/// The closed oriented box `[lo, hi]` as six outward-oriented bicubic faces.
fn box_rows(lo: [f64; 3], hi: [f64; 3]) -> Vec<VolumeRow> {
    let [x0, y0, z0] = lo;
    let [x1, y1, z1] = hi;
    vec![
        quad_patch([x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]),
        quad_patch([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]),
        quad_patch([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]),
        quad_patch([x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]),
        quad_patch([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]),
        quad_patch([x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]),
    ]
}

/// Whether a scripted oracle point is the cell centre.
fn at_centre(u: f64, v: f64) -> bool {
    (u - 0.5).abs() < 1.0e-12 && (v - 0.5).abs() < 1.0e-12 // H-3
}

/// Whether a scripted oracle point is one of the four canonical quarter points.
fn at_quarter(u: f64, v: f64) -> bool {
    ((u - 0.25).abs() < 1.0e-12 || (u - 0.75).abs() < 1.0e-12) // H-3
        && ((v - 0.25).abs() < 1.0e-12 || (v - 0.75).abs() < 1.0e-12) // H-3
}

// ---------------------------------------------------------------------------
// (1) Rung 2: the quarter-point sweep closes.
// ---------------------------------------------------------------------------

#[test]
fn rung2_quarter_sweep_closes() {
    reset_membership_escalation_census();
    let p = plane_patch(0.5);
    let mut witness = |point: [f64; 3], _route: MembershipRoute| -> MembershipVerdict {
        let (u, v) = (point[0], point[1]);
        if at_centre(u, v) {
            MembershipVerdict::Indeterminate
        } else if (u - 0.25).abs() < 1.0e-12 && (v - 0.25).abs() < 1.0e-12 {
            // H-3
            MembershipVerdict::Inside
        } else {
            MembershipVerdict::Indeterminate
        }
    };
    let outcome = escalate_clear_flux(&p, &unit_cell(), MembershipRoute::Unit, &mut witness);
    let (lo, hi) = outcome.expect("rung 2 must close on the first certifying quarter point");
    assert!(lo.is_finite() && hi.is_finite() && lo <= hi); // H-3
    let census = membership_escalation_census();
    assert_eq!(census.rung2_used, 1);
    assert_eq!(census.rung1_used, 0);
    assert_eq!(census.rung3_used, 0);
    assert_eq!(census.exhausted, 0);
    assert_eq!(census.records.len(), 1);
    let record = &census.records[0];
    assert_eq!(
        record.certified_rung,
        Some(MembershipEscalationRung::QuarterSweep)
    );
    assert_eq!(record.certified_index, Some(1));
    assert_eq!(record.points.len(), 2);
    assert!(!record.exhausted);
}

// ---------------------------------------------------------------------------
// (2) Rung 3: the one-level certified bisection closes.
// ---------------------------------------------------------------------------

#[test]
fn rung3_bisection_closes() {
    reset_membership_escalation_census();
    let p = plane_patch(0.5);
    let mut witness = |point: [f64; 3], route: MembershipRoute| -> MembershipVerdict {
        let (u, v) = (point[0], point[1]);
        if at_centre(u, v) {
            MembershipVerdict::Indeterminate
        } else if at_quarter(u, v) && route == MembershipRoute::Rational {
            // Only the rung-1 alternate logic certifies each child centre.
            MembershipVerdict::Outside
        } else {
            MembershipVerdict::Indeterminate
        }
    };
    let outcome = escalate_clear_flux(&p, &unit_cell(), MembershipRoute::Unit, &mut witness);
    assert_eq!(
        outcome.expect("rung 3 must close on the four certified children"),
        (0.0, 0.0)
    );
    let census = membership_escalation_census();
    assert_eq!(census.rung3_used, 1);
    assert_eq!(census.rung1_used, 0);
    assert_eq!(census.rung2_used, 0);
    let record = &census.records[0];
    assert_eq!(
        record.certified_rung,
        Some(MembershipEscalationRung::Bisection)
    );
    assert_eq!(record.points.len(), 1 + 4 + 4);
    assert!(!record.exhausted);
}

// ---------------------------------------------------------------------------
// (3) Exhaustion is the unchanged typed refusal with a populated record.
// ---------------------------------------------------------------------------

#[test]
fn all_rungs_exhausted_is_the_unchanged_typed_refusal() {
    reset_membership_escalation_census();
    let p = plane_patch(0.5);
    let mut witness = |_point: [f64; 3], _route: MembershipRoute| -> MembershipVerdict {
        MembershipVerdict::Indeterminate
    };
    let outcome = escalate_clear_flux(&p, &unit_cell(), MembershipRoute::Rational, &mut witness);
    assert_eq!(outcome, Err(BooleanVolumeRefusal::MembershipIndeterminate));
    let census = membership_escalation_census();
    assert_eq!(census.exhausted, 1);
    assert_eq!(census.rung1_used, 0);
    assert_eq!(census.rung2_used, 0);
    assert_eq!(census.rung3_used, 0);
    let record = &census.records[0];
    assert!(record.exhausted);
    assert_eq!(record.certified_rung, None);
    assert_eq!(record.certified_index, None);
    // The centre, the four quarter points and the first (indeterminate) child
    // centre: the ladder stops at the first child that does not certify.
    assert_eq!(record.points.len(), 6);
    assert_eq!(record.attempts, 6);
}

// ---------------------------------------------------------------------------
// (4) Determinism: two calls produce identical records.
// ---------------------------------------------------------------------------

#[test]
fn ladder_is_deterministic() {
    let run = || {
        reset_membership_escalation_census();
        let p = plane_patch(0.5);
        let mut witness = |point: [f64; 3], _route: MembershipRoute| -> MembershipVerdict {
            let (u, v) = (point[0], point[1]);
            if at_centre(u, v) {
                MembershipVerdict::Indeterminate
            } else if (u - 0.25).abs() < 1.0e-12 && (v - 0.25).abs() < 1.0e-12 {
                // H-3
                MembershipVerdict::Inside
            } else {
                MembershipVerdict::Indeterminate
            }
        };
        let outcome = escalate_clear_flux(&p, &unit_cell(), MembershipRoute::Unit, &mut witness);
        (outcome, membership_escalation_census())
    };
    let (first_outcome, first) = run();
    let (second_outcome, second) = run();
    assert_eq!(first_outcome, second_outcome);
    assert_eq!(first, second);
}

// ---------------------------------------------------------------------------
// (5) The production clear_flux path (no scripted oracle) is unchanged.
// ---------------------------------------------------------------------------

#[test]
fn production_clear_flux_flag_off_path_is_unchanged() {
    assert_eq!(
        bd_bridge::topo_probe_enabled(),
        std::env::var_os("TOPO_PROBE").is_some(),
        "the probe flag must mirror TOPO_PROBE"
    );
    reset_membership_escalation_census();
    // A clear cell whose image lies strictly outside the `others` box: the
    // landed `classify_point` certifies `Outside` with no escalation.
    let p = plane_patch(5.0);
    let others = box_rows([-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]);
    let options = BooleanVolumeOptions::default();
    let outcome = clear_flux(&p, &unit_cell(), &others, &options, false);
    assert_eq!(outcome.expect("a clear outside cell certifies"), (0.0, 0.0));
    let census = membership_escalation_census();
    assert_eq!(census.rung1_used, 0);
    assert_eq!(census.rung2_used, 0);
    assert_eq!(census.rung3_used, 0);
    assert_eq!(census.exhausted, 0);
}

// ---------------------------------------------------------------------------
// (6) The computed cover-work budget: the landed MAX_WORK is the floor, the
//     hard wall ceiling caps it, and the request scales with the pair count.
// ---------------------------------------------------------------------------

#[test]
fn computed_cover_work_budget_is_floored_and_capped() {
    reset_work_budget();
    let floor = work_limit();
    // A tiny row is floored to the landed fixed budget.
    let (_, granted_small) = compute_cover_work_budget(0);
    assert_eq!(granted_small, floor);
    // A huge row is capped at the hard wall ceiling.
    let (requested_huge, granted_huge) = compute_cover_work_budget(u64::MAX);
    assert!(requested_huge >= COVER_WORK_MAX); // H-3
    assert_eq!(granted_huge, COVER_WORK_MAX);
    // The granted budget is monotone non-decreasing in the pair count.
    let mut previous = 0u64;
    for pairs in [0u64, 1, 1 << 10, 1 << 20, 1 << 30, u64::MAX] {
        let (_, granted) = compute_cover_work_budget(pairs);
        assert!(granted >= previous, "budget must be monotone: {pairs}"); // H-3
        previous = granted;
    }
}

// ---------------------------------------------------------------------------
// (7) The cover-work census records, counts exhaustion and renders
//     deterministically.
// ---------------------------------------------------------------------------

#[test]
fn cover_work_census_records_and_formats() {
    reset_cover_work_budget();
    assert_eq!(cover_work_budget_census().spent, 0);
    record_cover_work_budget(100, 80, 40, false);
    record_cover_work_budget(200, 160, 55, true);
    let census = cover_work_budget_census();
    assert_eq!(census.requested, 300);
    assert_eq!(census.granted, 240);
    assert_eq!(census.spent, 95);
    assert_eq!(census.exhausted, 1);
    let line = format_cover_work_diag(&census);
    assert!(line.starts_with("cover_work_diag "));
    assert!(line.contains("cover_work_requested=300"));
    assert!(line.contains("cover_work_granted=240"));
    assert!(line.contains("cover_work_spent=95"));
    assert!(line.contains("cover_work_budget_exhausted=1"));
}
