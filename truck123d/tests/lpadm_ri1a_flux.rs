//! LP-ADM-RI1A-FLUX-NUMERATOR-CONDITIONING required suite — RI1 stage 1: the
//! exact flux numerator, the certified weight conditioning machinery, dyadic
//! reciprocal-ready subdivision, the coarse enclosure, and the
//! RI1-POLY/RI1-CONST dispatch detection.
//!
//! The `contract`, `homogeneous`, `flux_poly` (the landed exact rational
//! primitive) and `flux` leaves are compiled here directly with `#[path]` and
//! re-exported under an `atlas` module, so the modules' `crate::atlas::...`
//! paths resolve exactly as they do in the crate (the 2N1/2N2/2N3 precedent).
//! `atlas/mod.rs` is outside the packet write set, so no module-registration
//! edit is made; RI1-D owns the wiring.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `at2_integrand_exponent_is_three` — fixture F1 (a=1): the constructed
//!     numerator `n` and the integrand `g = n/W^3` match (18.2) exactly at
//!     several exact rational `(u, v)`, and the Rev. 1 `W^4` form is rejected.
//! (b) `at11_degenerate_weight_and_depth_ceiling_refuse_typed` — a
//!     non-positive root coefficient with no upstream certificate returns
//!     `WeightNotPositive` immediately; a tiny-`w_lo` fixture with a depth
//!     ceiling returns `SubdivisionDepthExceeded` carrying `Phi_0`.
//! (c) `at12_positivity_pre_subdivision_completes` — positive weight with a
//!     non-positive root coefficient minimum plus certified upstream positivity
//!     completes §3.1 and reaches readiness.
//! (d) `at4_f9_conditions_to_readiness` — F9 (a=9, weight hull [1, 10])
//!     subdivides to readiness with every leaf `r_B <= 1/2` (J_W = 4).
//! (e) `dispatch_detection_is_exact` — `W ≡ 1` and `W ≡ 5` route RI1-POLY /
//!     RI1-CONST; a general `W` routes the rational path.
//! (f) `stage1_is_deterministic` — identical input gives identical leaves,
//!     `c_B`, `r_B`, and `Phi_0` endpoints.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/homogeneous.rs"]
pub mod homogeneous;

#[path = "../src/atlas/flux_poly.rs"]
pub mod flux_poly;

#[path = "../src/atlas/flux.rs"]
pub mod flux;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the contract and flux_poly leaves pull in.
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
    pub use crate::{contract, flux, flux_poly, homogeneous};
}

use atlas::flux::{FluxPath, Stage1Config, Stage1Refusal};
use atlas::flux_poly::Rat;
use atlas::homogeneous::{ScalarNet, VectorNet};

// ---------------------------------------------------------------------------
// Fixtures (spec §18.1).
// ---------------------------------------------------------------------------

/// An exact rational literal.
fn rat(num: i128, den: i128) -> Rat {
    Rat::new(num, den)
}

/// An exact integer literal.
fn int(value: i128) -> Rat {
    Rat::int(value)
}

/// Fixture F1: `a = 1`, `P = (u, v, 1/(1+u))`, `W = 1 + u`, bidegree (2, 1).
fn fixture_f1() -> (VectorNet, ScalarNet) {
    let degree = (2usize, 1usize);
    let numerator = VectorNet::try_new(
        degree,
        vec![
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.5, 0.0, 1.0],
            [0.5, 1.5, 1.0],
            [2.0, 0.0, 1.0],
            [2.0, 2.0, 1.0],
        ],
    )
    .expect("F1 numerator net");
    let weights =
        ScalarNet::try_new(degree, vec![1.0, 1.0, 1.5, 1.5, 2.0, 2.0]).expect("F1 weight net");
    (numerator, weights)
}

/// Fixture F9: `a = 9`, `W = 1 + 9u`, weight hull [1, 10], bidegree (2, 1).
fn fixture_f9() -> (VectorNet, ScalarNet) {
    let degree = (2usize, 1usize);
    let numerator = VectorNet::try_new(
        degree,
        vec![
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.5, 0.0, 1.0],
            [0.5, 5.5, 1.0],
            [10.0, 0.0, 1.0],
            [10.0, 10.0, 1.0],
        ],
    )
    .expect("F9 numerator net");
    let weights =
        ScalarNet::try_new(degree, vec![1.0, 1.0, 5.5, 5.5, 10.0, 10.0]).expect("F9 weight net");
    (numerator, weights)
}

/// A positive weight with a non-positive root Bernstein coefficient:
/// `W = 1 - 2u + 2u^2 = 2(u - 1/2)^2 + 1/2 > 0`, root coefficients [1, 0, 1].
fn fixture_presub() -> (VectorNet, ScalarNet) {
    let (numerator, _) = fixture_f1();
    let weights = ScalarNet::try_new((2usize, 1usize), vec![1.0, 1.0, 0.0, 0.0, 1.0, 1.0])
        .expect("pre-subdivision weight net");
    (numerator, weights)
}

/// A tiny-`w_lo` positive weight: `W = u + 1/1024`, root coefficients
/// `[2^-10, 1/2 + 2^-10, 1 + 2^-10]`, hull `[2^-10, 1 + 2^-10]`.
fn fixture_tiny() -> (VectorNet, ScalarNet) {
    let (numerator, _) = fixture_f1();
    let epsilon = 1.0 / 1024.0;
    let weights = ScalarNet::try_new(
        (2usize, 1usize),
        vec![
            epsilon,
            epsilon,
            0.5 + epsilon,
            0.5 + epsilon,
            1.0 + epsilon,
            1.0 + epsilon,
        ],
    )
    .expect("tiny-weight net");
    (numerator, weights)
}

/// Exact `a <= b`.
fn le(a: &Rat, b: &Rat) -> bool {
    !a.sub(b).expect("comparison").is_positive()
}

fn config(depth_ceiling: usize, upstream_weight_positive: bool) -> Stage1Config {
    Stage1Config {
        depth_ceiling,
        upstream_weight_positive,
    }
}

// ---------------------------------------------------------------------------
// (a) AT-2 integrand exponent.
// ---------------------------------------------------------------------------

#[test]
fn at2_integrand_exponent_is_three() {
    let (numerator, weights) = fixture_f1();
    let n = flux::flux_numerator(&numerator).expect("the exact numerator");
    let w = flux::RatNet::from_scalar_net(&weights).expect("the exact weight net");

    assert_eq!(
        n.degrees(),
        (5, 2),
        "deg n <= (3 d_u - 1, 3 d_v - 1) = (5, 2)"
    );

    let points = [
        (rat(1, 2), rat(1, 3)),
        (rat(1, 3), rat(2, 5)),
        (rat(3, 7), rat(1, 4)),
        (rat(4, 5), rat(7, 9)),
    ];
    for (u, v) in points {
        let n_value = n.eval(&u, &v).expect("n(u, v)");
        let w_value = w.eval(&u, &v).expect("W(u, v)");
        let w_square = w_value.mul(&w_value).expect("W^2");
        let w_cube = w_square.mul(&w_value).expect("W^3");
        let g = n_value.div(&w_cube).expect("g = n / W^3");

        let one_plus_u = Rat::one().add(&u).expect("1 + u");
        let denominator = int(3)
            .mul(&one_plus_u.mul(&one_plus_u).expect("(1 + u)^2"))
            .expect("3 (1 + u)^2");
        let expected_g = Rat::one()
            .add(&int(2).mul(&u).expect("2u"))
            .expect("1 + 2u")
            .div(&denominator)
            .expect("(18.2)");

        assert_eq!(
            g, expected_g,
            "g = n / W^3 must equal (18.2) exactly at ({u:?}, {v:?})"
        );

        // The constructed numerator is (1/3)(1 + u)(1 + 2u).
        let expected_n = int(3)
            .mul(&u)
            .expect("3u")
            .add(&int(2).mul(&u).expect("2u").mul(&u).expect("2u^2"))
            .expect("1 + 3u + 2u^2")
            .add(&Rat::one())
            .expect("numerator")
            .div(&int(3))
            .expect("(1/3)");
        assert_eq!(n_value, expected_n, "n must be (1/3)(1+u)(1+2u)");

        // Exponent guard: the Rev. 1 W^4 form does not match.
        let w_fourth = w_cube.mul(&w_value).expect("W^4");
        let wrong = n_value.div(&w_fourth).expect("n / W^4");
        assert_ne!(wrong, expected_g, "the Rev. 1 W^4 form must not match");
    }
}

// ---------------------------------------------------------------------------
// (b) AT-11 degenerate weight.
// ---------------------------------------------------------------------------

#[test]
fn at11_degenerate_weight_and_depth_ceiling_refuse_typed() {
    // (1) Non-positive root coefficient, no upstream positivity certificate.
    let (numerator, weights) = fixture_presub();
    let refusal = flux::ri1_stage1(&numerator, &weights, &config(8, false))
        .expect_err("a non-positive root coefficient must refuse");
    assert_eq!(refusal, Stage1Refusal::WeightNotPositive);
    assert_eq!(refusal.code(), "weight_not_positive");

    // (2) Tiny w_lo with a depth ceiling: the root radius exceeds 1/2 and the
    //     ceiling forbids the first split, so the refusal carries Phi_0.
    let (numerator, weights) = fixture_tiny();
    match flux::ri1_stage1(&numerator, &weights, &config(0, true)) {
        Err(Stage1Refusal::SubdivisionDepthExceeded { enclosure }) => {
            assert!(enclosure[0] < 0.0 && enclosure[1] > 0.0, "Phi_0 contains 0");
            assert!(enclosure[1].is_finite(), "Phi_0 is finite");
            assert_eq!(enclosure[0], -enclosure[1], "Phi_0 = [-G_0, G_0]");
        }
        other => panic!("expected SubdivisionDepthExceeded, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// (c) AT-12 pre-subdivision.
// ---------------------------------------------------------------------------

#[test]
fn at12_positivity_pre_subdivision_completes() {
    let (numerator, weights) = fixture_presub();
    let stage = flux::ri1_stage1(&numerator, &weights, &config(8, true))
        .expect("upstream positivity completes §3.1");

    assert!(stage.positivity_subdivided, "§3.1 pre-subdivision must run");
    assert!(
        stage.w_lo.is_positive(),
        "w_lo is the minimum leaf coefficient"
    );
    assert_eq!(stage.w_lo, rat(1, 2), "W = 1 - 2u + 2u^2 has min leaf 1/2");
    // One square split gives four children; the weight is independent of v, so
    // each u-half appears once per v-half (spec §3 square-box subdivision).
    assert_eq!(stage.leaves.len(), 4, "the unit square splits once");
    for leaf in &stage.leaves {
        assert!(leaf.a.is_positive(), "every leaf has a_B > 0");
        assert!(le(&leaf.r, &rat(1, 2)), "every leaf is reciprocal-ready");
    }
}

// ---------------------------------------------------------------------------
// (d) AT-4 F9 preconditioning.
// ---------------------------------------------------------------------------

#[test]
fn at4_f9_conditions_to_readiness() {
    let (numerator, weights) = fixture_f9();
    let stage = flux::ri1_stage1(&numerator, &weights, &config(8, true))
        .expect("F9 conditions to readiness");

    assert_eq!(stage.path, FluxPath::Rational);
    assert_eq!(stage.w_lo, int(1));
    assert_eq!(stage.w_hi, int(10));
    assert_eq!(stage.lambda_w, int(9));
    assert_eq!(stage.kappa_w, int(9));
    assert_eq!(stage.depth_bound, 4, "J_W = ceil(log2 9) = 4 per Lemma 3.3");
    assert!(stage.leaves.len() > 1, "at least one split occurs");
    // Adaptive square-box readiness: three levels of u-splitting, each box
    // duplicated over the v axis because W = 1 + 9u is v-independent.
    assert_eq!(
        stage.leaves.len(),
        22,
        "adaptive readiness gives 22 square leaves"
    );
    let max_depth = stage.leaves.iter().map(|leaf| leaf.depth).max();
    assert_eq!(max_depth, Some(3));
    assert!(
        max_depth.unwrap_or(0) <= stage.depth_bound,
        "the landed depth stays within J_W"
    );

    for leaf in &stage.leaves {
        assert!(
            le(&leaf.r, &rat(1, 2)),
            "every leaf r_B <= 1/2, got {:?}",
            leaf.r
        );
        assert!(leaf.c.is_positive(), "c_B > 0");
    }

    // The coarse enclosure is a complete symmetric certified enclosure.
    assert!(stage.coarse[0] < 0.0 && stage.coarse[1] > 0.0);
    assert!(stage.coarse[1].is_finite());
    assert_eq!(stage.coarse[0], -stage.coarse[1]);
}

// ---------------------------------------------------------------------------
// (e) Dispatch detection.
// ---------------------------------------------------------------------------

#[test]
fn dispatch_detection_is_exact() {
    let (numerator, _) = fixture_f1();
    let settings = config(4, true);

    let ones = ScalarNet::try_new((2, 1), vec![1.0; 6]).expect("W == 1");
    let stage = flux::ri1_stage1(&numerator, &ones, &settings).expect("stage 1");
    assert_eq!(stage.path, FluxPath::Poly);
    assert_eq!(stage.leaves.len(), 1, "W == 1 is already reciprocal-ready");

    let fives = ScalarNet::try_new((2, 1), vec![5.0; 6]).expect("W == 5");
    let stage = flux::ri1_stage1(&numerator, &fives, &settings).expect("stage 1");
    assert_eq!(stage.path, FluxPath::Const { c: int(5) });

    let (numerator, weights) = fixture_f9();
    let stage = flux::ri1_stage1(&numerator, &weights, &settings).expect("stage 1");
    assert_eq!(stage.path, FluxPath::Rational);
}

// ---------------------------------------------------------------------------
// (f) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn stage1_is_deterministic() {
    let (numerator, weights) = fixture_f9();
    let settings = config(8, true);
    let first = flux::ri1_stage1(&numerator, &weights, &settings).expect("first run");
    let second = flux::ri1_stage1(&numerator, &weights, &settings).expect("second run");
    assert_eq!(first, second, "identical input gives identical stage 1");
    assert_eq!(first.coarse, second.coarse);
    for (left, right) in first.leaves.iter().zip(second.leaves.iter()) {
        assert_eq!(left.c, right.c, "identical c_B");
        assert_eq!(left.r, right.r, "identical r_B");
        assert_eq!(left.z, right.z, "identical z_B coefficients");
    }
}
