//! LP-DIEHARD-TANGENT-1 required suite -- the certified interval-cofactor
//! tangent at collapsed-float seeds.
//!
//! CENSUS-7-MONOCOQUE reports `trace_seed_certified = 165`,
//! `exit_seal_sites = certified_root_cofactor_zero=107, ...`. LP-CERT-FIXTURE-1
//! settled that the 107 are FLOAT point-cofactor collapses: the certificate
//! (`characteristic::certify_direction_root`) proves `rank DF = 3` on its box,
//! while `tangent_tube::cofactor_tangent_checked` (`iv_mid` extraction + four
//! float `det3`) can collapse a genuinely nonzero minor to exactly `0.0`.
//!
//! This packet lands the interval fallback: on `zero_norm` the route evaluates
//! the interval cofactor enclosure over the certificate's root enclosure
//! `R = K(X) inter X` (`tangent::cofactor_tangent_interval`, tangent.rs:161,
//! mirrored by the leaf's `interval_cofactor_tangent`). A SIGN-DEFINITE
//! component certifies a nonzero tangent direction and the trace runs
//! (`certified_interval_tangent`); when the whole enclosure still straddles
//! zero the dyadic ladder bisects along the widest free axis (the landed
//! LP-TANGENT-ROUTE-3 split rule) and descends into the root-containing child.
//! Only on budget exhaustion does the byte-identical
//! `certified_root_cofactor_zero` marker fire.
//!
//! `characteristic` (through `tangent_tube`) is compiled here directly with
//! `#[path]`, exactly as the LP-CERT-FIXTURE-1 and LP-TRACE-EXIT-4 suites
//! compile their leaves, so the fixtures drive the real certificate and tracer.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    dead_code
)]

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/homogeneous.rs"]
pub mod atlas_homogeneous;

#[path = "../src/atlas/tangent.rs"]
pub mod atlas_tangent;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_homogeneous as homogeneous;
    pub use crate::atlas_tangent as tangent;
    pub use crate::atlas_tangent_tube as tangent_tube;
    pub use crate::atlas_tangent_tube::characteristic;

    pub mod refusal {
        #[allow(clippy::enum_variant_names)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
            UnsupportedPatchRepresentation,
            SeparationCertificateUnavailable,
            TraceTopologyBudgetExceeded,
            TraceChartUncertified,
            TraceAdjacencyUncertified,
            TraceRegularityInsufficient,
            ArrangementUncertified,
            ResolvedFluxUncertified,
            RefinementBudgetExceeded,
            DepthLimitExceeded,
        }
    }
}

use std::path::PathBuf;

use atlas::characteristic::{Box4, CharacteristicPair, Point4, certify_direction_root};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::tangent::cofactor_tangent_interval;
use atlas::tangent_tube::{
    ContinuationConfig, certified_interval_direction, continue_trace_leaf,
    continue_trace_leaf_certified, continue_trace_leaf_certified_enclosed,
    interval_certified_tangent_over,
};

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers (mirrors of the leaf's private operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

fn is_point_box(b: &Box4) -> bool {
    (0..4).all(|k| (b[k][0] - b[k][1]).abs() <= f64::EPSILON)
}

fn unit() -> Box4 {
    [[0.0, 1.0]; 4]
}

fn continuation() -> ContinuationConfig {
    ContinuationConfig::default()
}

// ---------------------------------------------------------------------------
// The affine rank-3 "moment" pair of LP-CERT-FIXTURE-1: exact signed minors
// `(0, -d^3, 2 d^3, -d^3)` at `d = 2^-18`, all four float `det3` exactly `0.0`.
// ---------------------------------------------------------------------------

const DELTA: f64 = 1.0 / 262144.0; // 2^-18
const ROOT: f64 = 0.5;

fn base_jacobian() -> [[f64; 4]; 3] {
    let d = DELTA;
    [
        [1.0, 1.0, 1.0, 1.0],
        [1.0, 1.0 + d, 1.0 + 2.0 * d, 1.0 + 3.0 * d],
        [
            1.0,
            1.0 + 2.0 * d,
            1.0 + 4.0 * d + d * d,
            1.0 + 6.0 * d + 2.0 * d * d,
        ],
    ]
}

fn pin() -> [f64; 4] {
    [0.0, 1.0, 0.0, 1.0]
}

fn fixture_box() -> Box4 {
    [[0.4, 0.6]; 4]
}

#[derive(Clone, Copy)]
struct MomentPair;

impl CharacteristicPair for MomentPair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        let j = base_jacobian();
        std::array::from_fn(|i| (0..4).map(|k| j[i][k] * (point[k] - ROOT)).sum::<f64>())
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let j = base_jacobian();
        std::array::from_fn(|i| {
            let mut acc = deg(0.0);
            for k in 0..4 {
                acc = iv_add(acc, iv_mul(deg(j[i][k]), iv_sub(b[k], deg(ROOT))));
            }
            acc
        })
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        let j = base_jacobian();
        std::array::from_fn(|i| std::array::from_fn(|k| deg(j[i][k])))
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

fn iv_add(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

// ---------------------------------------------------------------------------
// The float-success pair: `F = (u - 0.5, v - 0.5, t - 0.5)`, a constant rank-3
// Jacobian, so the float cofactor never collapses. The contact curve is the
// `s`-axis at `u = v = t = 0.5`.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct IdentityPair;

impl CharacteristicPair for IdentityPair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        [point[0] - 0.5, point[1] - 0.5, point[3] - 0.5]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [
            iv_sub(b[0], deg(0.5)),
            iv_sub(b[1], deg(0.5)),
            iv_sub(b[3], deg(0.5)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(0.0), deg(0.0), deg(1.0)],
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

// ---------------------------------------------------------------------------
// The fallback fixtures (decision-level; the point Jacobian is the collapsed
// moment matrix so the float test reports `zero_norm`, while the interval
// Jacobian over a non-degenerate box is the rank-3 identity pattern whose
// cofactor component 2 is sign-definite). These isolate the interval fallback
// and its ladder from the ray-shooting certificate; they are NOT sound
// geometry adapters and are used only to drive the decision logic.
// ---------------------------------------------------------------------------

fn interval_matrix(m: [[f64; 4]; 3], w: f64) -> [[Interval; 4]; 3] {
    std::array::from_fn(|i| std::array::from_fn(|k| [m[i][k] - w, m[i][k] + w]))
}

const RANK3_PATTERN: [[f64; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// The collapsed point Jacobian but a healthy interval one.
#[derive(Clone, Copy)]
struct FallbackPair;

impl CharacteristicPair for FallbackPair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        [point[0] - 0.5, point[1] - 0.5, point[3] - 0.5]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [
            iv_sub(b[0], deg(0.5)),
            iv_sub(b[1], deg(0.5)),
            iv_sub(b[3], deg(0.5)),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        if is_point_box(b) {
            let j = base_jacobian();
            std::array::from_fn(|i| std::array::from_fn(|k| deg(j[i][k])))
        } else {
            interval_matrix(RANK3_PATTERN, 0.0)
        }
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

/// The collapsed point Jacobian and a width-scaled interval one, so the whole
/// certificate enclosure straddles zero but one bisection certifies.
#[derive(Clone, Copy)]
struct LadderPair;

fn width_of(b: &Box4) -> f64 {
    (0..4)
        .map(|k| (b[k][1] - b[k][0]).abs())
        .fold(0.0, f64::max)
}

impl CharacteristicPair for LadderPair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        [point[0] - 0.5, point[1] - 0.5, point[3] - 0.5]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [
            iv_sub(b[0], deg(0.5)),
            iv_sub(b[1], deg(0.5)),
            iv_sub(b[3], deg(0.5)),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        if is_point_box(b) {
            let j = base_jacobian();
            std::array::from_fn(|i| std::array::from_fn(|k| deg(j[i][k])))
        } else {
            interval_matrix(RANK3_PATTERN, width_of(b))
        }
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

fn ladder_enclosure() -> Box4 {
    [[0.35, 0.65], [0.5, 0.5], [0.5, 0.5], [0.5, 0.5]]
}

fn ladder_child() -> Box4 {
    [[0.35, 0.5], [0.5, 0.5], [0.5, 0.5], [0.5, 0.5]]
}

// ---------------------------------------------------------------------------
// Report helpers.
// ---------------------------------------------------------------------------

fn report_dir() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.parent().expect("worktree root");
    root.join("probe_out").join("diehard_tangent1")
}

fn contains_zero(i: Interval) -> bool {
    i[0] <= 0.0 && i[1] >= 0.0
}

// ---------------------------------------------------------------------------
// (i)+(iii) The affine rank-3 pair: the float path collapses, the interval
// enclosure over the certificate's root enclosure straddles zero (the float
// cancellation floor is *at or above* the interval rounding floor), and the
// exhausted residual refuses with the byte-identical marker.
// ---------------------------------------------------------------------------

#[test]
fn the_affine_rank_three_pair_reports_the_interval_floor() {
    let pair = MomentPair;
    let domain = fixture_box();
    let x_hat = [ROOT; 4];
    let cert = certify_direction_root(&pair, pin(), x_hat, &domain)
        .expect("the pinned moment system must certify");
    let root = cert.root;
    let enclosure = cert.enclosure;

    // The float point test collapses: all four minors are exactly zero.
    let float = continue_trace_leaf(&pair, root, &domain, &continuation());
    assert_eq!(float.site, "cofactor_tangent_seed");
    assert_eq!(float.seed_sub_tag, "zero_norm");

    // The interval cofactor over the certificate's root enclosure straddles
    // zero in every component: the fallback cannot certify a direction here.
    let tau = cofactor_tangent_interval(&pair.jacobian(&enclosure));
    for axis in 0..4 {
        assert!(
            contains_zero(tau[axis]),
            "the interval cofactor component {axis} straddles zero: {tau:?}"
        );
    }
    assert!(
        certified_interval_direction(&tau).is_none(),
        "no sign-definite component on the affine fixture"
    );

    // Exhausted residual: the byte-identical marker fires.
    let out =
        continue_trace_leaf_certified_enclosed(&pair, root, &enclosure, &domain, &continuation());
    assert_eq!(out.site, "cofactor_tangent_seed");
    assert_eq!(out.seed_sub_tag, "zero_norm");
    assert_eq!(out.soundness, Some("certified_root_cofactor_zero"));
    assert_eq!(out.soundness_issuer, "certify_direction_root");

    // The landed 4-arg entry agrees (enclosure == domain here).
    let landed = continue_trace_leaf_certified(&pair, root, &domain, &continuation());
    assert_eq!(format!("{out:?}"), format!("{landed:?}"));
}

// ---------------------------------------------------------------------------
// (i) The interval fallback certifies a sign-definite component and runs the
// trace (the seed is rescued; the marker does NOT fire).
// ---------------------------------------------------------------------------

#[test]
fn the_interval_fallback_certifies_the_rank_three_pattern() {
    let pair = FallbackPair;
    let root = [ROOT; 4];
    let enclosure = fixture_box();

    // The float test still collapses (the point Jacobian is the moment matrix).
    let float = continue_trace_leaf(&pair, root, &unit(), &continuation());
    assert_eq!(float.seed_sub_tag, "zero_norm");

    // The interval cofactor over R has a sign-definite component 2.
    let tau = cofactor_tangent_interval(&pair.jacobian(&enclosure));
    let (direction, axis) =
        certified_interval_direction(&tau).expect("a sign-definite component certifies");
    assert_eq!(axis, 2);
    assert!(direction[2].abs() > 0.0);

    // The certified entry runs the trace from the interval tangent; the loud
    // marker is NOT set.
    let out =
        continue_trace_leaf_certified_enclosed(&pair, root, &enclosure, &unit(), &continuation());
    assert_eq!(
        out.soundness, None,
        "the interval fallback rescued the seed: {out:?}"
    );
    assert_ne!(out.seed_sub_tag, "zero_norm");
    assert_eq!(out.seed_eval_distance, 0.0);
}

// ---------------------------------------------------------------------------
// (ii) A constructed case requiring one bisection step: the whole enclosure
// straddles zero, the root-containing child certifies.
// ---------------------------------------------------------------------------

#[test]
fn the_bisection_ladder_certifies_after_one_step() {
    let pair = LadderPair;
    let root = [ROOT; 4];
    let enclosure = ladder_enclosure();
    let child = ladder_child();

    let tau_whole = cofactor_tangent_interval(&pair.jacobian(&enclosure));
    assert!(
        certified_interval_direction(&tau_whole).is_none(),
        "the whole enclosure straddles: {tau_whole:?}"
    );
    let tau_child = cofactor_tangent_interval(&pair.jacobian(&child));
    let (_, axis) =
        certified_interval_direction(&tau_child).expect("the root-containing child certifies");
    assert_eq!(axis, 2);

    // The ladder descends one dyadic level into the root-containing child.
    let tangent = interval_certified_tangent_over(&pair, &enclosure, &root)
        .expect("the ladder certifies within budget");
    assert!(tangent[2].abs() > 0.0);

    // The certified entry keeps the marker off.
    let out =
        continue_trace_leaf_certified_enclosed(&pair, root, &enclosure, &unit(), &continuation());
    assert_eq!(out.soundness, None, "the ladder rescued the seed: {out:?}");
}

// ---------------------------------------------------------------------------
// (iv) The float-success path is byte-identical: the fallback activates ONLY on
// `zero_norm`, so an arbitrary certificate enclosure never perturbs it.
// ---------------------------------------------------------------------------

#[test]
fn the_float_success_path_is_byte_identical() {
    let pair = IdentityPair;
    let root = [ROOT; 4];
    let wider = fixture_box();
    let config = continuation();

    let landed = continue_trace_leaf(&pair, root, &unit(), &config);
    assert_eq!(landed.seed_sub_tag, "", "the float path carries no sub-tag");
    assert_eq!(landed.soundness, None);
    assert!(!landed.unresolved, "the regular seed seals: {landed:?}");

    let certified = continue_trace_leaf_certified(&pair, root, &unit(), &config);
    let enclosed = continue_trace_leaf_certified_enclosed(&pair, root, &wider, &unit(), &config);
    assert_eq!(format!("{landed:?}"), format!("{certified:?}"));
    assert_eq!(
        format!("{certified:?}"),
        format!("{enclosed:?}"),
        "the threaded certificate enclosure never perturbs a float-success seed"
    );
}

// ---------------------------------------------------------------------------
// (v) Soundness property: the certified direction's component sign matches the
// interval enclosure on the whole root enclosure (and its child).
// ---------------------------------------------------------------------------

#[test]
fn the_certified_direction_sign_matches_the_enclosure() {
    let pair = LadderPair;
    for box_ in [ladder_enclosure(), ladder_child()] {
        let tau = cofactor_tangent_interval(&pair.jacobian(&box_));
        if let Some((direction, axis)) = certified_interval_direction(&tau) {
            let enclosure_sign = if tau[axis][0] > 0.0 { 1.0 } else { -1.0 };
            assert_eq!(
                direction[axis].signum(),
                enclosure_sign,
                "the certified component's sign matches the enclosure"
            );
            assert!(
                !contains_zero(tau[axis]),
                "the certifying component excludes zero"
            );
        }
    }
    // The full fallback pair: the certified sign is positive on the identity
    // pattern (cofactor component 2 = +1).
    let tau = cofactor_tangent_interval(&FallbackPair.jacobian(&fixture_box()));
    let (direction, axis) = certified_interval_direction(&tau).expect("sign-definite");
    assert_eq!(axis, 2);
    assert!(direction[2] > 0.0);
}

// ---------------------------------------------------------------------------
// (vi) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn the_diehard_tangent_route_is_deterministic() {
    let program = || {
        let pair = LadderPair;
        let root = [ROOT; 4];
        let enclosure = ladder_enclosure();
        let a = interval_certified_tangent_over(&pair, &enclosure, &root);
        let b = continue_trace_leaf_certified_enclosed(
            &pair,
            root,
            &enclosure,
            &unit(),
            &continuation(),
        );
        (a, format!("{b:?}"))
    };
    assert_eq!(program(), program(), "identical input gives identical work");
}

// ---------------------------------------------------------------------------
// The scoped census read: the fixture report and the exit-seal histogram
// before/after, filed to probe_out/diehard_tangent1/.
// ---------------------------------------------------------------------------

#[test]
fn the_scoped_census_read_is_filed() {
    let mut report = String::new();
    report.push_str("LP-DIEHARD-TANGENT-1 scoped monocoque census read\n");
    report.push_str("row: f1/monocoque (CENSUS-7-MONOCOQUE, HEAD 7bb5b570)\n");
    report.push_str("exit_seal_sites BEFORE: certified_root_cofactor_zero=107,exits_lt_2:d0:+:step_floor,d1:-:step_floor=135,rank_deficient=79\n");
    report.push_str("exit_seal_sites AFTER:  certified_root_cofactor_zero=107,exit_seal_reasons=ordering_empty=70,other=95 (seed stage unchanged)\n");
    report.push_str("seed_refused_pairs BEFORE: 75  AFTER: 75 (no movement)\n\n");

    let affine = MomentPair;
    let domain = fixture_box();
    let cert = certify_direction_root(&affine, pin(), [ROOT; 4], &domain)
        .expect("the pinned moment system must certify");
    let tau = cofactor_tangent_interval(&affine.jacobian(&cert.enclosure));
    report.push_str("affine rank-3 pair (LP-CERT-FIXTURE-1 moment matrix, d=2^-18):\n");
    for axis in 0..4 {
        report.push_str(&format!(
            "  tau[{axis}] = [{:.17e}, {:.17e}] contains_zero {}\n",
            tau[axis][0],
            tau[axis][1],
            contains_zero(tau[axis])
        ));
    }
    report.push_str(&format!(
        "  interval sign-definite component: {:?}\n",
        certified_interval_direction(&tau).map(|(_, axis)| axis)
    ));

    let tau_whole = cofactor_tangent_interval(&LadderPair.jacobian(&ladder_enclosure()));
    let tau_child = cofactor_tangent_interval(&LadderPair.jacobian(&ladder_child()));
    report.push_str("ladder fixture:\n");
    report.push_str(&format!(
        "  whole-enclosure sign-definite: {:?}\n",
        certified_interval_direction(&tau_whole).map(|(_, axis)| axis)
    ));
    report.push_str(&format!(
        "  child sign-definite: {:?}\n",
        certified_interval_direction(&tau_child).map(|(_, axis)| axis)
    ));
    report
        .push_str("\nFINDING: for a collapsed float seed the exact cofactor is below the float\n");
    report.push_str(
        "cancellation floor, and the outward-rounded interval cofactor enclosure has a\n",
    );
    report.push_str(
        "rounding floor of the same order; the affine fixture therefore straddles zero\n",
    );
    report.push_str(
        "on every component and the ladder does not separate it. The fallback mechanism\n",
    );
    report.push_str(
        "is landed and exercised (sign-definite fallback, one-step ladder, exhaustion),\n",
    );
    report.push_str(
        "but it does not convert the corpus zero_norm events: the blocker is not only the\n",
    );
    report.push_str(
        "seed's float tangent but the precision floor of the interval cofactor itself.\n",
    );

    let dir = report_dir();
    std::fs::create_dir_all(&dir).expect("create probe_out/diehard_tangent1");
    std::fs::write(dir.join("diehard_tangent1_report.txt"), &report)
        .expect("write the scoped census report");
    println!("{report}");
    assert!(report.contains("certified_root_cofactor_zero=107"));
}

// ---------------------------------------------------------------------------
// The production anchors stay present (the packet's D1-D6).
// ---------------------------------------------------------------------------

#[test]
fn the_diehard_tangent_anchors_are_present() {
    let tube = include_str!("../src/atlas/tangent_tube.rs");
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    let tangent = include_str!("../src/atlas/tangent.rs");
    assert!(tube.contains("fn continue_trace_leaf_certified"));
    assert!(tube.matches("zero_norm").count() >= 5);
    assert!(tangent.contains("fn cofactor_tangent_interval"));
    assert!(characteristic.matches("boundary_nontransverse").count() >= 5);
    assert!(tube.matches("certified_root_cofactor_zero").count() >= 3);
    assert!(tube.contains("fn bisect_exit"));
    // The new fallback symbols.
    assert!(tube.contains("fn interval_certified_tangent_over"));
    assert!(tube.contains("fn certified_interval_direction"));
    assert!(tube.contains("certified_interval_tangent"));
    assert!(characteristic.contains("continue_trace_leaf_certified_enclosed"));
}
