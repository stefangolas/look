//! TOPO-INTEGRATION-COST required suite -- the Phase 0 admission-layer
//! stage-cost instrumentation and the certification-preservation contracts.
//!
//! TOPO-INTEGRATION-COST Phase 0 adds a side-channel wall-clock census around
//! the membership funnel: `cover_boxes`, `is_clear`, `classify_point` /
//! `classify_point_rational`, `clear_flux` and the ADM-WIRE-1 escalation
//! ladder, plus work counters. Every wall-clock key is `_us`-suffixed (the
//! driver's wall-clock-exclusion convention). The packet's Phase 0 decision
//! gate compares `cover_boxes` against the 600 s census ceiling; the measured
//! monocoque table shows `cover_boxes` is a minority of the membership layer,
//! so the gate fires and Phases 1-3 are re-scoped by the orchestrator. This
//! suite pins the Phase 0 instrumentation surface and the preserved verdicts
//! the later phases would have to keep identical:
//!
//! 1. `phase0_cost_census_resets_and_formats` -- the census resets to the
//!    default and renders the `phase0_cost_diag` line with `_us`-suffixed
//!    wall-clock keys.
//! 2. `contact_cover_is_deterministic_and_certifies_separation` -- the cover
//!    output is bit-identical across calls and a certified-clear pair yields
//!    an empty cover (the work-saving fixture).
//! 3. `clear_flux_certifies_a_clear_cell` -- a clear outside cell certifies
//!    the landed `(0.0, 0.0)` bracket.
//! 4. `clear_flux_refuses_when_every_rung_is_indeterminate` -- exhaustion of
//!    the ADM-WIRE-1 ladder is the unchanged typed refusal.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-ADM-2G / TOPO-LOCAL / TOPO-PROBE-3
//! precedent).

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
    BooleanVolumeOptions, BooleanVolumeRefusal, MembershipRoute, MembershipVerdict, ParamCell,
    Phase0CostCensus, clear_flux, contact_cover, escalate_clear_flux, format_phase0_cost_diag,
    patch_from_nets, phase0_cost_census, reset_phase0_cost,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// The unit-square planar patch `P(u, v) = (u, v, z0)` as a bilinear unit-weight
/// row: its density is `z0 / 3`.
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

/// The bilinear plane row `z = z0` (the `VolumeRow` form of [`plane_patch`]).
fn plane_row(z0: f64) -> VolumeRow {
    patch_row(vec![
        vec![[0.0, 0.0, z0], [0.0, 1.0, z0]],
        vec![[1.0, 0.0, z0], [1.0, 1.0, z0]],
    ])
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

// ---------------------------------------------------------------------------
// (1) The Phase 0 census surface.
// ---------------------------------------------------------------------------

#[test]
fn phase0_cost_census_resets_and_formats() {
    reset_phase0_cost();
    assert_eq!(phase0_cost_census(), Phase0CostCensus::default());
    // The rendered line carries the `_us`-suffixed wall-clock keys the driver
    // excludes and the work counters that must stay deterministic.
    let census = Phase0CostCensus {
        cover_boxes_us: 21_086_134,
        classify_point_us: 169_000_000,
        classify_point_calls: 10_000,
        cover_boxes_calls: 3_671,
        ..Phase0CostCensus::default()
    };
    let line = format_phase0_cost_diag(&census);
    assert!(line.starts_with("phase0_cost_diag "));
    assert!(line.contains("cover_boxes_us=21086134"));
    assert!(line.contains("classify_point_us=169000000"));
    assert!(line.contains("classify_point_calls=10000"));
    assert!(line.contains("cover_boxes_calls=3671"));
}

// ---------------------------------------------------------------------------
// (2) The cover is deterministic and certifies a separated pair (work-saving).
// ---------------------------------------------------------------------------

#[test]
fn contact_cover_is_deterministic_and_certifies_separation() {
    let p = plane_row(5.0);
    let others = box_rows([-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]);
    let first = contact_cover(&p, &others, 4).expect("an admitted cover");
    let second = contact_cover(&p, &others, 4).expect("an admitted cover");
    assert_eq!(first, second, "the cover output must be bit-identical");
    // The plane's image is certified disjoint from the box, so no cell of the
    // unit square can meet it and the cover is empty.
    assert!(first.is_empty(), "a certified-clear pair yields no cover cell");
}

// ---------------------------------------------------------------------------
// (3) The certification contract is preserved on a clear cell.
// ---------------------------------------------------------------------------

#[test]
fn clear_flux_certifies_a_clear_cell() {
    let p = plane_patch(5.0);
    let others = box_rows([-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]);
    let options = BooleanVolumeOptions::default();
    let outcome = clear_flux(&p, &unit_cell(), &others, &options, false);
    assert_eq!(
        outcome.expect("a clear outside cell certifies"),
        (0.0, 0.0)
    );
}

// ---------------------------------------------------------------------------
// (4) The typed refusal contract is preserved on exhaustion.
// ---------------------------------------------------------------------------

#[test]
fn clear_flux_refuses_when_every_rung_is_indeterminate() {
    let p = plane_patch(0.5);
    let mut witness =
        |_point: [f64; 3], _route: MembershipRoute| -> MembershipVerdict {
            MembershipVerdict::Indeterminate
        };
    let outcome = escalate_clear_flux(&p, &unit_cell(), MembershipRoute::Rational, &mut witness);
    assert_eq!(outcome, Err(BooleanVolumeRefusal::MembershipIndeterminate));
}
