//! LP-SEED-DIAG-2 required suite — the probe-level seed-failure discriminator.
//!
//! The suite pins the diagnosis instrument and the three mutually exclusive
//! readings the packet's fixtures must produce:
//!
//! * (i) an intersecting pair whose float probe converges IN the box with
//!   `||S_a|| -> 0` and whose a-posteriori epsilon-inflation preview certifies:
//!   **H-WIDTH** (the certified refusal was width, not existence);
//! * (ii) a disjoint pair at gap `g` whose closest-point float residual is the
//!   gap: **H-DISJOINT** (the certified refusal is CORRECT);
//! * (iii) an open-arc pair whose tangent never sweeps the `perp a` hyperplane,
//!   so `F` is driven to zero while `|psi_a|` stays bounded away from zero:
//!   **H-GAUGE** (the square system genuinely has no root).
//!
//! It also pins the instrument's inertness (nothing is recorded without the
//! diag armed) and the source shapes the packet's anchors name.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the
//! characteristic leaf directly with `#[path]` under an `atlas` alias (the
//! LP-TOPO-LOCAL-DE precedent).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

#[path = "../src/atlas/characteristic.rs"]
pub mod characteristic;

mod atlas {
    pub use crate::{characteristic, chart_inclusion, contract};

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract` module's `AtlasRefusal` mapping.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
        }
    }
}

use atlas::characteristic::{
    Box4, CharacteristicConfig, CharacteristicPair, Point4, SEED_PROBE_TOL, SeedProbeClass,
    SeedProbeRoute, classify_seed_probe, gap_probe_at, probe_pair_at, reset_seed_probe_diag,
    seed_probe_diag, with_seed_probe_diag,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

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

fn cell() -> Box4 {
    [[0.2, 0.8]; 4]
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// The intersecting fixture: `P(u,v) = (u, v, u^2 + (v - 1/2)^2 - 1/4)` against
/// the plane `Q(s,t) = (s, t, 0)`. The two surfaces cross along the parabola
/// `{(u, v, 0) : u^2 + (v - 1/2)^2 = 1/4}`; `(1/2, 1/2, 1/2, 1/2)` is an
/// in-box root of `S_{e1}`.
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

/// The disjoint fixture: two parallel planes `z = 0` and `z = -g`. The contact
/// residual is `[u - s, v - t, g]`, so its minimum over the box is exactly the
/// gap `g` and no root exists.
struct DisjointPair {
    gap: f64,
}

impl CharacteristicPair for DisjointPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        [u - s, v - t, self.gap]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        [iv_sub(u, s), iv_sub(v, t), deg(self.gap)]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(-1.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(-1.0)],
            [deg(0.0), deg(0.0), deg(0.0), deg(0.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }
}

/// The open-arc fixture: `F = [u - s, v - t, u + v + s + t - 2]`, whose zero set
/// is the line `(u, 1 - u, u, 1 - u)`. The cofactor tangent is the constant
/// `tau* = [2, -2, 2, -2]`, so the direction `e1` gauge `psi_{e1} = 2` never
/// vanishes anywhere in the box: `F` has zeros but `S_{e1}` does not.
struct OpenArcPair;

impl CharacteristicPair for OpenArcPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        [u - s, v - t, u + v + s + t - 2.0]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        [
            iv_sub(u, s),
            iv_sub(v, t),
            iv_sub(iv_add(iv_add(u, v), iv_add(s, t)), deg(2.0)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(-1.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(-1.0)],
            [deg(1.0), deg(1.0), deg(1.0), deg(1.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(-1.0), deg(-1.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(1.0), deg(1.0), deg(1.0)]
    }
}

// ---------------------------------------------------------------------------
// (i) H-WIDTH: float in-box, ||S_a|| -> 0, the preview rung certifies.
// ---------------------------------------------------------------------------

#[test]
fn intersecting_pair_classifies_h_width() {
    let pair = IntersectingPair;
    let direction = [1.0_f64, 0.0, 0.0, 0.0];
    let record = probe_pair_at(&pair, direction, [0.5, 0.5, 0.5, 0.5], &cell(), config())
        .expect("the intersecting fixture has an in-box float root");

    assert_eq!(record.route, SeedProbeRoute::Square, "the polished route");
    assert!(record.inside_box, "the endpoint is in the seed box");
    assert!(
        record.s_residual_max < SEED_PROBE_TOL,
        "the square system was driven to zero: {record:?}"
    );
    assert!(
        record.preview_certified.iter().any(|&rung| rung),
        "the a-posteriori epsilon inflation certifies: {record:?}"
    );
    assert_eq!(classify_seed_probe(&record), SeedProbeClass::HWidth);
}

// ---------------------------------------------------------------------------
// (ii) H-DISJOINT: the closest-point residual is the gap.
// ---------------------------------------------------------------------------

#[test]
fn disjoint_pair_at_gap_classifies_h_disjoint() {
    let gap = 0.25_f64;
    let pair = DisjointPair { gap };
    let direction = [1.0_f64, 0.0, 0.0, 0.0];
    let record = gap_probe_at(&pair, direction, &[[0.0, 1.0]; 4], config());

    assert_eq!(record.route, SeedProbeRoute::Contact, "the gap route");
    assert!(
        (record.f_residual_max - gap).abs() <= 1.0e-9,
        "the closest-point residual is the gap: {record:?}"
    );
    assert!(
        record.preview_certified.iter().all(|&rung| !rung),
        "a disjoint pair certifies nowhere: {record:?}"
    );
    assert_eq!(classify_seed_probe(&record), SeedProbeClass::HDisjoint);
}

// ---------------------------------------------------------------------------
// (iii) H-GAUGE: F-driven endpoint, |psi_a| bounded away from zero.
// ---------------------------------------------------------------------------

#[test]
fn open_arc_pair_classifies_h_gauge() {
    let pair = OpenArcPair;
    let direction = [1.0_f64, 0.0, 0.0, 0.0];
    let record = gap_probe_at(&pair, direction, &[[0.0, 1.0]; 4], config());

    assert_eq!(record.route, SeedProbeRoute::Contact, "the F-driven route");
    assert!(
        record.f_residual_max < SEED_PROBE_TOL,
        "F has a zero in the box: {record:?}"
    );
    assert!(
        record.psi_abs > SEED_PROBE_TOL,
        "the e1 gauge never sweeps zero: {record:?}"
    );
    assert!(
        record.preview_certified.iter().all(|&rung| !rung),
        "S_a has no root to certify: {record:?}"
    );
    assert_eq!(classify_seed_probe(&record), SeedProbeClass::HGauge);
}

// ---------------------------------------------------------------------------
// Inertness: nothing is recorded unless the diag is armed.
// ---------------------------------------------------------------------------

#[test]
fn probe_ledger_is_inert_without_the_diag_armed() {
    let pair = IntersectingPair;
    let direction = [1.0_f64, 0.0, 0.0, 0.0];
    reset_seed_probe_diag();
    let _ = probe_pair_at(&pair, direction, [0.5, 0.5, 0.5, 0.5], &cell(), config());
    assert!(
        seed_probe_diag().probes.is_empty(),
        "an unarmed probe is not recorded"
    );

    with_seed_probe_diag(true, || {
        let record = probe_pair_at(&pair, direction, [0.5, 0.5, 0.5, 0.5], &cell(), config())
            .expect("the in-box root");
        assert_eq!(record.route, SeedProbeRoute::Square);
    });
    let diag = seed_probe_diag();
    assert_eq!(diag.probes.len(), 1, "the armed probe is recorded");
    assert!(
        diag.preview_certified_counts.iter().any(|&count| count > 0),
        "the preview rung count is recorded"
    );
    reset_seed_probe_diag();
}

// ---------------------------------------------------------------------------
// The instrument does not change a seed verdict (Theorem-19 posture).
// ---------------------------------------------------------------------------

#[test]
fn probe_instrument_is_verdict_neutral() {
    let pair = OpenArcPair;
    let leaves: [Box4; 1] = [[[0.0, 1.0]; 4]];
    let off = with_seed_probe_diag(false, || {
        atlas::characteristic::seed_pair_over_leaves(&leaves, |leaf| {
            atlas::characteristic::seed_pair(&pair, leaf, config())
        })
    });
    let on = with_seed_probe_diag(true, || {
        atlas::characteristic::seed_pair_over_leaves(&leaves, |leaf| {
            atlas::characteristic::seed_pair(&pair, leaf, config())
        })
    });
    assert_eq!(
        off.is_ok(),
        on.is_ok(),
        "the diag must not change a verdict class"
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
// Source pins for the diagnosis devices.
// ---------------------------------------------------------------------------

#[test]
fn seed_diag2_devices_are_source_pinned() {
    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "pub enum SeedProbeRoute",
        "pub enum SeedProbeClass",
        "pub struct SeedProbeRecord",
        "pub enum SeedCertFailMode",
        "pub struct SeedCertFailRecord",
        "pub struct SeedProbeDiag",
        "pub fn classify_seed_probe(",
        "pub fn preview_certify_ladder",
        "pub fn probe_pair_at",
        "pub fn gap_probe_at",
        "fn certify_square4_record",
        "record_seed_cert_fail(",
        "fn build_seed_probe_record",
        "pub fn format_seed_probe_diag(",
        "seed_probe_diag verdict=",
    ] {
        assert!(
            source.contains(present),
            "the LP-SEED-DIAG-2 device `{present}` must exist in characteristic.rs"
        );
    }
}
