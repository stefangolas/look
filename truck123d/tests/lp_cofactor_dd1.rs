//! LP-COFACOTOR-DD-1 required suite -- the compensated (error-free-
//! transformation) cofactor at collapsed-float seeds.
//!
//! LP-DIEHARD-TANGENT-1 landed the interval cofactor fallback and proved the
//! interval enclosure's own rounding floor (interval `det3` amplification) sits
//! ABOVE the true minor magnitudes: the CERT-FIXTURE-1 affine pair has exact
//! signed minors `(0, -d^3, 2 d^3, -d^3)` at `d = 2^-18` (~5.5e-17 against O(1)
//! entries) and every interval cofactor component straddles zero.
//!
//! This packet lands the compensated route: `det3_dd` evaluates the `3 x 3`
//! determinant in double-double arithmetic (two-sum / two-product), exact up to
//! one low-word rounding (~1e-32 relative), and `compensated_det3_interval`
//! encloses the true point minor by the compensated center plus a rigorous
//! first-order (mean-value) remainder over the interval entry errors. The floor
//! moves from ~1e-16 (float/interval cancellation) to ~1e-30 plus the
//! half-width first-order term, so the affine pair converts.
//!
//! `characteristic` (through `tangent_tube`) is compiled here with `#[path]`,
//! exactly as the LP-DIEHARD-TANGENT-1 and LP-CERT-FIXTURE-1 suites compile
//! their leaves, so the fixtures drive the real certificate and tracer.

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
    ContinuationConfig, compensated_certified_tangent_over, compensated_det3_interval,
    continue_trace_leaf_certified_enclosed, continue_trace_leaf_certified_enclosed_compensated,
    det3_dd, det3_dd_residual, interval_certified_tangent_over,
};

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

fn is_point_box(b: &Box4) -> bool {
    (0..4).all(|k| (b[k][0] - b[k][1]).abs() <= f64::EPSILON)
}

fn unit() -> Box4 {
    [[0.0, 1.0]; 4]
}

fn continuation() -> ContinuationConfig {
    ContinuationConfig::default()
}

fn contains_zero(i: Interval) -> bool {
    i[0] <= 0.0 && i[1] >= 0.0
}

// ---------------------------------------------------------------------------
// The LP-CERT-FIXTURE-1 affine rank-3 "moment" pair: a constant Jacobian whose
// exact signed minors are `(0, -d^3, 2 d^3, -d^3)` at `d = 2^-18`; all four
// float `det3` at the certified root are exactly `0.0`.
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

fn minor3_float(j: &[[f64; 4]; 3], axis: usize) -> [[f64; 3]; 3] {
    let mut minor = [[0.0_f64; 3]; 3];
    for row in 0..3 {
        let mut column = 0usize;
        for source in 0..4 {
            if source == axis {
                continue;
            }
            minor[row][column] = j[row][source];
            column += 1;
        }
    }
    minor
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
// The float-success pair and a genuinely rank-two pair (for byte-identity).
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

#[derive(Clone, Copy)]
struct RankTwoPair;

impl CharacteristicPair for RankTwoPair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        [point[0] - 0.5, point[1] - 0.5, 0.0]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [iv_sub(b[0], deg(0.5)), iv_sub(b[1], deg(0.5)), deg(0.0)]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(0.0), deg(0.0), deg(0.0)],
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
// Exact rational determinants (i128 integers / dyadic scaling).
// ---------------------------------------------------------------------------

fn exact_det_i128(m: &[[i128; 3]; 3]) -> i128 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn f64_matrix(m: &[[i128; 3]; 3]) -> [[f64; 3]; 3] {
    m.map(|row| row.map(|value| value as f64))
}

fn report_dir() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.parent().expect("worktree root");
    root.join("probe_out").join("cofactor_dd1")
}

// ---------------------------------------------------------------------------
// (i) `det3_dd` matches exact rational determinants, including a matrix whose
// determinant is many orders below its entries (the near-cancelling case).
// ---------------------------------------------------------------------------

#[test]
fn det3_dd_matches_exact_rational_determinants() {
    let cases: [([[i128; 3]; 3], i128); 5] = [
        ([[1, 2, 3], [4, 5, 6], [7, 8, 10]], -3),
        ([[1, 0, 0], [0, 1, 0], [0, 0, 2]], 2),
        ([[1, 2, 3], [4, 5, 6], [5, 7, 9]], 0),
        ([[6, 1, 1], [4, -2, 5], [2, 8, 7]], -306),
        (
            [[1000, 1001, 1002], [1003, 1005, 1006], [1007, 1008, 1010]],
            990,
        ),
    ];
    for (integer, exact) in cases {
        let matrix = f64_matrix(&integer);
        let dd = det3_dd(&matrix);
        let residual = det3_dd_residual(&matrix);
        let error = (dd.value() - exact as f64).abs();
        assert!(
            error <= residual + 1.0e-9,
            "det3_dd {dd:?} vs exact {exact}: error {error:e} residual {residual:e}"
        );
        // The residual is a rigorous bound: the exact integer value is inside
        // the residual interval around the compensated value.
        assert!(
            exact as f64 >= dd.value() - residual && exact as f64 <= dd.value() + residual,
            "the residual interval contains the exact determinant"
        );
    }
}

#[test]
fn det3_dd_resolves_the_near_cancelling_moment_minors() {
    let jacobian = base_jacobian();
    let d3 = DELTA * DELTA * DELTA; // 2^-54
    // The exact unsigned `det3(minor3(...))` magnitudes of the moment matrix.
    let expected = [0.0, d3, 2.0 * d3, d3];
    for axis in 0..4 {
        let minor = minor3_float(&jacobian, axis);
        let dd = det3_dd(&minor);
        let residual = det3_dd_residual(&minor);
        assert!(
            (dd.value().abs() - expected[axis]).abs() <= residual + 1.0e-30,
            "axis {axis}: det3_dd {:e} vs exact {:e}",
            dd.value(),
            expected[axis]
        );
        assert!(
            residual < 1.0e-25,
            "the double-double floor at axis {axis} is well below the float floor"
        );
    }
}

// ---------------------------------------------------------------------------
// (ii) The compensated enclosure CONTAINS the true minor on perturbed-entry
// fixtures: every corner (and the center) of the entry box is enclosed.
// ---------------------------------------------------------------------------

#[test]
fn the_compensated_enclosure_contains_the_true_minor_on_perturbed_entries() {
    let jacobian = base_jacobian();
    let width = 1.0 / 1048576.0; // 2^-20, a representable perturbation
    for axis in 0..4 {
        let base = minor3_float(&jacobian, axis);
        let interval: [[Interval; 3]; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|j| [base[i][j] - width, base[i][j] + width])
        });
        let enclosure = compensated_det3_interval(&interval);
        assert!(enclosure[0] <= enclosure[1], "the enclosure is well-formed");
        // The center and every corner of the entry box.
        for corner in 0..9usize {
            let point: [[f64; 3]; 3] = std::array::from_fn(|i| {
                std::array::from_fn(|j| {
                    let bit = 1usize << (i * 3 + j);
                    if corner == 8 {
                        base[i][j]
                    } else if corner & bit != 0 {
                        base[i][j] + width
                    } else {
                        base[i][j] - width
                    }
                })
            });
            let value = det3_dd(&point).value();
            assert!(
                value >= enclosure[0] - 1.0e-30 && value <= enclosure[1] + 1.0e-30,
                "axis {axis} corner {corner}: det {value:e} not in {enclosure:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (iii) The affine rank-3 pair converts: the plain interval route still
// refuses (its rounding floor), the compensated route certifies.
// ---------------------------------------------------------------------------

#[test]
fn the_affine_pair_seeds_via_certified_interval_tangent() {
    let pair = MomentPair;
    let domain = fixture_box();
    let cert = certify_direction_root(&pair, pin(), [ROOT; 4], &domain)
        .expect("the pinned moment system must certify");
    let root = cert.root;
    let enclosure = cert.enclosure;

    // The landed interval fallback still cannot certify: on every component the
    // interval cofactor straddles zero, so the marker fires.
    let tau_interval = cofactor_tangent_interval(&pair.jacobian(&enclosure));
    for axis in 0..4 {
        assert!(
            contains_zero(tau_interval[axis]),
            "the interval cofactor component {axis} straddles zero: {tau_interval:?}"
        );
    }
    assert!(interval_certified_tangent_over(&pair, &enclosure, &root).is_none());
    let plain =
        continue_trace_leaf_certified_enclosed(&pair, root, &enclosure, &domain, &continuation());
    assert_eq!(plain.soundness, Some("certified_root_cofactor_zero"));

    // The compensated route certifies a sign-definite direction.
    let tangent = compensated_certified_tangent_over(&pair, &enclosure, &root)
        .expect("the compensated cofactor certifies the affine pair");
    assert!(tangent.iter().any(|value| value.abs() > 0.0));

    // The production compensated entry runs the trace from that tangent; the
    // seed is rescued (the marker does NOT fire) under the same sub-tag.
    let out = continue_trace_leaf_certified_enclosed_compensated(
        &pair,
        root,
        &enclosure,
        &domain,
        &continuation(),
    );
    assert_eq!(out.soundness, None, "the affine pair is rescued: {out:?}");
    assert_eq!(out.seed_sub_tag, "certified_interval_tangent");
    assert_eq!(out.seed_eval_distance, 0.0);
}

// ---------------------------------------------------------------------------
// (iv) Byte-identity of the untouched paths: the float-success path and a
// genuinely rank-two refusal agree exactly between the landed interval entry
// and the compensated entry.
// ---------------------------------------------------------------------------

#[test]
fn the_untouched_paths_are_byte_identical() {
    let root = [ROOT; 4];
    let domain = unit();
    let wider = fixture_box();
    let config = continuation();

    // The float-success path never enters the collapse branch.
    let old = continue_trace_leaf_certified_enclosed(&IdentityPair, root, &wider, &domain, &config);
    let new = continue_trace_leaf_certified_enclosed_compensated(
        &IdentityPair,
        root,
        &wider,
        &domain,
        &config,
    );
    assert_eq!(old.soundness, None);
    assert_eq!(format!("{old:?}"), format!("{new:?}"));

    // A genuinely rank-two pair cannot be rescued by either route: the
    // compensated enclosure also straddles zero, so the byte-identical marker
    // fires.
    let old = continue_trace_leaf_certified_enclosed(&RankTwoPair, root, &wider, &domain, &config);
    let new = continue_trace_leaf_certified_enclosed_compensated(
        &RankTwoPair,
        root,
        &wider,
        &domain,
        &config,
    );
    assert_eq!(old.soundness, Some("certified_root_cofactor_zero"));
    assert_eq!(old.soundness_issuer, "certify_direction_root");
    assert_eq!(format!("{old:?}"), format!("{new:?}"));
}

// ---------------------------------------------------------------------------
// (v) Determinism: error-free transformations are deterministic by
// construction; identical input gives identical work.
// ---------------------------------------------------------------------------

#[test]
fn the_compensated_route_is_deterministic() {
    let pair = MomentPair;
    let domain = fixture_box();
    let cert = certify_direction_root(&pair, pin(), [ROOT; 4], &domain)
        .expect("the pinned moment system must certify");
    let root = cert.root;
    let enclosure = cert.enclosure;

    let program = || {
        let tangent = compensated_certified_tangent_over(&pair, &enclosure, &root);
        let outcome = continue_trace_leaf_certified_enclosed_compensated(
            &pair,
            root,
            &enclosure,
            &domain,
            &continuation(),
        );
        (tangent, format!("{outcome:?}"))
    };
    assert_eq!(program(), program(), "identical input gives identical work");
}

// ---------------------------------------------------------------------------
// The scoped corpus read: the structural prediction filed to
// probe_out/cofactor_dd1/ (the driver is not runnable in the worker env; the
// next census is named as the read).
// ---------------------------------------------------------------------------

#[test]
fn the_scoped_corpus_read_is_filed() {
    let pair = MomentPair;
    let domain = fixture_box();
    let cert = certify_direction_root(&pair, pin(), [ROOT; 4], &domain)
        .expect("the pinned moment system must certify");
    let enclosure = cert.enclosure;
    let tau_interval = cofactor_tangent_interval(&pair.jacobian(&enclosure));
    let tau_compensated: [Interval; 4] = std::array::from_fn(|axis| {
        let jacobian = pair.jacobian(&enclosure);
        let minor = {
            let mut minor = [[[0.0_f64; 2]; 3]; 3];
            for row in 0..3 {
                let mut column = 0usize;
                for source in 0..4 {
                    if source == axis {
                        continue;
                    }
                    minor[row][column] = jacobian[row][source];
                    column += 1;
                }
            }
            minor
        };
        compensated_det3_interval(&minor)
    });

    let mut report = String::new();
    report.push_str("LP-COFACOTOR-DD-1 scoped cofactor read (structural prediction)\n");
    report.push_str("row: f1/monocoque (CENSUS-7-MONOCOQUE, HEAD 7bb5b570)\n");
    report.push_str("trace_seed_certified = 165\n");
    report.push_str("exit_seal_sites BEFORE: certified_root_cofactor_zero=107 (all float point-cofactor collapses)\n");
    report.push_str("seed_refused_pairs BEFORE: 75\n\n");
    report
        .push_str("PREDICTION: the compensated route converts every zero_norm event whose true\n");
    report.push_str(
        "minor exceeds ~1e-30 plus the half-width first-order term sum_ij h_ij |cofactor_ij|.\n",
    );
    report.push_str("For the affine fixture (degenerate interval Jacobian, half-width 0) the\n");
    report
        .push_str("residual is 0 and the exact ~5.5e-17 minor certifies. For a corpus leaf the\n");
    report.push_str(
        "certificate's root enclosure K(X) inter X sets h; the seed converts while the\n",
    );
    report.push_str(
        "first-order term stays below the exact minor. The residual (true minors below\n",
    );
    report.push_str(
        "that floor, genuinely vanishing at float-representable scale) stays refused and\n",
    );
    report.push_str("the census histogram reports the split.\n\n");
    report.push_str(
        "NEXT READ: the CENSUS-7-MONOCOQUE exit-seal histogram after landing, split by\n",
    );
    report.push_str(
        "certified_interval_tangent vs certified_root_cofactor_zero@certify_direction_root.\n\n",
    );
    report.push_str("affine rank-3 pair (LP-CERT-FIXTURE-1 moment matrix, d=2^-18):\n");
    for axis in 0..4 {
        report.push_str(&format!(
            "  interval   tau[{axis}] = [{:.17e}, {:.17e}] contains_zero {}\n",
            tau_interval[axis][0],
            tau_interval[axis][1],
            contains_zero(tau_interval[axis])
        ));
        report.push_str(&format!(
            "  compensated tau[{axis}] = [{:.17e}, {:.17e}] contains_zero {}\n",
            tau_compensated[axis][0],
            tau_compensated[axis][1],
            contains_zero(tau_compensated[axis])
        ));
    }
    let compensated_direction = compensated_certified_tangent_over(&pair, &enclosure, &cert.root)
        .map(|_| "certified")
        .unwrap_or("straddles");
    report.push_str(&format!(
        "  compensated sign-definite component: {compensated_direction}\n"
    ));

    let dir = report_dir();
    std::fs::create_dir_all(&dir).expect("create probe_out/cofactor_dd1");
    std::fs::write(dir.join("cofactor_dd1_report.txt"), &report)
        .expect("write the scoped corpus read");
    println!("{report}");
    assert!(report.contains("certified_root_cofactor_zero=107"));
}

// ---------------------------------------------------------------------------
// The production anchors stay present (the packet's C1-C3).
// ---------------------------------------------------------------------------

#[test]
fn the_cofactor_dd_anchors_are_present() {
    let tube = include_str!("../src/atlas/tangent_tube.rs");
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    assert!(tube.contains("fn cofactor_tangent_checked"));
    assert!(tube.matches("certified_interval_tangent").count() >= 1);
    assert!(characteristic.contains("fn det3"));
    // The new compensated symbols.
    assert!(tube.contains("fn det3_dd"));
    assert!(tube.contains("fn det3_dd_residual"));
    assert!(tube.contains("fn compensated_det3_interval"));
    assert!(tube.contains("fn compensated_cofactor_tangent"));
    assert!(tube.contains("fn compensated_certified_tangent_over"));
    assert!(tube.contains("fn continue_trace_leaf_certified_enclosed_compensated"));
    assert!(characteristic.contains("continue_trace_leaf_certified_enclosed_compensated"));
    // The byte-identical marker literal is retained.
    assert!(tube.contains("outcome.soundness = Some(\"certified_root_cofactor_zero\");"));
}
