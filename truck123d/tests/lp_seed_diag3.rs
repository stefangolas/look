//! LP-SEED-DIAG-3 required suite — record the vetoed proposals and fold the
//! origin counters.
//!
//! The LP-SEED-DIAG-2-CENSUS run proved the funnel discards every accepted E4
//! float root at the leaf-box containment gate before the DIAG-2 probe record
//! was pushed, and that the `GateDiagCensus` origin counters are drained on the
//! cover coordinator thread while they are filled on rayon workers. This suite
//! pins the two instrument repairs:
//!
//! * (i) a root OUTSIDE the leaf box is recorded with `inside == false` and the
//!   correct `outside_rel`, while the funnel verdict is unchanged (the record
//!   never touches the veto);
//! * (ii) a parallel cover batch folds its per-job `GateOriginCensus` deltas on
//!   the coordinator, so the returned `from_root` is nonzero (and identical at
//!   1 and N threads); and
//! * (iii) the DIAG-2 record schema is unchanged for in-box probes, with the
//!   ledger gaining only the new `vetoed` / `outside_rel_hist` aggregates.
//!
//! `bd_bridge` and `characteristic` are private to the `truck123d` library, so
//! the suite compiles the module tree directly with `#[path]` (the
//! LP-SEED-DIAG-2 and LP-TOPO-PAR-1 precedents). The `atlas` alias re-exports
//! the CT-000 leaves the two subsystems name.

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

#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/atlas/characteristic.rs"]
pub mod characteristic;
#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;
#[path = "../src/atlas/contract.rs"]
pub mod contract;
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
#[path = "../src/atlas/refusal.rs"]
pub mod refusal;
#[path = "../src/atlas/scheduler.rs"]
pub mod scheduler;

mod atlas {
    pub use crate::{characteristic, chart_inclusion, contract, refusal, scheduler};
}

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use atlas::characteristic::{
    Box4, CharacteristicConfig, CharacteristicPair, Point4, SEED_PROBE_TOL, SeedProbeClass,
    SeedProbeRoute, classify_seed_probe, format_seed_probe_diag, probe_pair_at,
    reset_seed_probe_diag, seed_pair, seed_pair_over_leaves, seed_probe_diag, with_seed_probe_diag,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

use bd_bridge::membership::{
    GateOriginCensus, cover_batch_parallel_origin, reset_phase0_census, reset_work_budget,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the leaf's private outward-rounded operators).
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

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// The in-box cell of the DIAG-2 suite: it contains the fixture root.
fn inside_cell() -> Box4 {
    [[0.2, 0.8]; 4]
}

/// A cell that excludes the fixture root on every axis, so the accepted float
/// proposal is vetoed by the leaf-box containment gate.
fn outside_cell() -> Box4 {
    [[0.75, 1.0]; 4]
}

// ---------------------------------------------------------------------------
// The intersecting fixture (the DIAG-2 shape): `P(u,v) = (u, v, u^2 +
// (v-1/2)^2 - 1/4)` against the plane `Q(s,t) = (s, t, 0)`. The two surfaces
// cross along the parabola `u^2 + (v-1/2)^2 = 1/4`; `(1/2,1/2,1/2,1/2)` is a
// root of `S_{e1}`.
// ---------------------------------------------------------------------------

struct IntersectingPair;

impl CharacteristicPair for IntersectingPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        let r = v - 0.5;
        [u - s, v - t, u * u + r * r - 0.25]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let r = iv_sub(v, deg(0.5));
        [
            iv_sub(u, s),
            iv_sub(v, t),
            iv_sub(iv_add(iv_mul(u, u), iv_mul(r, r)), deg(0.25)),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let (u, v, _s, _t) = (b[0], b[1], b[2], b[3]);
        let two_u = iv_add(u, u);
        let two_r = iv_sub(iv_add(v, v), deg(1.0));
        [
            [deg(1.0), deg(0.0), deg(-1.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(-1.0)],
            [two_u, two_r, deg(0.0), deg(0.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let mut hessian = [[[deg(0.0); 4]; 4]; 3];
        hessian[2][0][0] = deg(2.0);
        hessian[2][1][1] = deg(2.0);
        hessian
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        let two_u = iv_add(u, u);
        let two_r = iv_sub(iv_add(v, v), deg(1.0));
        [
            [next_down(-two_u[1]), next_up(-two_u[0])],
            [next_down(-two_r[1]), next_up(-two_r[0])],
            deg(1.0),
        ]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }
}

// ---------------------------------------------------------------------------
// (i) A vetoed proposal is recorded with inside=false and outside_rel.
// ---------------------------------------------------------------------------

#[test]
fn outside_root_is_recorded_with_inside_false() {
    let pair = IntersectingPair;
    let direction = [1.0_f64, 0.0, 0.0, 0.0];

    reset_seed_probe_diag();
    let record = with_seed_probe_diag(true, || {
        probe_pair_at(
            &pair,
            direction,
            [0.5, 0.5, 0.5, 0.5],
            &outside_cell(),
            config(),
        )
    })
    .expect("the proposal converges; only the containment gate vetoes it");

    assert!(
        !record.inside,
        "the containment verdict is recorded: {record:?}"
    );
    assert!(
        !record.inside_box,
        "inside_box keeps its DIAG-2 meaning: {record:?}"
    );
    assert_eq!(record.inside, record.inside_box, "the two verdicts agree");
    assert!(
        record.outside_rel > 0.0,
        "the vetoed root has a displacement: {record:?}"
    );
    // The fixture root is (1/2, 1/2, 1/2, 1/2); the cell face is at 3/4 and the
    // box width is 1/4, so the relative displacement is 1.0 exactly.
    let expected = (0.75_f64 - 0.5) / (1.0_f64 - 0.75);
    assert!(
        (record.outside_rel - expected).abs() <= 1.0e-9,
        "outside_rel is the face-relative displacement: got {} want {expected}",
        record.outside_rel
    );

    // The veto is in the ledger, and the new aggregates count it.
    let diag = seed_probe_diag();
    assert_eq!(diag.probes.len(), 1, "the vetoed proposal is recorded");
    assert_eq!(diag.vetoed, 1, "the veto split counts the outside root");
    assert_eq!(
        diag.outside_rel_hist[0], 0,
        "no inside probe landed in bucket 0"
    );
    assert_eq!(
        diag.outside_rel_hist.iter().sum::<usize>(),
        1,
        "every probe lands in exactly one bucket"
    );
    reset_seed_probe_diag();
}

#[test]
fn diag3_pre_containment_record_is_verdict_neutral() {
    let pair = IntersectingPair;
    let leaves: [Box4; 1] = [outside_cell()];

    let off = with_seed_probe_diag(false, || {
        seed_pair_over_leaves(&leaves, |leaf| seed_pair(&pair, leaf, config()))
    });
    let on = with_seed_probe_diag(true, || {
        seed_pair_over_leaves(&leaves, |leaf| seed_pair(&pair, leaf, config()))
    });

    assert_eq!(
        off.is_ok(),
        on.is_ok(),
        "the record-before-veto change must not move a verdict class"
    );
    match (off, on) {
        (Ok((left, lc)), Ok((right, rc))) => {
            assert_eq!(left.boundary, right.boundary);
            assert_eq!(left.critical, right.critical);
            assert_eq!(lc, rc);
        }
        (Err(left), Err(right)) => assert_eq!(left.refusal, right.refusal),
        _ => unreachable!("verdict classes compared equal above"),
    }
}

// ---------------------------------------------------------------------------
// (iii) The DIAG-2 schema is unchanged for in-box probes.
// ---------------------------------------------------------------------------

#[test]
fn in_box_probe_keeps_the_diag2_schema() {
    let pair = IntersectingPair;
    let direction = [1.0_f64, 0.0, 0.0, 0.0];

    reset_seed_probe_diag();
    let record = with_seed_probe_diag(true, || {
        probe_pair_at(
            &pair,
            direction,
            [0.5, 0.5, 0.5, 0.5],
            &inside_cell(),
            config(),
        )
    })
    .expect("the intersecting fixture has an in-box float root");

    // The DIAG-2 fields keep their exact meaning.
    assert_eq!(record.route, SeedProbeRoute::Square, "the polished route");
    assert!(record.inside_box, "the endpoint is in the seed box");
    assert!(record.inside, "the containment verdict is recorded");
    assert_eq!(record.outside_rel, 0.0, "an in-box root is not displaced");
    assert!(
        record.s_residual_max < SEED_PROBE_TOL,
        "the square system was driven to zero: {record:?}"
    );
    assert!(
        record.preview_certified.iter().any(|&rung| rung),
        "the a-posteriori epsilon inflation certifies: {record:?}"
    );
    assert_eq!(classify_seed_probe(&record), SeedProbeClass::HWidth);

    // The rendered line keeps every DIAG-2 key and gains only the two new
    // DIAG-3 aggregates.
    let line = format_seed_probe_diag("seed_certified", &seed_probe_diag());
    for key in [
        "seed_probe_diag verdict=seed_certified",
        "probes=1",
        "route_square=1",
        "inside=1",
        "class_hwidth=",
        "f_hist=",
        "angle_hist=",
        "cond_hist=",
        "cert_fail_midpoint=",
        "preview_c2=",
        "vetoed=0",
        "outside_rel_hist=",
    ] {
        assert!(line.contains(key), "the line must carry `{key}`: {line}");
    }
    reset_seed_probe_diag();
}

// ---------------------------------------------------------------------------
// (ii) The parallel cover batch folds its per-job origin deltas.
// ---------------------------------------------------------------------------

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

fn patch_set() -> Vec<VolumeRow> {
    vec![plane_row(0.0), sloped_row(), plane_row(5.0)]
}

fn opposing_set() -> Vec<VolumeRow> {
    vec![
        plane_row(0.0),
        sloped_row(),
        plane_row(10.0),
        plane_row(-10.0),
    ]
}

fn with_pool<R>(threads: usize, f: impl FnOnce() -> R + Send) -> R
where
    R: Send,
{
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .expect("the rayon pool builds");
    pool.install(f)
}

#[test]
fn parallel_cover_origin_folds_on_the_coordinator() {
    let patches = patch_set();
    let others = opposing_set();

    reset_work_budget();
    reset_phase0_census();
    let (covers, origin) = with_pool(4, || {
        cover_batch_parallel_origin(&patches, &others, 3).expect("parallel batch cover")
    });

    assert_eq!(covers.len(), patches.len(), "one cover per kept patch");
    assert_eq!(
        origin.from_parent, 0,
        "the delegate bit is still hardcoded false"
    );
    assert!(
        origin.from_root > 0,
        "the coordinator folded a nonzero from_root: {origin:?}"
    );

    // The fold is thread-count independent: the serial reference, one worker and
    // four workers must report the same origin split and the same covers.
    reset_work_budget();
    reset_phase0_census();
    let (serial_covers, serial_origin) = with_pool(1, || {
        cover_batch_parallel_origin(&patches, &others, 3).expect("single-thread batch cover")
    });
    assert_eq!(covers, serial_covers, "covers are job-order deterministic");
    assert_eq!(
        origin, serial_origin,
        "the folded origin split is thread-count independent"
    );
}

// ---------------------------------------------------------------------------
// Source pins for the diagnosis devices.
// ---------------------------------------------------------------------------

#[test]
fn seed_diag3_devices_are_source_pinned() {
    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "pub struct SeedProbeDiag",
        "pub vetoed: usize",
        "pub outside_rel_hist: [usize; 5]",
        "pub inside: bool",
        "pub outside_rel: f64",
        "fn outside_rel_bucket(",
        "fn outside_rel(",
        "vetoed={} outside_rel_hist={:?}",
    ] {
        assert!(
            source.contains(present),
            "the LP-SEED-DIAG-3 device `{present}` must exist in characteristic.rs"
        );
    }

    let bridge = include_str!("../src/bd_bridge.rs");
    for present in [
        "pub struct GateOriginCensus",
        "pub fn read() -> GateOriginCensus",
        "fn run_cover_job(",
        "cover.map(|cover| {",
        "origin.accumulate(job_origin);",
        "pub fn cover_batch_parallel_origin(",
    ] {
        assert!(
            bridge.contains(present),
            "the LP-SEED-DIAG-3 device `{present}` must exist in bd_bridge.rs"
        );
    }
}
