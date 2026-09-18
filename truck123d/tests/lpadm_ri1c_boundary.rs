//! LP-ADM-RI1C-BOUNDARY-OPERATORS required suite — RI1 stage 3: certified
//! univariate root isolation with simple/cluster outcomes (spec §4.2), crossing
//! endpoint enclosures (§4.3), ambiguity cells and `E_tan` (§4.4, Lemma 4.2),
//! composite Gauss-Legendre integration of rational arcs with interval Taylor
//! jets (§5.3), and partition composition (§16).
//!
//! The `contract`, `homogeneous`, `flux_poly` (the landed exact rational
//! primitive and the RI1-POLY reference operator) and `flux` leaves are
//! compiled here directly with `#[path]` and re-exported under an `atlas`
//! module, so the modules' `crate::atlas::...` paths resolve exactly as they do
//! in the crate (the RI1-A/RI1-B/2N1/2N2/2N3 precedent). `atlas/mod.rs` is
//! outside the packet write set, so no module-registration edit is made; RI1-D
//! owns the wiring.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `at5_irrational_crossings` — F9 on `R = {0 <= v <= u^2}`: the crossings
//!     with the horizontal leaf grid lines are the irrational `u = sqrt(v_0)`;
//!     the 1-D reference value is contained and `wid Phi <= eta`.
//! (b) `at6_tangency_cluster` — F9 on `R = {1/2 + (u - 1/3)^2 <= v <= 1}`: an
//!     unresolved cluster is produced at the non-dyadic tangency `u = 1/3`,
//!     `E_tan > 0`, and the reference value is contained.
//! (c) `at9_partition_composition` — a known face split into two zero-overlap
//!     subfaces; the outward Minkowski `outsum` contains the analytic value.
//! (d) `rational_arc_integrates_and_uncertified_refuses` — a rational trim arc
//!     `(U/H, V/H)` with certified `H >= h_gamma` integrates within budget; an
//!     arc with an uncertified denominator refuses
//!     `RationalArcDenominatorUncertified`.
//! (e) `at8_determinism` — bit-identical endpoints and refinement metadata.
//! (f) `at6_e_tan_contracts_with_precision` — `E_tan` strictly decreases across
//!     precision steps (the Lemma 4.2 contraction, measured).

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

use atlas::flux::{
    RationalArc, RationalArcConfig, Stage1, Stage1Config, Stage3Config, Stage3Refusal, StripRegion,
};
use atlas::flux_poly::Rat;
use atlas::homogeneous::{ScalarNet, VectorNet};

// ---------------------------------------------------------------------------
// Fixtures (spec §18.1).
// ---------------------------------------------------------------------------

/// An exact rational literal.
fn rat(num: i128, den: i128) -> Rat {
    Rat::new(num, den)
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

/// Runs RI1 stage 1 on a fixture at depth ceiling 8 with upstream positivity.
fn stage1_fixture(fixture: (VectorNet, ScalarNet)) -> Stage1 {
    let (numerator, weights) = fixture;
    let config = Stage1Config {
        depth_ceiling: 8,
        upstream_weight_positive: true,
    };
    atlas::flux::ri1_stage1(&numerator, &weights, &config).expect("RI1 stage 1")
}

/// The stage-3 configuration for one width budget and precision window.
fn stage3_config(eta: f64) -> Stage3Config {
    Stage3Config {
        eta,
        order_ceiling: 64,
        isolation_depth: 4,
        precision_ceiling: 24,
    }
}

/// Whether the interval contains the value.
fn contains(interval: [f64; 2], value: f64) -> bool {
    interval[0] <= value && value <= interval[1]
}

/// The interval width.
fn width(interval: [f64; 2]) -> f64 {
    interval[1] - interval[0]
}

/// The F9 integrand `g(u) = (1 + 18u) / (3 (1 + 9u)^2)` (spec (18.2)).
fn g_f9(u: f64) -> f64 {
    (1.0 + 18.0 * u) / (3.0 * (1.0 + 9.0 * u).powi(2))
}

/// Composite Simpson quadrature: an independent (non-certificate) reference.
fn simpson(f: impl Fn(f64) -> f64, a: f64, b: f64, n: usize) -> f64 {
    let n = if n.is_multiple_of(2) { n } else { n + 1 };
    let h = (b - a) / n as f64;
    let mut sum = f(a) + f(b);
    for index in 1..n {
        let x = a + index as f64 * h;
        let weight = if index.is_multiple_of(2) { 2.0 } else { 4.0 };
        sum += weight * f(x);
    }
    sum * h / 3.0
}

// ---------------------------------------------------------------------------
// (a) AT-5 irrational crossings.
// ---------------------------------------------------------------------------

#[test]
fn at5_irrational_crossings() {
    let stage = stage1_fixture(fixture_f9());

    // R = { 0 <= v <= u^2 }.
    let region = StripRegion {
        lower: vec![rat(0, 1)],
        upper: vec![rat(0, 1), rat(0, 1), rat(1, 1)],
    };

    // The closed form of the 1-D reference: with s = 1 + 9u,
    // integral u^2 g du = (53.1 + 4 ln 10) / 2187.
    let closed = (53.1 + 4.0 * 10f64.ln()) / 2187.0;
    let sampled = simpson(|u| u * u * g_f9(u), 0.0, 1.0, 200_000);
    assert!(
        (closed - sampled).abs() < 1e-9,
        "the closed form {closed} and the sampled reference {sampled} must agree"
    );

    let config = stage3_config(5e-2);
    let result = atlas::flux::ri1_stage3(&stage, &region, &config);

    assert!(
        result.certified,
        "AT-5 must certify at eta = 5e-2 (got {:?})",
        result.refusal
    );
    assert!(
        contains(result.enclosure, closed),
        "Phi must contain {closed}: {:?}",
        result.enclosure
    );
    assert!(
        width(result.enclosure) <= 5e-2,
        "the retained width {} must not exceed eta",
        width(result.enclosure)
    );
    // The crossings of u^2 with the horizontal grid lines are simple.
    assert_eq!(result.e_tan, 0.0, "no tangency cluster in AT-5");
    assert_eq!(result.clusters, 0);
}

// ---------------------------------------------------------------------------
// (b) AT-6 tangency.
// ---------------------------------------------------------------------------

#[test]
fn at6_tangency_cluster() {
    let stage = stage1_fixture(fixture_f9());

    // R = { 1/2 + (u - 1/3)^2 <= v <= 1 } = { u^2 - (2/3)u + 11/18 <= v <= 1 }.
    let region = StripRegion {
        lower: vec![rat(11, 18), rat(-2, 3), rat(1, 1)],
        upper: vec![rat(1, 1)],
    };

    let reference = simpson(
        |u| (0.5 - (u - 1.0 / 3.0).powi(2)) * g_f9(u),
        0.0,
        1.0,
        200_000,
    );

    let config = stage3_config(5e-2);
    let result = atlas::flux::ri1_stage3(&stage, &region, &config);

    assert!(
        result.certified,
        "AT-6 must certify at eta = 5e-2 (got {:?})",
        result.refusal
    );
    assert!(
        result.clusters > 0,
        "the tangency at u = 1/3 must produce an unresolved cluster"
    );
    assert!(result.e_tan > 0.0, "the cluster charges E_tan");
    assert!(
        contains(result.enclosure, reference),
        "Phi must contain {reference}: {:?}",
        result.enclosure
    );
    assert!(width(result.enclosure) <= 5e-2);
}

// ---------------------------------------------------------------------------
// (f) E_tan contraction (Lemma 4.2, measured).
// ---------------------------------------------------------------------------

#[test]
fn at6_e_tan_contracts_with_precision() {
    let stage = stage1_fixture(fixture_f9());
    let region = StripRegion {
        lower: vec![rat(11, 18), rat(-2, 3), rat(1, 1)],
        upper: vec![rat(1, 1)],
    };

    let e1 = atlas::flux::ambiguity_error(&stage, &region, 1).expect("E_tan at depth 1");
    let e2 = atlas::flux::ambiguity_error(&stage, &region, 2).expect("E_tan at depth 2");
    let e3 = atlas::flux::ambiguity_error(&stage, &region, 4).expect("E_tan at depth 4");

    assert!(e1 > 0.0, "the tangency must charge a positive E_tan");
    assert!(e2 < e1, "E_tan must contract: {e2} < {e1}");
    assert!(e3 < e2, "E_tan must contract: {e3} < {e2}");
}

// ---------------------------------------------------------------------------
// (c) AT-9 partition composition.
// ---------------------------------------------------------------------------

#[test]
fn at9_partition_composition() {
    let stage = stage1_fixture(fixture_f1());
    let config = stage3_config(5e-2);

    // The whole unit square, and a zero-overlap split at v = 1/2.
    let whole = StripRegion {
        lower: vec![rat(0, 1)],
        upper: vec![rat(1, 1)],
    };
    let lower_half = StripRegion {
        lower: vec![rat(0, 1)],
        upper: vec![rat(1, 2)],
    };
    let upper_half = StripRegion {
        lower: vec![rat(1, 2)],
        upper: vec![rat(1, 1)],
    };

    let first = atlas::flux::ri1_stage3(&stage, &lower_half, &config);
    let second = atlas::flux::ri1_stage3(&stage, &upper_half, &config);
    assert!(first.certified && second.certified, "both subfaces certify");

    let summed = atlas::flux::outsum(&[first.enclosure, second.enclosure]);
    let direct = atlas::flux::ri1_stage3(&stage, &whole, &config);

    // The F1 analytic reference (18.3): (2 ln 2 - 1/2)/3.
    let reference = (2.0 * 2f64.ln() - 0.5) / 3.0;
    assert!(
        contains(summed, reference),
        "outsum must contain {reference}: {summed:?}"
    );
    assert!(contains(direct.enclosure, reference));
    assert!(width(direct.enclosure) <= 5e-2);
}

// ---------------------------------------------------------------------------
// (d) Rational trim arcs.
// ---------------------------------------------------------------------------

#[test]
fn rational_arc_integrates_and_uncertified_refuses() {
    // Q(u, v) = u, the Green antiderivative of f = 1.
    let q = atlas::flux::RatNet::try_new((1, 0), vec![rat(0, 1), rat(1, 1)])
        .expect("the antiderivative net");

    // gamma = (U/H, V/H) with U = t(1 + t), V = 1 + 2t, H = 1 + t, so
    // u = t and v = (1 + 2t)/(1 + t). Then v' = 1/(1 + t)^2 and
    // Q(gamma) v' = t/(1 + t)^2, whose integral is ln 2 - 1/2.
    let arc = RationalArc {
        u: vec![rat(0, 1), rat(1, 1), rat(1, 1)],
        v: vec![rat(1, 1), rat(2, 1)],
        h: vec![rat(1, 1), rat(1, 1)],
    };
    let config = RationalArcConfig {
        budget: 1e-6,
        span_ceiling: 64,
    };
    let result = atlas::flux::integrate_rational_arc(&q, &arc, &config).expect("rational arc");
    let reference = 2f64.ln() - 0.5;
    assert!(
        contains(result.value, reference),
        "the arc enclosure must contain {reference}: {:?}",
        result.value
    );
    assert!(
        result.e_quad <= 1e-6,
        "the Gauss-Legendre remainder {} must meet the budget",
        result.e_quad
    );
    assert!(result.spans >= 1);

    // H(t) = t - 1/2 touches zero on [0, 1]: A3 is unavailable.
    let uncertified = RationalArc {
        u: vec![rat(0, 1), rat(1, 1)],
        v: vec![rat(1, 1)],
        h: vec![rat(-1, 2), rat(1, 1)],
    };
    let refusal = atlas::flux::integrate_rational_arc(&q, &uncertified, &config)
        .expect_err("an uncertified denominator must refuse");
    assert_eq!(refusal, Stage3Refusal::RationalArcDenominatorUncertified);
    assert_eq!(refusal.code(), "rational_arc_denominator_uncertified");
}

// ---------------------------------------------------------------------------
// (e) AT-8 determinism.
// ---------------------------------------------------------------------------

#[test]
fn at8_determinism() {
    let stage = stage1_fixture(fixture_f9());
    let region = StripRegion {
        lower: vec![rat(0, 1)],
        upper: vec![rat(0, 1), rat(0, 1), rat(1, 1)],
    };
    let config = stage3_config(5e-2);

    let first = atlas::flux::ri1_stage3(&stage, &region, &config);
    let second = atlas::flux::ri1_stage3(&stage, &region, &config);

    assert_eq!(first.enclosure, second.enclosure, "bit-identical endpoints");
    assert_eq!(first.candidate, second.candidate);
    assert_eq!(first.j_contour, second.j_contour);
    assert_eq!(first.orders, second.orders);
    assert_eq!(first.e_tan_history, second.e_tan_history);
    assert_eq!(first.isolation_depth, second.isolation_depth);
    assert_eq!(first.refusal, second.refusal);
    assert_eq!(first, second, "the whole report is bit-reproducible");
}
