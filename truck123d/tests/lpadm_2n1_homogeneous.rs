//! LP-ADM-2N1-HOMOGENEOUS-NETS required suite — the exact homogeneous pair
//! polynomial (primitive A), its derivative nets (primitive B), the cofactor
//! tangent (primitive C), and the corrected section 6 early exit.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `coefficient_tensor_matches_direct_homogeneous_evaluation` — the
//!     coefficient tensor reproduces the direct evaluation of
//!     `F = N_p W_q - N_q W_p` on sampled points (Theorem 2.2's zero-set claim,
//!     tested numerically), and a bicubic pair carries the `256`-coefficient
//!     multidegree `(3, 3, 3, 3)`.
//! (b) `derivative_nets_contain_the_point_derivatives_and_the_centered_form_is_valid`
//!     — the first- and second-partial nets reproduce the point derivatives on
//!     sampled points and the section 3.3 centered-form intersection is a valid
//!     enclosure.
//! (c) `cofactor_tangent_annihilates_the_jacobian_and_reports_rank_two` — the
//!     cofactor tangent satisfies `J tau* = 0` on sampled Jacobians and vanishes
//!     exactly on a constructed rank-2 case.
//! (d) `corrected_early_exit_does_not_prune_the_counterexamples` and
//!     `corrected_early_exit_prunes_a_genuinely_loop_free_pair` — the same-side
//!     bump pair and the orientation-flip pair do NOT prune; the loop-free
//!     anti-separated plane pair DOES prune.
//! (e) `homogeneous_nets_and_early_exit_are_deterministic` — identical input
//!     gives identical nets, signs, and certificates.
//!
//! The two new leaves are compiled with `#[path]` and re-exported under an
//! `atlas` module exactly as the LP-ADM-2B/2C/2H/2I/2J/2K/2L/2M suites do. The
//! real `refusal.rs` re-exports a `bd_bridge` type this suite does not compile,
//! so the frozen vocabulary is stood in minimally.

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/homogeneous.rs"]
pub mod atlas_homogeneous;

#[path = "../src/atlas/tangent.rs"]
pub mod atlas_tangent;

mod atlas {
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_homogeneous as homogeneous;
    pub use crate::atlas_tangent as tangent;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the contract leaf pulls in.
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

use truck_certified::construct::patches::{PatchParent, TensorBernsteinPatch};
use truck_certified::kernel::patch::IBox2;

use atlas::homogeneous::{
    EarlyExit, HomogeneousPair, RationalPatch, ScalarNet, VectorNet, early_exit,
};
use atlas::tangent::{
    CofactorTangent, apply_point_jacobian, cofactor_tangent_interval, cofactor_tangent_point,
    jacobian_interval, jacobian_point,
};

// ---------------------------------------------------------------------------
// Net fixtures.
// ---------------------------------------------------------------------------

fn scalar_net(degree: (usize, usize), f: impl Fn(usize, usize) -> f64) -> ScalarNet {
    let mut coeffs = Vec::new();
    for i in 0..=degree.0 {
        for j in 0..=degree.1 {
            coeffs.push(f(i, j));
        }
    }
    ScalarNet::try_new(degree, coeffs).expect("a well-formed scalar net")
}

fn vector_net(degree: (usize, usize), f: impl Fn(usize, usize) -> [f64; 3]) -> VectorNet {
    let mut coeffs = Vec::new();
    for i in 0..=degree.0 {
        for j in 0..=degree.1 {
            coeffs.push(f(i, j));
        }
    }
    VectorNet::try_new(degree, coeffs).expect("a well-formed vector net")
}

fn unit_weights(degree: (usize, usize)) -> ScalarNet {
    scalar_net(degree, |_, _| 1.0)
}

/// The Bernstein coefficients of `u` on degree `n`.
fn coordinate(n: usize, i: usize) -> f64 {
    i as f64 / n as f64
}

/// The Bernstein coefficients of `u^2` on degree 2.
fn square2(i: usize) -> f64 {
    if i == 2 { 1.0 } else { 0.0 }
}

/// `P_p = (u, v, eps (c - u^2 - v^2))`: the same-side bump pair's source, whose
/// outward normal is `(2 eps u, 2 eps v, 1)`.
fn bump_patch(eps: f64, c: f64) -> RationalPatch {
    let degree = (2, 2);
    let numerator = vector_net(degree, |i, j| {
        [
            coordinate(2, i),
            coordinate(2, j),
            eps * (c - square2(i) - square2(j)),
        ]
    });
    RationalPatch::try_new(numerator, unit_weights(degree)).expect("an admitted bump patch")
}

/// `P_q = (s, t, 0)`: the flat plane of the same-side bump pair.
fn flat_plane() -> RationalPatch {
    let degree = (1, 1);
    let numerator = vector_net(degree, |i, j| [coordinate(1, i), coordinate(1, j), 0.0]);
    RationalPatch::try_new(numerator, unit_weights(degree)).expect("an admitted flat plane")
}

/// `P_p = (u, v, 0.35 + 0.5 (u^2 + v^2) - 0.5 (u + v))`: the cap whose outward
/// normal points up (the orientation-flip pair's cap).
fn cap_patch() -> RationalPatch {
    let degree = (2, 2);
    let numerator = vector_net(degree, |i, j| {
        let z =
            0.35 + 0.5 * (square2(i) + square2(j)) - 0.5 * (coordinate(2, i) + coordinate(2, j));
        [coordinate(2, i), coordinate(2, j), z]
    });
    RationalPatch::try_new(numerator, unit_weights(degree)).expect("an admitted cap")
}

/// `P_q(s, t) = (t, s, z0)`: the plane whose outward normal points down.
fn down_plane(z0: f64) -> RationalPatch {
    let degree = (1, 1);
    let numerator = vector_net(degree, |i, j| [coordinate(1, j), coordinate(1, i), z0]);
    RationalPatch::try_new(numerator, unit_weights(degree)).expect("an admitted down plane")
}

/// `P_p = (u, v, alpha u)`: a plane tilted about the `v` axis.
fn tilt_p(alpha: f64) -> RationalPatch {
    let degree = (1, 1);
    let numerator = vector_net(degree, |i, j| {
        [coordinate(1, i), coordinate(1, j), alpha * coordinate(1, i)]
    });
    RationalPatch::try_new(numerator, unit_weights(degree)).expect("an admitted tilted plane")
}

/// `P_q(s, t) = (t, s, beta t + h)`: the opposing tilted plane (outward normal
/// down), so the two normals are anti-separated.
fn tilt_q(beta: f64, h: f64) -> RationalPatch {
    let degree = (1, 1);
    let numerator = vector_net(degree, |i, j| {
        [
            coordinate(1, j),
            coordinate(1, i),
            beta * coordinate(1, j) + h,
        ]
    });
    RationalPatch::try_new(numerator, unit_weights(degree)).expect("an admitted tilted plane")
}

/// A bicubic numerator pair for the `256`-coefficient multidegree check.
fn bicubic_patch(seed: f64) -> RationalPatch {
    let degree = (3, 3);
    let numerator = vector_net(degree, |i, j| {
        [seed + i as f64, j as f64, (i * j) as f64 + seed]
    });
    RationalPatch::try_new(numerator, unit_weights(degree)).expect("an admitted bicubic patch")
}

/// The direct evaluation `N_p W_q - N_q W_p` (the packet's `F`).
fn direct_homogeneous(p: &RationalPatch, q: &RationalPatch, point: [f64; 4]) -> [f64; 3] {
    let np = p.numerator().eval(point[0], point[1]);
    let wp = p.weights().eval(point[0], point[1]);
    let nq = q.numerator().eval(point[2], point[3]);
    let wq = q.weights().eval(point[2], point[3]);
    [
        np[0] * wq - nq[0] * wp,
        np[1] * wq - nq[1] * wp,
        np[2] * wq - nq[2] * wp,
    ]
}

fn norm3(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

// ---------------------------------------------------------------------------
// (a) The coefficient tensor matches the direct evaluation.
// ---------------------------------------------------------------------------

#[test]
fn coefficient_tensor_matches_direct_homogeneous_evaluation() {
    let p = bump_patch(0.2, 0.3);
    let q = flat_plane();
    let pair = HomogeneousPair::new(&p, &q);

    for &u in &[0.0_f64, 0.2, 0.5, 0.8, 1.0] {
        for &v in &[0.0_f64, 0.25, 0.5, 0.75, 1.0] {
            for &s in &[0.0_f64, 0.3, 0.6, 1.0] {
                for &t in &[0.0_f64, 0.4, 0.9, 1.0] {
                    let point = [u, v, s, t];
                    let assembled = pair.evaluate(point);
                    let direct = direct_homogeneous(&p, &q, point);
                    for axis in 0..3 {
                        assert!(
                            (assembled[axis] - direct[axis]).abs() < 1.0e-12,
                            "axis {axis} at {point:?}: assembled {} vs direct {}",
                            assembled[axis],
                            direct[axis]
                        );
                    }
                }
            }
        }
    }

    // The bicubic multidegree `(3, 3, 3, 3)` carries 256 coefficients per
    // component, and the first partials drop one axis degree (packet section 3).
    let bicubic = HomogeneousPair::new(&bicubic_patch(0.3), &bicubic_patch(0.7));
    assert_eq!(bicubic.polynomial().degrees(), [3, 3, 3, 3]);
    assert_eq!(bicubic.polynomial().coeffs().len(), 256);
    assert_eq!(bicubic.first_partial(0).degrees(), [2, 3, 3, 3]);
    assert_eq!(bicubic.first_partial(3).degrees(), [3, 3, 3, 2]);
}

// ---------------------------------------------------------------------------
// (b) Derivative nets and the centered form.
// ---------------------------------------------------------------------------

#[test]
fn derivative_nets_contain_the_point_derivatives_and_the_centered_form_is_valid() {
    let p = bump_patch(0.2, 0.3);
    let q = flat_plane();
    let pair = HomogeneousPair::new(&p, &q);

    let cell = [[0.1, 0.7], [0.1, 0.7], [0.2, 0.8], [0.2, 0.8]];
    let h = 1.0e-5;

    for &u in &[0.2_f64, 0.4, 0.6] {
        for &v in &[0.2_f64, 0.4, 0.6] {
            for &s in &[0.3_f64, 0.5, 0.7] {
                for &t in &[0.3_f64, 0.5, 0.7] {
                    let point = [u, v, s, t];
                    let value = pair.evaluate(point);

                    // The first-partial nets reproduce the point derivatives.
                    for axis in 0..4 {
                        let mut plus = point;
                        plus[axis] += h;
                        let mut minus = point;
                        minus[axis] -= h;
                        let fp = pair.evaluate(plus);
                        let fm = pair.evaluate(minus);
                        let finite_difference = [
                            (fp[0] - fm[0]) / (2.0 * h),
                            (fp[1] - fm[1]) / (2.0 * h),
                            (fp[2] - fm[2]) / (2.0 * h),
                        ];
                        let net = pair.partial_eval(axis, point);
                        for component in 0..3 {
                            assert!(
                                (net[component] - finite_difference[component]).abs() < 1.0e-6,
                                "first partial {axis} component {component} at {point:?}: {} vs {}",
                                net[component],
                                finite_difference[component]
                            );
                        }
                    }

                    // The second-partial (Hessian) nets reproduce the point
                    // second derivatives.
                    for i in 0..4 {
                        for j in 0..4 {
                            let mut plus = point;
                            plus[j] += h;
                            let mut minus = point;
                            minus[j] -= h;
                            let fp = pair.partial_eval(i, plus);
                            let fm = pair.partial_eval(i, minus);
                            let finite_difference = [
                                (fp[0] - fm[0]) / (2.0 * h),
                                (fp[1] - fm[1]) / (2.0 * h),
                                (fp[2] - fm[2]) / (2.0 * h),
                            ];
                            let second = pair.second_partial(i, j).eval(point);
                            for component in 0..3 {
                                assert!(
                                    (second[component] - finite_difference[component]).abs()
                                        < 1.0e-4,
                                    "second partial ({i},{j}) component {component} at {point:?}: {} vs {}",
                                    second[component],
                                    finite_difference[component]
                                );
                            }
                        }
                    }

                    // The centered-form intersection encloses the point value.
                    let enclosure = pair.centered_intersection(&cell);
                    for component in 0..3 {
                        assert!(
                            enclosure[component][0] <= value[component]
                                && value[component] <= enclosure[component][1],
                            "component {component} value {} escapes the centered intersection {:?}",
                            value[component],
                            enclosure[component]
                        );
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// (c) The cofactor tangent.
// ---------------------------------------------------------------------------

#[test]
fn cofactor_tangent_annihilates_the_jacobian_and_reports_rank_two() {
    let p = bump_patch(0.2, 0.3);
    let q = flat_plane();
    let pair = HomogeneousPair::new(&p, &q);

    for &point in &[
        [0.3_f64, 0.4, 0.5, 0.6],
        [0.1, 0.9, 0.2, 0.8],
        [0.7, 0.2, 0.6, 0.3],
    ] {
        let jacobian = jacobian_point(&pair, point);
        let tangent = cofactor_tangent_point(&jacobian)
            .vector()
            .expect("the sampled Jacobian is full rank");
        let residual = apply_point_jacobian(&jacobian, &tangent);
        assert!(
            norm3(residual) < 1.0e-9,
            "J tau* = {residual:?} must vanish at {point:?}"
        );
    }

    // The interval tangent encloses the point tangent.
    let interval_jacobian = jacobian_interval(&pair);
    let interval_tangent = cofactor_tangent_interval(&interval_jacobian);
    let point_jacobian = jacobian_point(&pair, [0.3, 0.4, 0.5, 0.6]);
    let point_tangent = cofactor_tangent_point(&point_jacobian)
        .vector()
        .expect("full rank");
    for axis in 0..4 {
        assert!(
            interval_tangent[axis][0] <= point_tangent[axis]
                && point_tangent[axis] <= interval_tangent[axis][1],
            "axis {axis}: point tangent {} escapes the interval tangent {:?}",
            point_tangent[axis],
            interval_tangent[axis]
        );
    }

    // A constructed rank-2 Jacobian (row 2 = row 0 + row 1): every 3x3 minor
    // vanishes, so the tangent is the typed rank-deficient value, not an error.
    let rank_two = [
        [1.0, 2.0, 3.0, 4.0],
        [2.0, 1.0, 0.0, 1.0],
        [3.0, 3.0, 3.0, 5.0],
    ];
    assert_eq!(
        cofactor_tangent_point(&rank_two),
        CofactorTangent::RankDeficient
    );
}

// ---------------------------------------------------------------------------
// (d) The corrected section 6 early exit.
// ---------------------------------------------------------------------------

#[test]
fn corrected_early_exit_does_not_prune_the_counterexamples() {
    let cell = [[0.0, 1.0]; 4];

    // (i) The same-side bump pair: strictly same-side normals, yet `Z` contains
    // a closed transversal interior loop (`u^2 + v^2 = 0.25`).
    let bump = early_exit(&bump_patch(0.2, 0.25), &flat_plane(), &cell);
    assert_eq!(
        bump,
        EarlyExit::Indeterminate,
        "the same-side bump pair must NOT prune"
    );

    // (ii) The orientation-flip pair: the cap's outward normal points up and the
    // plane's outward normal points down (they face each other), yet the contact
    // set is the closed circle `(u - 0.5)^2 + (v - 0.5)^2 = 0.2`.
    let flip = early_exit(&cap_patch(), &down_plane(0.2), &cell);
    assert_eq!(
        flip,
        EarlyExit::Indeterminate,
        "the orientation-flip pair must NOT prune"
    );
}

#[test]
fn corrected_early_exit_prunes_a_genuinely_loop_free_pair() {
    let cell = [[0.0, 1.0]; 4];
    let p = tilt_p(0.1);
    let q = tilt_q(0.3, 0.5);

    // The contact equation `u (alpha - beta) = h` has no root in `[0, 1]`
    // (`u = -2.5`), so the pair is genuinely loop-free.
    match early_exit(&p, &q, &cell) {
        EarlyExit::Pruned {
            direction,
            sign,
            margin,
        } => {
            assert!(margin > 0.0, "a prune carries a positive margin");
            assert!(sign == 1.0 || sign == -1.0, "the sign is +/-1");
            assert!(
                norm3(direction) > 0.0,
                "the certifying direction is nonzero"
            );
        }
        EarlyExit::Indeterminate => panic!("the loop-free plane pair must prune"),
    }
}

// ---------------------------------------------------------------------------
// The landed TensorBernsteinPatch admission substrate adapts.
// ---------------------------------------------------------------------------

#[test]
fn tensor_bernstein_admission_substrate_adapts_to_the_homogeneous_nets() {
    let numerator: Vec<Vec<[f64; 3]>> = vec![
        vec![[0.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        vec![[1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
    ];
    let weights = vec![vec![1.0, 1.0], vec![1.0, 1.0]];
    let domain = IBox2::try_new([0.0, 0.0], [1.0, 1.0]).expect("a valid parameter domain");
    let patch =
        TensorBernsteinPatch::try_new(numerator, weights, domain, PatchParent::new(0, None))
            .expect("an admitted tensor-Bernstein patch");

    let rational = RationalPatch::from_tensor_patch(&patch).expect("the substrate adapts");
    assert_eq!(rational.numerator().degrees(), (1, 1));
    assert_eq!(rational, flat_plane(), "the adapter reproduces the fixture");
}

// ---------------------------------------------------------------------------
// (e) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn homogeneous_nets_and_early_exit_are_deterministic() {
    let p = bump_patch(0.2, 0.3);
    let q = flat_plane();
    let first = HomogeneousPair::new(&p, &q);
    let second = HomogeneousPair::new(&p, &q);
    assert_eq!(first, second, "identical input gives identical nets");

    let point = [0.3, 0.4, 0.5, 0.6];
    assert_eq!(first.evaluate(point), second.evaluate(point));
    assert_eq!(
        first.centered_intersection(&[[0.1, 0.7]; 4]),
        second.centered_intersection(&[[0.1, 0.7]; 4])
    );

    let cell = [[0.0, 1.0]; 4];
    assert_eq!(early_exit(&p, &q, &cell), early_exit(&p, &q, &cell));
    assert_eq!(
        early_exit(&tilt_p(0.1), &tilt_q(0.3, 0.5), &cell),
        early_exit(&tilt_p(0.1), &tilt_q(0.3, 0.5), &cell)
    );

    let jacobian = jacobian_point(&first, point);
    assert_eq!(
        cofactor_tangent_point(&jacobian),
        cofactor_tangent_point(&jacobian)
    );
}
