//! TOPO-WITNESS-W2 required suite -- the projected-hull ray hierarchy.
//!
//! The packet (witness-reduction Theorem 5 / Corollaries 5.1-5.2) projects every
//! keep-list patch control hull onto the plane orthogonal to a canonical ray
//! direction and feeds the projected hulls to the landed CT-200 builder. The
//! witness ray query then discharges every patch whose projected hull misses
//! the projected ray origin, because the whole line misses it; the survivors
//! run the landed 3D crossing machinery unchanged. The hierarchy only prunes,
//! so the certified verdict is bit-identical to the unpruned cast.
//!
//! This suite pins the reduction without touching a certificate:
//!
//! 1. `projected_miss_discharges_a_patch_and_preserves_the_certificate` -- a
//!    patch the 3D scan would visit is discharged by the projected hull (the
//!    whole line misses it), and the pruned certificate equals the unpruned
//!    reference bit-for-bit.
//! 2. `projected_hit_does_not_exclude` -- a patch whose projected hull contains
//!    the projected origin is retained (no false exclusion) and the verdict is
//!    unchanged.
//! 3. `projected_hierarchy_is_deterministic_across_three_runs` -- three runs
//!    produce identical verdicts, crossings and counters.
//! 4. `projected_hierarchy_is_built_once_per_direction` -- two classifications
//!    against the same operand rows build the 2D index once.
//! 5. `projected_census_reports_the_falsifying_counter` -- the census reports
//!    `projected_hull_exclusions`.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the TOPO-INTEGRATION-COST
//! / TOPO-ADM-WIRE precedent).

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
    MembershipVerdict, classify_point, classify_ray_with_evidence, format_projected_hull_diag,
    phase0_census, reset_cover_work_budget, reset_phase0_census, reset_work_budget,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// The bilinear unit-weight plane `x == x0` over the `y x z` rectangle.
fn x_plane_row(x0: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[x0, y0, z0], [x0, y1, z0]],
            vec![[x0, y0, z1], [x0, y1, z1]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

/// The bilinear unit-weight plane `z == z0` over the `x x y` rectangle.
fn z_plane_row(z0: f64, x0: f64, x1: f64, y0: f64, y1: f64) -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[x0, y0, z0], [x1, y0, z0]],
            vec![[x0, y1, z0], [x1, y1, z0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

const DIR_X: [f64; 3] = [1.0, 0.0, 0.0];
const SEED: u64 = 0x0000_4D4F_4E4F_3601;

// ---------------------------------------------------------------------------
// (1) A patch the 3D scan would visit is discharged by the projected hull, and
//     the pruned certificate matches the unpruned reference bit-for-bit.
// ---------------------------------------------------------------------------

#[test]
fn projected_miss_discharges_a_patch_and_preserves_the_certificate() {
    reset_cover_work_budget();
    // Rows along +x: `b` is the only patch the ray meets; `c` (z == 0, far in y)
    // and `e` (x == 6, far in y) are both visited by the 3D scan and both miss
    // the ray. `e` sets the extremal x so `b`'s crossing is interior.
    let rows = vec![
        x_plane_row(5.0, 0.0, 1.0, 0.0, 1.0),
        z_plane_row(0.0, 0.0, 1.0, 10.0, 11.0),
        x_plane_row(6.0, 10.0, 11.0, 0.0, 1.0),
    ];
    let point = [0.5, 0.5, 0.5];

    // The reference cast does not consult the projected hierarchy.
    let (reference_verdict, reference_crossings) =
        classify_ray_with_evidence(point, DIR_X, &rows).expect("the reference cast certifies");
    assert_eq!(reference_verdict, MembershipVerdict::Inside);

    reset_phase0_census();
    let certificate = classify_point(point, DIR_X, &rows, SEED);
    assert_eq!(certificate.attempts, 0, "the first direction must certify");
    assert_eq!(certificate.refusal, None);
    assert_eq!(certificate.verdict, reference_verdict);
    assert_eq!(certificate.crossings, reference_crossings);

    let census = phase0_census();
    assert!(
        census.projected_hull_exclusions >= 1,
        "the projected hull must discharge at least the far patches"
    );
    assert!(
        (census.projected_hull_exclusions as usize) < rows.len(),
        "the near patch survives the projected test"
    );
    assert!(
        certificate
            .crossings
            .iter()
            .all(|crossing| crossing.patch == 0)
    );
}

// ---------------------------------------------------------------------------
// (2) A patch whose projected hull contains the projected origin is retained.
// ---------------------------------------------------------------------------

#[test]
fn projected_hit_does_not_exclude() {
    reset_cover_work_budget();
    // The ray `+z` from between the two unit planes only meets `z == 10`; both
    // project to the same unit square, so the projected origin is inside both.
    let rows = vec![
        z_plane_row(0.0, 0.0, 1.0, 0.0, 1.0),
        z_plane_row(10.0, 0.0, 1.0, 0.0, 1.0),
    ];
    let point = [0.5, 0.5, 5.0];
    let direction = [0.0, 0.0, 1.0];

    let (reference_verdict, reference_crossings) =
        classify_ray_with_evidence(point, direction, &rows).expect("the reference cast certifies");

    reset_phase0_census();
    let certificate = classify_point(point, direction, &rows, SEED);
    assert_eq!(certificate.attempts, 0);
    assert_eq!(certificate.verdict, reference_verdict);
    assert_eq!(certificate.crossings, reference_crossings);

    let census = phase0_census();
    assert_eq!(census.projected_hull_exclusions, 0);
}

// ---------------------------------------------------------------------------
// (3) The hierarchy is deterministic across three runs.
// ---------------------------------------------------------------------------

#[test]
fn projected_hierarchy_is_deterministic_across_three_runs() {
    let rows = vec![
        x_plane_row(5.0, 0.0, 1.0, 0.0, 1.0),
        z_plane_row(0.0, 0.0, 1.0, 10.0, 11.0),
        x_plane_row(6.0, 10.0, 11.0, 0.0, 1.0),
    ];
    let point = [0.5, 0.5, 0.5];
    let run = || {
        reset_work_budget();
        reset_cover_work_budget();
        let certificate = classify_point(point, DIR_X, &rows, SEED);
        let census = phase0_census();
        (
            certificate.verdict,
            certificate.attempts,
            certificate.crossings,
            census.projected_hull_builds,
            census.projected_hull_exclusions,
        )
    };
    let first = run();
    let second = run();
    let third = run();
    assert_eq!(first, second);
    assert_eq!(second, third);
}

// ---------------------------------------------------------------------------
// (4) Two classifications against the same rows build the 2D index once.
// ---------------------------------------------------------------------------

#[test]
fn projected_hierarchy_is_built_once_per_direction() {
    let rows = vec![
        z_plane_row(0.0, 0.0, 1.0, 0.0, 1.0),
        z_plane_row(10.0, 0.0, 1.0, 0.0, 1.0),
    ];
    let point = [0.5, 0.5, 5.0];
    let direction = [0.0, 0.0, 1.0];

    reset_work_budget();
    reset_cover_work_budget();
    let first = classify_point(point, direction, &rows, SEED);
    assert_eq!(first.attempts, 0);
    assert_eq!(phase0_census().projected_hull_builds, 1);

    let second = classify_point(point, direction, &rows, SEED);
    assert_eq!(second.attempts, 0);
    let census = phase0_census();
    assert_eq!(
        census.projected_hull_builds, 1,
        "the second query must reuse the cached 2D index"
    );
    assert_eq!(census.witness_parse_cache_hits, 1);
    assert_eq!(first.verdict, second.verdict);
    assert_eq!(first.crossings, second.crossings);
}

// ---------------------------------------------------------------------------
// (5) The census reports the falsifying counter on its own trace line.
// ---------------------------------------------------------------------------

#[test]
fn projected_census_reports_the_falsifying_counter() {
    reset_cover_work_budget();
    let rows = vec![
        x_plane_row(5.0, 0.0, 1.0, 0.0, 1.0),
        z_plane_row(0.0, 0.0, 1.0, 10.0, 11.0),
        x_plane_row(6.0, 10.0, 11.0, 0.0, 1.0),
    ];
    let _ = classify_point([0.5, 0.5, 0.5], DIR_X, &rows, SEED);
    let diag = format_projected_hull_diag(&phase0_census());
    assert!(diag.starts_with("witness_projected_diag"));
    assert!(diag.contains("projected_hull_exclusions="));
    assert!(diag.contains("projected_hull_builds="));
    assert!(diag.contains("classify_point_us="));
}
