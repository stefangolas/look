//! LP-CERT-FIXTURE-1 required suite -- the certified-root contradiction.
//!
//! CENSUS-7-MONOCOQUE reports `trace_seed_certified = 165` and
//! `exit_seal_sites = certified_root_cofactor_zero=107, ...`. The static audit
//! established:
//!
//! * **(a) Issuer.** Every leaf-trace seed is certified by
//!   `characteristic::certify_direction_root`, whose `krawczyk_certifies`
//!   checks strict componentwise containment `K(X) subset int(X)` only.
//! * **(b) The zero test.** `tangent_tube::cofactor_tangent_checked` ->
//!   `point_jacobian` extracts the componentwise midpoints of the interval
//!   Jacobian and evaluates four float `det3(minor3(...))`. `zero_norm` means
//!   all four float determinants are exactly `0.0` AT the certified root. It is
//!   neither an interval containment nor an exact-arithmetic zero test.
//!
//! This packet settles the theorem: strict Krawczyk inclusion implies every
//! matrix in the interval Jacobian is nonsingular (Neumaier 1990; Rump 1983;
//! exercised in `docs/ADMISSION_WITNESS_REDUCTION_THEORY.md`, Corollary 3.1),
//! so the d-pinned `4 x 4` `[DF; d^T]` is regular and `rank DF = 3` at the
//! certified root: the exact cofactor `tau*(DF)` is nonzero. `zero_norm` is the
//! float test collapsing a genuinely nonzero minor below the cancellation floor
//! -- a precision event, not a certificate contradiction and not a proven
//! tangency. Hence outcome **(i)**: relabel + correct the docs, no decision
//! changes.
//!
//! `characteristic` (through `tangent_tube`) is compiled here directly with
//! `#[path]`, exactly as the LP-TRACE-EXIT-2/3/4 and LP-SLAB-CHAIN-1 suites
//! compile their leaves, so the fixture drives the real certificate and tracer.
//! `tangent.rs` is carried alongside to call the production interval cofactor
//! enclosure `cofactor_tangent_interval` (tangent.rs:161).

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

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient for
    /// the symbols the contract leaf pulls in.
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

use std::collections::BTreeMap;
use std::path::PathBuf;

use atlas::characteristic::{
    Box4, CharacteristicPair, Point4, cert_fixture_artifacts, certify_direction_root,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::tangent::cofactor_tangent_interval;
use atlas::tangent_tube::{
    CERTIFIED_ROOT_ISSUER, ContinuationConfig, continue_trace_leaf_certified, point_cofactor_minors,
};

// ---------------------------------------------------------------------------
// The fixture pair: an affine pair whose Jacobian is the constant "moment"
// matrix `J*` built from `delta = 2^-18`:
//
//     [ 1       1          1              1          ]
//     [ 1     1+delta    1+2delta       1+3delta      ]
//     [ 1    1+2delta  1+4delta+delta^2  1+6delta+2d^2 ]
//
// `J*` is EXACTLY rank three (its signed minors are `0, -delta^3, 2 delta^3,
// -delta^3`), but every float `det3(minor3(...))` over its entries cancels to
// exactly `0.0`. `F(x) = J* (x - r)` with `r = (0.5, 0.5, 0.5, 0.5)`, so the
// pinned root is `r` for the pin `d = (0, 1, 0, 1)` (`d . n != 0`, `n` the
// exact null cofactor). This is the smallest honest reproduction of the corpus
// event: same matrix, exact rank three, float minors zero.
// ---------------------------------------------------------------------------

const DELTA: f64 = 1.0 / 262144.0; // 2^-18
const ROOT: f64 = 0.5;
const SCALE: f64 = 68719476736.0; // 2^36
const SCALE_POW: i32 = 108; // (2^36)^3 = 2^108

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

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers (mirrors of the leaf's private operators).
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

// ---------------------------------------------------------------------------
// Exact integer minors of `J*`: scale every entry by `2^36`, so the `3 x 3`
// determinant lands on an integer scaled by `2^108`. The exact unsigned minors
// are `(0, 2^54, 2^55, 2^54)` -- nonzero in exact arithmetic.
// ---------------------------------------------------------------------------

fn scaled_base() -> [[i128; 4]; 3] {
    let j = base_jacobian();
    std::array::from_fn(|i| std::array::from_fn(|k| (j[i][k] * SCALE) as i128))
}

fn scaled_minor(axis: usize) -> i128 {
    let j = scaled_base();
    let mut m = [[0i128; 3]; 3];
    for row in 0..3 {
        let mut c = 0usize;
        for source in 0..4 {
            if source == axis {
                continue;
            }
            m[row][c] = j[row][source];
            c += 1;
        }
    }
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

// ---------------------------------------------------------------------------
// The one reproduced event, shared by the tests. Building it twice must give
// the identical event (determinism).
// ---------------------------------------------------------------------------

struct Fixture {
    report: String,
    point_minors: [f64; 4],
    tau_interval: [Interval; 4],
    soundness: Option<&'static str>,
    issuer: &'static str,
    site: String,
    certified: bool,
    exact_scaled: [i128; 4],
}

fn build_fixture() -> Fixture {
    let pair = MomentPair;
    let domain = fixture_box();
    let d = pin();
    let x_hat = [ROOT; 4];

    let cert = certify_direction_root(&pair, d, x_hat, &domain)
        .expect("the pinned moment system must certify");
    let artifacts = cert_fixture_artifacts(&pair, d, x_hat, &domain);
    assert!(artifacts.certified, "strict containment holds");
    assert_eq!(cert.root, artifacts.root, "same certified root");

    let point_minors = point_cofactor_minors(&pair, cert.root);
    let jacobian3 = pair.jacobian(&artifacts.enclosure);
    let tau_interval = cofactor_tangent_interval(&jacobian3);

    let outcome =
        continue_trace_leaf_certified(&pair, cert.root, &domain, &ContinuationConfig::default());
    let site = match outcome.soundness {
        Some(marker) if !outcome.soundness_issuer.is_empty() => {
            format!("{marker}@{}", outcome.soundness_issuer)
        }
        Some(marker) => marker.to_string(),
        None => String::new(),
    };

    let exact_scaled = std::array::from_fn(scaled_minor);

    // A small per-issuer tally: the event carries exactly one issuing function.
    let mut per_issuer: BTreeMap<&'static str, usize> = BTreeMap::new();
    if outcome.soundness.is_some() {
        *per_issuer.entry(outcome.soundness_issuer).or_default() += 1;
    }

    let report = render_report(
        &artifacts,
        &cert.root,
        &point_minors,
        &tau_interval,
        &exact_scaled,
        outcome.soundness,
        outcome.soundness_issuer,
        &per_issuer,
    );
    Fixture {
        report,
        point_minors,
        tau_interval,
        soundness: outcome.soundness,
        issuer: outcome.soundness_issuer,
        site,
        certified: artifacts.certified,
        exact_scaled,
    }
}

fn render_report(
    artifacts: &atlas::characteristic::CertFixtureArtifacts,
    root: &Point4,
    point_minors: &[f64; 4],
    tau_interval: &[Interval; 4],
    exact_scaled: &[i128; 4],
    soundness: Option<&'static str>,
    issuer: &'static str,
    per_issuer: &BTreeMap<&'static str, usize>,
) -> String {
    let mut out = String::new();
    out.push_str("LP-CERT-FIXTURE-1 certified_root_cofactor_zero event\n");
    out.push_str("(1) certification box X (per axis [lo, hi]):\n");
    for axis in 0..4 {
        out.push_str(&format!(
            "    axis {axis}: [{:.17e}, {:.17e}] width {:.3e}\n",
            artifacts.domain[axis][0],
            artifacts.domain[axis][1],
            artifacts.domain[axis][1] - artifacts.domain[axis][0]
        ));
    }
    out.push_str(&format!("    certified = {}\n", artifacts.certified));
    out.push_str(&format!(
        "    certified root = [{:.17e}, {:.17e}, {:.17e}, {:.17e}]\n",
        root[0], root[1], root[2], root[3]
    ));
    out.push_str("(2) interval Jacobian S'(X) = [DF(X); d^T] (16 entries, width):\n");
    for row in 0..4 {
        for col in 0..4 {
            let cell = artifacts.interval_jacobian[row][col];
            out.push_str(&format!(
                "    S'[{row}][{col}] = [{:.17e}, {:.17e}] width {:.3e}\n",
                cell[0],
                cell[1],
                cell[1] - cell[0]
            ));
        }
    }
    out.push_str("(3) preconditioner C and midpoint condition surrogate:\n");
    out.push_str(&format!(
        "    det(midpoint S'(X)) = {:.17e}\n",
        artifacts.midpoint_det
    ));
    for row in 0..4 {
        out.push_str(&format!(
            "    C[{row}] = [{:.17e}, {:.17e}, {:.17e}, {:.17e}]\n",
            artifacts.preconditioner[row][0],
            artifacts.preconditioner[row][1],
            artifacts.preconditioner[row][2],
            artifacts.preconditioner[row][3]
        ));
    }
    out.push_str("(4) Krawczyk image K(X) and per-axis margins:\n");
    for axis in 0..4 {
        let image = artifacts.image[axis];
        out.push_str(&format!(
            "    K[{axis}] = [{:.17e}, {:.17e}] margin {:.3e}\n",
            image[0], image[1], artifacts.margins[axis]
        ));
    }
    out.push_str("(5) point cofactor (four float 3x3 minors at the certified root):\n");
    for axis in 0..4 {
        out.push_str(&format!(
            "    det3(minor3(J*, {axis})) = {:.17e}\n",
            point_minors[axis]
        ));
    }
    out.push_str("    exact scaled minors (det * 2^108): ");
    out.push_str(&format!("{exact_scaled:?}\n"));
    out.push_str("(6) interval cofactor enclosure over the root enclosure:\n");
    for axis in 0..4 {
        let cell = tau_interval[axis];
        out.push_str(&format!(
            "    tau[{axis}] = [{:.17e}, {:.17e}] width {:.3e} contains_zero {}\n",
            cell[0],
            cell[1],
            cell[1] - cell[0],
            cell[0] <= 0.0 && cell[1] >= 0.0
        ));
    }
    out.push_str(&format!("issuer: {issuer}\n"));
    out.push_str(&format!("soundness: {soundness:?}\n"));
    out.push_str("per-issuer event count: ");
    out.push_str(&format!("{per_issuer:?}\n"));
    out
}

fn report_path() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.parent().expect("worktree root");
    root.join("probe_out").join("cert_fixture1")
}

// ---------------------------------------------------------------------------
// (i) The six-artifact fixture: the certificate holds, the interval Jacobian
// and image carry strict margins, and the ARTIFACTS all render.
// ---------------------------------------------------------------------------

#[test]
fn the_six_artifact_fixture_reproduces_the_event() {
    let f = build_fixture();
    assert!(f.certified, "the pinned moment system certifies");
    assert_eq!(
        f.soundness,
        Some("certified_root_cofactor_zero"),
        "the event fires with the byte-identical marker"
    );
    for artifact in [
        "certification box X",
        "interval Jacobian S'(X)",
        "preconditioner C",
        "Krawczyk image K(X)",
        "point cofactor",
        "interval cofactor enclosure",
    ] {
        assert!(
            f.report.contains(artifact),
            "the fixture prints the `{artifact}` artifact"
        );
    }
    // Write the artifacts to probe_out/cert_fixture1/ (write-allowed).
    let dir = report_path();
    std::fs::create_dir_all(&dir).expect("create probe_out/cert_fixture1");
    std::fs::write(dir.join("cert_fixture1_report.txt"), &f.report)
        .expect("write the fixture report");
    println!("{report}", report = f.report);
}

// ---------------------------------------------------------------------------
// (ii) The issuer tag renders per event (and the per-function tally counts it).
// ---------------------------------------------------------------------------

#[test]
fn the_issuer_tag_renders_per_event() {
    let f = build_fixture();
    assert_eq!(f.issuer, CERTIFIED_ROOT_ISSUER);
    assert_eq!(f.issuer, "certify_direction_root");
    assert_eq!(
        f.site, "certified_root_cofactor_zero@certify_direction_root",
        "the census site carries the issuer tag"
    );
    assert!(
        f.report
            .contains("per-issuer event count: {certify_direction_root: 1}")
            || f.report.contains("\"certify_direction_root\": 1"),
        "the per-issuer tally counts one event: {}",
        f.report
    );

    // The production render seam is source-pinned (characteristic.rs).
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    assert!(
        characteristic.contains("format!(\"{marker}@{}\", traced.soundness_issuer)"),
        "the production site renders the issuer tag per event"
    );
}

// ---------------------------------------------------------------------------
// (iii) The interval-vs-point cofactor comparison: the point test collapses to
// exact zeros, the honest interval enclosure straddles zero (precision floor),
// and the EXACT minors are nonzero -- the relation outcome (i) names.
// ---------------------------------------------------------------------------

#[test]
fn interval_vs_point_cofactor_relation() {
    let f = build_fixture();

    // The point test is a float-exact-zero test: all four minors are `0.0`.
    assert_eq!(
        f.point_minors, [0.0; 4],
        "every float minor collapsed to exactly zero"
    );

    // The exact minors (integer scaled) are nonzero: rank is exactly three.
    assert_eq!(f.exact_scaled[0], 0);
    assert_eq!(f.exact_scaled[1], 1i128 << 54);
    assert_eq!(f.exact_scaled[2], 1i128 << 55);
    assert_eq!(f.exact_scaled[3], 1i128 << 54);
    let exact_one = f.exact_scaled[1] as f64 / 2.0_f64.powi(SCALE_POW);
    assert!(exact_one > 0.0, "the exact minor is nonzero: {exact_one:e}");

    // The interval enclosure over the root enclosure has nonzero width and
    // straddles zero: it is a containment, never an exact-zero claim, and the
    // precision floor cannot separate zero from `delta^3`.
    for axis in 0..4 {
        assert!(
            f.tau_interval[axis][1] > f.tau_interval[axis][0],
            "the interval cofactor has nonzero width on axis {axis}"
        );
        assert!(
            f.tau_interval[axis][0] <= 0.0 && f.tau_interval[axis][1] >= 0.0,
            "the interval cofactor cannot separate zero from the exact minor on axis {axis}"
        );
    }

    // The certificate proves the exact rank is three; the float test does not.
    assert!(
        f.report.contains("contains_zero"),
        "the comparison is reported"
    );
}

// ---------------------------------------------------------------------------
// (iv) Determinism: identical input gives the identical event and report.
// ---------------------------------------------------------------------------

#[test]
fn the_fixture_event_is_deterministic() {
    let a = build_fixture();
    let b = build_fixture();
    assert_eq!(a.report, b.report, "identical reports");
    assert_eq!(a.point_minors, b.point_minors);
    assert_eq!(a.tau_interval, b.tau_interval);
    assert_eq!(a.soundness, b.soundness);
    assert_eq!(a.issuer, b.issuer);
    assert_eq!(a.site, b.site);
    assert_eq!(a.exact_scaled, b.exact_scaled);
}

// ---------------------------------------------------------------------------
// (v) The doc-comment corrections are pinned: the corrected sentences are
// present, the wrong ones absent.
// ---------------------------------------------------------------------------

#[test]
fn the_doc_corrections_are_pinned() {
    let tube = include_str!("../src/atlas/tangent_tube.rs");
    let characteristic = include_str!("../src/atlas/characteristic.rs");

    // Corrected text present.
    for present in [
        "float-precision event, NOT a proof of rank at most two",
        "Neumaier 1990; Rump 1983",
        "the certificate DOES prove `rank DF = 3`",
        "the float test (four `det3`",
        "soundness_issuer",
    ] {
        assert!(
            tube.contains(present),
            "the corrected tangent_tube sentence `{present}` must be present"
        );
    }
    for present in [
        "regularity corollary of the",
        "proves `rank DF = 3`",
        "collapsing a genuinely nonzero minor to exactly 0.0",
    ] {
        assert!(
            characteristic.contains(present),
            "the corrected characteristic sentence `{present}` must be present"
        );
    }

    // Wrong text absent.
    for absent in [
        "genuine geometry degeneracy, not a numerical one",
        "rank of the PINNED system, not `rank DF = 3`",
        "SLAB TRACER's regular-tangent assumption fails",
    ] {
        assert!(
            !tube.contains(absent),
            "the wrong tangent_tube wording `{absent}` must be gone"
        );
    }
    assert!(
        !characteristic.contains("it is a lying certificate (a soundness event)"),
        "the wrong 'lying certificate' wording must be gone"
    );

    // The marker VALUE string is byte-identical and the sub-tag VALUES are
    // unchanged (outcome (i) relabels the docs, not the machine slug).
    assert!(
        tube.contains("outcome.soundness = Some(\"certified_root_cofactor_zero\");"),
        "the marker assignment stays byte-identical"
    );
    assert!(
        tube.contains("zero_norm"),
        "the sub-tag slug stays unchanged"
    );
    assert!(
        characteristic.contains("traced.soundness_issuer"),
        "the door site consumes the issuer tag"
    );
}

// ---------------------------------------------------------------------------
// The production anchors stay present (the packet's A1-A5).
// ---------------------------------------------------------------------------

#[test]
fn the_certification_anchors_are_present() {
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    let tube = include_str!("../src/atlas/tangent_tube.rs");
    assert!(characteristic.contains("fn certify_direction_root"));
    assert!(characteristic.contains("fn krawczyk_certifies"));
    assert!(tube.contains("fn cofactor_tangent_checked"));
    assert!(tube.contains("fn point_jacobian"));
    assert!(tube.matches("certified_root_cofactor_zero").count() >= 2);
}
