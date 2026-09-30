//! TOPO-ATLAS-COMPOSE-1 required suite -- wiring the certified composition
//! edges (region merging + arc arming).
//!
//! The packet composes the landed topology edges into the funnel that runs
//! before the f1/monocoque admission refusal:
//!
//! 1. Cross-patch component merging (the second adjacency certificate): two
//!    clear cells on patches `p`, `p'` merge when the patches share a
//!    CERTIFIED B-rep edge with parameter correspondence `phi`, the cells
//!    contain boundary segments overlapping positively under `phi`, and the
//!    edge is a certified boundary edge of both. Corner-only contact does not
//!    merge. The merged partition is witnessed once per component.
//! 2. Arc arming (Cor 18.1 via Theorem 8): the per-pair gate certifies a
//!    regular arc box per contact domain, stitches the certified segments with
//!    `continue_arcs`, and arms the certified source-plane tangent direction so
//!    `ParamCell::refine` splits normal to the arc. Where no arc certifies the
//!    landed isotropic schedule is untouched; the schedule is never a predicate
//!    (Theorem 19).
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-TOPO-ATLAS-A2 /
//! LP-TOPO-ATLAS-A4W precedent).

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

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

#[path = "../src/atlas/flux_poly.rs"]
pub mod flux_poly;

#[path = "../src/atlas/flux_rational.rs"]
pub mod flux_rational;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
    pub use crate::atlas_tangent_tube::characteristic;
    pub use crate::{flux_poly, flux_rational};
}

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

use atlas::characteristic::{
    Box4, CharacteristicPair, Point4, arc_atlas_census, arc_plane_direction,
    certified_arc_direction_from_domains, certify_regular_arc, continue_arcs,
    format_arc_atlas_diag, reset_arc_atlas_census,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

use bd_bridge::membership::{
    BooleanVolumeRefusal, CertifiedSeam, MembershipVerdict, ParamCell, Patch,
    certified_arc_direction, clear_certified_arc_direction, clear_region_components,
    composed_region_components, contact_bracket, patch_from_nets, region_witness_census,
    reset_region_witness_census, set_gate_arc_direction, witness_composed_region_flux,
};

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the leaf's outward-rounded operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_add(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

// ---------------------------------------------------------------------------
// The synthetic transversal oracle: F(u, v, s, t) = (u - s, v - t, u + v - 1).
//
// Its zero set is the graph `s = u`, `t = v`, `u + v = 1`; in the source plane
// this is the transverse line `u + v = 1`, with cofactor tangent
// `(1, -1, 1, -1)`, so the parameter-plane direction is `(1, -1)`. `D_xF`
// (x = u, v, s) is the invertible constant matrix [[1, 0, -1], [0, 1, 0],
// [1, 1, 0]], so the parametric Krawczyk inclusion closes exactly.
// ---------------------------------------------------------------------------

struct DiagonalPair;

impl CharacteristicPair for DiagonalPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - x[2], x[1] - x[3], x[0] + x[1] - 1.0]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [
            iv_sub(b[0], b[2]),
            iv_sub(b[1], b[3]),
            iv_sub(iv_add(b[0], b[1]), deg(1.0)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(-1.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(-1.0)],
            [deg(1.0), deg(1.0), deg(0.0), deg(0.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }
}

/// A source-plane box with fixed graph widths and the marching coordinate
/// `tau = t` on `[t_lo, t_hi]`. The graph `(u, v, s) = (1 - t, t, 1 - t)`
/// stays strictly inside `[0.1, 0.9]^3` for `t` in `[0.2, 0.8]`.
fn diagonal_domain(t_lo: f64, t_hi: f64) -> Box4 {
    [[0.1, 0.9], [0.1, 0.9], [0.1, 0.9], [t_lo, t_hi]]
}

fn cell(u_lo: f64, u_hi: f64, v_lo: f64, v_hi: f64) -> ParamCell {
    ParamCell {
        u_lo,
        u_hi,
        v_lo,
        v_hi,
    }
}

/// A bilinear patch `P(u, v) = (u, v, u v)` (unit weights, positive
/// orientation): a non-constant production density for the bracket fixtures.
fn unit_patch() -> Patch {
    let data = vec![
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
    ];
    patch_from_nets(2, 2, data, vec![1.0, 1.0, 1.0, 1.0], 1.0).expect("valid bilinear patch")
}

// ---------------------------------------------------------------------------
// (a) Two patches sharing a certified B-rep edge merge their clear cells into
//     ONE component with ONE witness (cross-patch identity).
// ---------------------------------------------------------------------------

/// The shared edge is patch 0's `u_hi` (`side 1`) and patch 1's `u_lo`
/// (`side 0`), with the identity correspondence.
fn identity_seam() -> CertifiedSeam {
    CertifiedSeam {
        patch_a: 0,
        patch_b: 1,
        side_a: 1,
        side_b: 0,
        phi_scale: 1.0,
        phi_shift: 0.0,
        certified: true,
    }
}

#[test]
fn cross_patch_seam_merges_clear_cells_into_one_component() {
    reset_region_witness_census();
    // Patch 0 cell touches u = 1 with v in [0, 0.5]; patch 1 cell touches
    // u = 0 with v in [0, 0.5]: the correspondence carries the segments onto
    // each other with positive length.
    let cells = vec![cell(0.5, 1.0, 0.0, 0.5), cell(0.0, 0.5, 0.0, 0.5)];
    let patch_of = vec![0usize, 1usize];
    let seams = vec![identity_seam()];

    let components = composed_region_components(&cells, &patch_of, &seams);
    assert_eq!(components.len(), 1, "the certified seam merges the cells");
    // The component members are listed in canonical address order, so the
    // patch-1 cell (u_lo = 0.0) precedes the patch-0 cell (u_lo = 0.5).
    assert_eq!(components[0], vec![1, 0]);

    let mut witness = |_index: usize, _point: [f64; 2]| MembershipVerdict::Inside;
    let mut cell_flux =
        |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> { Ok((1.0, 1.0)) };
    let mut fallback =
        |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> { Ok((0.0, 0.0)) };
    let (lo, hi) = witness_composed_region_flux(
        &cells,
        &patch_of,
        &seams,
        &mut witness,
        &mut cell_flux,
        &mut fallback,
    )
    .expect("composed region");

    let census = region_witness_census();
    assert_eq!(
        census.witness_calls_total, 1,
        "one witness per merged region"
    );
    assert_eq!(census.regions, 1);
    assert_eq!(census.per_cell_fallback_calls, 0);
    assert_eq!(
        (lo, hi),
        (2.0, 2.0),
        "both cells are inside the same region"
    );
}

// ---------------------------------------------------------------------------
// (b) A corner-only touch does NOT merge (soundness).
// ---------------------------------------------------------------------------

#[test]
fn corner_only_touch_does_not_merge() {
    reset_region_witness_census();
    // The boundary segments meet only at the shared corner v = 0.5: the
    // correspondence overlap is measure-zero, so no merge.
    let cells = vec![cell(0.5, 1.0, 0.0, 0.5), cell(0.0, 0.5, 0.5, 1.0)];
    let patch_of = vec![0usize, 1usize];
    let seams = vec![identity_seam()];

    let components = composed_region_components(&cells, &patch_of, &seams);
    assert_eq!(components.len(), 2, "corner contact is not adjacency");

    let mut witness = |_index: usize, _point: [f64; 2]| MembershipVerdict::Inside;
    let mut cell_flux =
        |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> { Ok((1.0, 1.0)) };
    let mut fallback =
        |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> { Ok((0.0, 0.0)) };
    let _ = witness_composed_region_flux(
        &cells,
        &patch_of,
        &seams,
        &mut witness,
        &mut cell_flux,
        &mut fallback,
    )
    .expect("composed region");
    assert_eq!(region_witness_census().witness_calls_total, 2);
}

#[test]
fn uncertified_seam_does_not_merge() {
    // The same positive-length overlap, but the edge is NOT certified as a
    // boundary edge of both patches: no geometric assertion, no merge.
    let cells = vec![cell(0.5, 1.0, 0.0, 0.5), cell(0.0, 0.5, 0.0, 0.5)];
    let patch_of = vec![0usize, 1usize];
    let mut seam = identity_seam();
    seam.certified = false;
    let components = composed_region_components(&cells, &patch_of, &[seam]);
    assert_eq!(components.len(), 2);
}

#[test]
fn composed_partition_reduces_to_the_landed_single_patch_partition() {
    reset_region_witness_census();
    // One patch, no seams: the composed partition is exactly the landed
    // dyadic partition (and one witness per landed component).
    let cells = vec![
        cell(0.0, 0.5, 0.0, 0.5),
        cell(0.5, 1.0, 0.0, 0.5),
        cell(0.0, 0.25, 0.75, 1.0),
    ];
    let patch_of = vec![0usize, 0, 0];
    assert_eq!(
        composed_region_components(&cells, &patch_of, &[]),
        clear_region_components(&cells)
    );
}

// ---------------------------------------------------------------------------
// (c)+(d) The certified arc direction arms transverse_split through the
//         production path, and arc_atlas_diag reports the certified arc box.
// ---------------------------------------------------------------------------

#[test]
fn certified_arc_direction_arms_transverse_split() {
    reset_arc_atlas_census();
    clear_certified_arc_direction();
    let pair = DiagonalPair;

    // The production gate: certify a regular arc box per contact domain and
    // stitch the certified segments.
    let single = certify_regular_arc(&pair, &diagonal_domain(0.2, 0.8)).expect("arc certifies");
    let direction = arc_plane_direction(&pair, &single).expect("transverse plane direction");
    assert!(
        direction[0] > 0.0 && direction[1] < 0.0,
        "the transverse line"
    );
    assert!(
        (direction[0] + direction[1]).abs() < 1e-12,
        "the cofactor tangent is the anti-diagonal"
    );

    // The gate reports the same direction over the contact domains.
    let gated =
        certified_arc_direction_from_domains(&pair, &[diagonal_domain(0.2, 0.8)]).expect("gate");
    assert_eq!(gated, direction);

    // Two adjacent domains continue into one chain.
    let chained = certified_arc_direction_from_domains(
        &pair,
        &[diagonal_domain(0.2, 0.5), diagonal_domain(0.5, 0.8)],
    )
    .expect("chained gate");
    assert_eq!(chained, direction);
    assert!(continue_arcs(&[single.clone()]).is_ok());

    // The composition edge arms the direction; the refine site consults it.
    assert!(set_gate_arc_direction(Some(direction)));
    assert_eq!(certified_arc_direction(), Some(direction));

    let cell = ParamCell::unit();
    assert_eq!(
        cell.refine(certified_arc_direction()),
        cell.transverse_split(direction),
        "the scheduler follows the certified direction"
    );
    // The cofactor tangent ties at |du| == |dv|, so the transverse split
    // coincides with the landed isotropic split on the square cell: the
    // certified brackets are bit-identical (Theorem 19 identity, Cor 18.1).
    let patch = unit_patch();
    let (transverse_0, transverse_1) = cell.refine(certified_arc_direction());
    let (isotropic_0, isotropic_1) = cell.split();
    assert_eq!((transverse_0, transverse_1), (isotropic_0, isotropic_1));
    assert_eq!(
        contact_bracket(&patch, &transverse_0),
        contact_bracket(&patch, &isotropic_0)
    );
    assert_eq!(
        contact_bracket(&patch, &transverse_1),
        contact_bracket(&patch, &isotropic_1)
    );

    // An uncertified gate clears the direction: the landed isotropic schedule.
    assert!(!set_gate_arc_direction(None));
    assert_eq!(certified_arc_direction(), None);
    assert_eq!(cell.refine(certified_arc_direction()), cell.split());

    // (d) The production gate produced certified arc boxes; the diag carries it.
    let census = arc_atlas_census();
    assert!(census.arc_boxes > 0, "arc_atlas_diag arc_boxes > 0");
    let diag = format_arc_atlas_diag(&census);
    assert!(diag.starts_with("arc_atlas_diag "));
    assert!(
        !diag.contains("arc_boxes=0"),
        "arc boxes are certified: {diag}"
    );
}

// ---------------------------------------------------------------------------
// (e) witness_calls_total determinism across three runs.
// ---------------------------------------------------------------------------

fn run_composed() -> ((f64, f64), Vec<Vec<usize>>, (u64, u64)) {
    reset_region_witness_census();
    let cells = vec![cell(0.5, 1.0, 0.0, 0.5), cell(0.0, 0.5, 0.0, 0.5)];
    let patch_of = vec![0usize, 1usize];
    let seams = vec![identity_seam()];
    let mut witness = |_index: usize, _point: [f64; 2]| MembershipVerdict::Inside;
    let mut cell_flux =
        |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> { Ok((1.0, 1.0)) };
    let mut fallback =
        |_cell: &ParamCell| -> Result<(f64, f64), BooleanVolumeRefusal> { Ok((0.0, 0.0)) };
    let bracket = witness_composed_region_flux(
        &cells,
        &patch_of,
        &seams,
        &mut witness,
        &mut cell_flux,
        &mut fallback,
    )
    .expect("composed region");
    let components = composed_region_components(&cells, &patch_of, &seams);
    let census = region_witness_census();
    (
        bracket,
        components,
        (census.witness_calls_total, census.regions),
    )
}

#[test]
fn witness_calls_total_is_deterministic_across_three_runs() {
    let first = run_composed();
    let second = run_composed();
    let third = run_composed();
    assert_eq!(first, second, "run 2 must be bit-identical to run 1");
    assert_eq!(second, third, "run 3 must be bit-identical to run 2");
    assert_eq!(
        first.2,
        (1, 1),
        "one witness for the merged cross-patch region"
    );
}
