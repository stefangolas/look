//! LP-GATE-DIAG-1 required suite -- the pair-ledger + filter/fan-out/memo/
//! region instrument.
//!
//! The packet lands five additive, inert instruments and this suite pins the
//! three measured properties its done-when names:
//!
//! 1. `near_zero_control_net_gap_flags_a_seam_suspect` -- a synthetic bicubic
//!    pair with coincident rational control points renders `net_gap == 0.0`;
//!    a separated pair renders a large gap; a non-bicubic pair renders the
//!    `INFINITY` sentinel.
//! 2. `hull_settled_depth0_rate` -- far restrictions settle a consultation at
//!    depth 0 (no descent) so the rate is >= 95%; a coincident restriction
//!    forces descent.
//! 3. `merged_region_join_is_a_coarsening` -- the DIAG-ONLY merged-region
//!    approximation joins exactly the touching synthetic covers (the
//!    seamed-landed count stays split).
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-TOPO-ATLAS-A1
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
    ParamCell, clear_region_components, cover_partition_frontier, fanout_bucket, gate_diag_census,
    merged_region_components, min_control_net_gap, patch_from_nets, region_cover_counts,
    reset_gate_diag_census, reset_phase0_census, reset_work_budget,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// One unit-weight bilinear plane `z == z0` (the A1 fixture shape).
fn plane_row(z0: f64) -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[0.0, 0.0, z0], [0.0, 1.0, z0]],
            vec![[1.0, 0.0, z0], [1.0, 1.0, z0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

/// A bicubic unit-weight net whose rational control point `(i, j)` is
/// `(i as f64, j as f64, z0)`.
fn bicubic_patch(z0: f64) -> bd_bridge::membership::Patch {
    let mut data = Vec::with_capacity(16);
    for i in 0..4 {
        for j in 0..4 {
            data.push([i as f64, j as f64, z0]);
        }
    }
    patch_from_nets(4, 4, data, vec![1.0; 16], 1.0).expect("bicubic patch")
}

/// A bilinear sheet `z = -1 + 2 v` that crosses the `z == 0` plane (the A1
/// crossing fixture), so the cover partition is non-trivial.
fn sloped_row() -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[0.0, 0.0, -1.0], [0.0, 1.0, 1.0]],
            vec![[1.0, 0.0, -1.0], [1.0, 1.0, 1.0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

fn cell(u_lo: f64, u_hi: f64, v_lo: f64, v_hi: f64) -> ParamCell {
    ParamCell {
        u_lo,
        u_hi,
        v_lo,
        v_hi,
    }
}

// ---------------------------------------------------------------------------
// (1) Instrument 1 -- the control-net gap.
// ---------------------------------------------------------------------------

#[test]
fn near_zero_control_net_gap_flags_a_seam_suspect() {
    let p = bicubic_patch(0.0);
    let near = bicubic_patch(0.0);
    let far = bicubic_patch(100.0);

    // Coincident rational control points: the upper-bound gap is exactly zero,
    // the seam-suspect signature.
    assert_eq!(min_control_net_gap(&p, &near), 0.0);

    // A separated pair: the gap is large (the tangency/coincidence signature
    // is absent).
    assert!(min_control_net_gap(&p, &far) >= 100.0);

    // A non-bicubic pair carries the INFINITY sentinel.
    let bilinear = patch_from_nets(
        2,
        2,
        vec![
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
        ],
        vec![1.0; 4],
        1.0,
    )
    .expect("bilinear patch");
    assert!(min_control_net_gap(&p, &bilinear).is_infinite());
}

// ---------------------------------------------------------------------------
// (2) Instrument 2 -- the hull-settled depth-0 rate.
// ---------------------------------------------------------------------------

#[test]
fn hull_settled_depth0_rate() {
    // Far restrictions: the root control-hull test separates, so every
    // consultation settles at depth 0.
    reset_gate_diag_census();
    reset_work_budget();
    reset_phase0_census();
    let p = plane_row(0.0);
    let far = vec![plane_row(10.0), plane_row(20.0)];
    let _ = cover_partition_frontier(&p, &far, 3).expect("far cover");
    let settled = gate_diag_census();
    assert!(settled.hull_settled_depth0 >= 1);
    assert_eq!(settled.hull_descended, 0);
    let total = settled.hull_settled_depth0 + settled.hull_descended;
    let rate = settled.hull_settled_depth0 as f64 / total as f64;
    assert!(rate >= 0.95, "depth-0 rate was {rate}");

    // A coincident restriction cannot separate at the root: the recursion
    // descends.
    reset_gate_diag_census();
    reset_work_budget();
    reset_phase0_census();
    let coincident = vec![plane_row(0.0)];
    let _ = cover_partition_frontier(&p, &coincident, 3).expect("coincident cover");
    let descended = gate_diag_census();
    assert_eq!(descended.hull_settled_depth0, 0);
    assert!(descended.hull_descended >= 1);
}

// ---------------------------------------------------------------------------
// (3) Instrument 5 -- the merged-region approximation.
// ---------------------------------------------------------------------------

#[test]
fn merged_region_join_is_a_coarsening() {
    // Two cells that are NOT dyadic edge adjacent but whose image control
    // hulls overlap on all three axes: the merged approximation joins them,
    // the landed seamed partition does not.
    let touching = vec![cell(0.0, 0.5, 0.0, 0.5), cell(0.6, 1.0, 0.6, 1.0)];
    let touching_hulls = vec![
        ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        ([0.5, 0.5, 0.0], [1.5, 1.5, 1.0]),
    ];
    let (seamed, merged) = region_cover_counts(&touching, &touching_hulls);
    assert_eq!(seamed, 2, "the landed seam partition stays split");
    assert_eq!(
        merged, 1,
        "the hull touch joins exactly the touching covers"
    );

    // Non-touching image hulls stay split in both partitions.
    let disjoint_hulls = vec![
        ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        ([10.0, 10.0, 0.0], [11.0, 11.0, 1.0]),
    ];
    assert_eq!(region_cover_counts(&touching, &disjoint_hulls), (2, 2));

    // Dyadic adjacency is always joined by the merged approximation, even
    // when the image hulls do not touch.
    let adjacent = vec![cell(0.0, 0.5, 0.0, 1.0), cell(0.5, 1.0, 0.0, 1.0)];
    let adjacent_hulls = vec![
        ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        ([50.0, 50.0, 0.0], [51.0, 51.0, 1.0]),
    ];
    let (seamed, merged) = region_cover_counts(&adjacent, &adjacent_hulls);
    assert_eq!(seamed, 1);
    assert_eq!(merged, 1);

    // The merged partition is a coarsening: its component count never exceeds
    // the landed one, and it is invariant to the input order.
    let reference = merged_region_components(&touching, &touching_hulls);
    for order in [[1usize, 0], [0, 1]] {
        let permuted: Vec<ParamCell> = order.iter().map(|&i| touching[i]).collect();
        let permuted_hulls: Vec<([f64; 3], [f64; 3])> =
            order.iter().map(|&i| touching_hulls[i]).collect();
        assert_eq!(
            merged_region_components(&permuted, &permuted_hulls).len(),
            reference.len()
        );
    }
    assert!(merged <= seamed);
}

#[test]
fn fanout_buckets_are_canonical() {
    assert_eq!(fanout_bucket(0), "1");
    assert_eq!(fanout_bucket(1), "1");
    assert_eq!(fanout_bucket(2), "2-4");
    assert_eq!(fanout_bucket(4), "2-4");
    assert_eq!(fanout_bucket(5), "5-16");
    assert_eq!(fanout_bucket(16), "5-16");
    assert_eq!(fanout_bucket(17), "17-64");
    assert_eq!(fanout_bucket(64), "17-64");
    assert_eq!(fanout_bucket(65), ">64");
}

// ---------------------------------------------------------------------------
// Artifact print helper: run with `--nocapture` to record the measured
// fixture counters into loop/results/LP-GATE-DIAG-1.json.
// ---------------------------------------------------------------------------

#[test]
fn print_gate_diag_fixture_census() {
    let p = bicubic_patch(0.0);
    let near = bicubic_patch(0.0);
    let far = bicubic_patch(100.0);
    eprintln!(
        "lp_gate_diag1 fixture net_gap near={} far={}",
        min_control_net_gap(&p, &near),
        min_control_net_gap(&p, &far)
    );

    reset_gate_diag_census();
    reset_work_budget();
    reset_phase0_census();
    let row = plane_row(0.0);
    let others = vec![plane_row(10.0), plane_row(20.0)];
    let (cover, counts, inherited) = cover_partition_frontier(&row, &others, 3).expect("far cover");
    let census = gate_diag_census();
    eprintln!(
        "lp_gate_diag1 fixture cover_cells={} depth0={} descended={} from_parent={} from_root={} fanout_cells={} fanout_max={} counts={:?} inherited={}",
        cover.len(),
        census.hull_settled_depth0,
        census.hull_descended,
        census.restriction_from_parent,
        census.restriction_from_root,
        census.fanout_cells,
        census.fanout_max,
        counts,
        inherited,
    );

    // A crossing restriction gives a non-trivial cover partition, so the
    // region diag (emitted on stderr under LOOK_TRACE) reports real counts.
    reset_gate_diag_census();
    reset_work_budget();
    reset_phase0_census();
    let crossing = vec![sloped_row()];
    let (cover, counts, inherited) =
        cover_partition_frontier(&row, &crossing, 3).expect("crossing cover");
    let census = gate_diag_census();
    eprintln!(
        "lp_gate_diag1 fixture2 cover_cells={} depth0={} descended={} from_parent={} from_root={} fanout_cells={} fanout_max={} counts={:?} inherited={}",
        cover.len(),
        census.hull_settled_depth0,
        census.hull_descended,
        census.restriction_from_parent,
        census.restriction_from_root,
        census.fanout_cells,
        census.fanout_max,
        counts,
        inherited,
    );
}
