//! LP-ADM-RI1B-RECIPROCAL-GREEN-ENCLOSURE required suite — RI1 stage 2: the
//! certified reciprocal polynomialization, the Green antiderivative and
//! contour identity, exact polynomial-arc boundary integration, the complete
//! enclosure composition, the canonical budget allocation and the staged
//! refinement skeleton on polynomial-boundary faces.
//!
//! The `contract`, `homogeneous`, `flux_poly` (the landed exact rational
//! primitive and the RI1-POLY reference operator) and `flux` leaves are
//! compiled here directly with `#[path]` and re-exported under an `atlas`
//! module, so the modules' `crate::atlas::...` paths resolve exactly as they do
//! in the crate (the RI1-A/2N1/2N2/2N3 precedent). `atlas/mod.rs` is outside
//! the packet write set, so no module-registration edit is made; RI1-D owns
//! the wiring.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `at3_f1_reciprocal_ready_without_subdivision` — F1 (a=1) on [0,1]^2,
//!     several decreasing eta: the reference value is contained and the
//!     retained width is at most eta, with zero weight subdivisions (r = 1/3 at
//!     the root).
//! (b) `at4_f9_conditions_and_contains_reference` — F9 (a=9): conditioning
//!     splits occur, every leaf r_B <= 1/2, the reference value is contained.
//! (c) `curved_polynomial_boundary_uses_exact_composition` — the F1 face
//!     {0 <= v <= u^2}: the exact polynomial composition path contains the 1-D
//!     reference integral of u^2 g du.
//! (d) `at7_width_monotonicity` — retained enclosures are non-expanding for
//!     eta_1 > eta_2 > eta_3.
//! (e) `at8_determinism` — bit-identical endpoints and refinement metadata on
//!     repeated runs.
//! (f) `ri1_poly_dispatch_matches_polynomial_contour` — the W == 1 dispatch
//!     reduces to the exact polynomial contour semantics and matches the
//!     analytic reference and the landed `flux_poly` operator.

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

use atlas::flux::{FaceRegion, FluxPath, PolyArc, Stage1, Stage1Config, Stage2Config};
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

/// The stage-2 configuration for one width budget.
fn stage2_config(eta: f64) -> Stage2Config {
    Stage2Config {
        eta,
        order_ceiling: 64,
    }
}

/// Exact `a <= b`.
fn le(a: &Rat, b: &Rat) -> bool {
    !a.sub(b).expect("comparison").is_positive()
}

/// Whether the interval contains the value.
fn contains(interval: [f64; 2], value: f64) -> bool {
    interval[0] <= value && value <= interval[1]
}

/// The interval width.
fn width(interval: [f64; 2]) -> f64 {
    interval[1] - interval[0]
}

// ---------------------------------------------------------------------------
// (a) AT-3 analytic fixture, no conditioning.
// ---------------------------------------------------------------------------

#[test]
fn at3_f1_reciprocal_ready_without_subdivision() {
    let stage = stage1_fixture(fixture_f1());

    // F1 is reciprocal-ready at the root: r = 1/3, no weight subdivision.
    assert_eq!(stage.leaves.len(), 1, "F1 needs no subdivision");
    assert!(
        !stage.positivity_subdivided,
        "no positivity pre-subdivision"
    );
    assert_eq!(stage.leaves[0].r, rat(1, 3), "F1 root radius is 1/3");

    // The analytic reference (18.3): (2 ln 2 - 1/2)/3.
    let reference = (2.0 * 2f64.ln() - 0.5) / 3.0;

    for eta in [1e-2, 1e-3, 1e-4] {
        let result = atlas::flux::ri1_stage2(&stage, &FaceRegion::UnitSquare, &stage2_config(eta));
        assert!(
            result.certified,
            "F1 at eta = {eta} must certify (got {:?})",
            result.refusal
        );
        assert!(
            contains(result.enclosure, reference),
            "Phi must contain {reference} at eta = {eta}: {:?}",
            result.enclosure
        );
        assert!(
            width(result.enclosure) <= eta,
            "the retained width {} must not exceed eta = {eta}",
            width(result.enclosure)
        );
        assert!(result.e_quad == 0.0 && result.e_tan == 0.0 && result.e_partial == 0.0);
        assert!(result.exact_flux.is_none(), "F1 is the rational path");
    }
}

// ---------------------------------------------------------------------------
// (b) AT-4 analytic fixture, with conditioning.
// ---------------------------------------------------------------------------

#[test]
fn at4_f9_conditions_and_contains_reference() {
    let stage = stage1_fixture(fixture_f9());

    assert_eq!(stage.path, FluxPath::Rational);
    assert!(stage.leaves.len() > 1, "F9 conditioning splits");
    for leaf in &stage.leaves {
        assert!(le(&leaf.r, &rat(1, 2)), "every leaf r_B <= 1/2");
    }

    // The analytic reference (18.3): ((2/9) ln 10 - 1/10)/3.
    let reference = ((2.0 / 9.0) * 10f64.ln() - 0.1) / 3.0;
    let eta = 1e-1;
    let result = atlas::flux::ri1_stage2(&stage, &FaceRegion::UnitSquare, &stage2_config(eta));

    assert!(
        result.certified,
        "F9 at eta = {eta} must certify (got {:?})",
        result.refusal
    );
    assert!(
        contains(result.enclosure, reference),
        "Phi must contain {reference}: {:?}",
        result.enclosure
    );
    assert!(width(result.enclosure) <= eta, "the retained width <= eta");
    assert_eq!(result.orders.len(), stage.leaves.len());
    assert!(result.e_recip > 0.0, "F9 incurs a reciprocal tail");
}

// ---------------------------------------------------------------------------
// (c) Polynomial-boundary face with a curved polynomial arc.
// ---------------------------------------------------------------------------

#[test]
fn curved_polynomial_boundary_uses_exact_composition() {
    let stage = stage1_fixture(fixture_f1());
    assert_eq!(stage.leaves.len(), 1, "the F1 face lives in the root leaf");

    // The counter-clockwise boundary of {0 <= v <= u^2}:
    // bottom (0,0)->(1,0), right (1,0)->(1,1), and the parabola (1,1)->(0,0).
    let arcs = vec![
        PolyArc::segment([rat(0, 1), rat(0, 1)], [rat(1, 1), rat(0, 1)]).expect("bottom"),
        PolyArc::segment([rat(1, 1), rat(0, 1)], [rat(1, 1), rat(1, 1)]).expect("right"),
        PolyArc::try_new(vec![
            [rat(1, 1), rat(1, 1)],
            [rat(-1, 1), rat(-2, 1)],
            [rat(0, 1), rat(1, 1)],
        ])
        .expect("parabola"),
    ];

    // The 1-D reference integral of u^2 g du = (8 ln 2 - 5)/6.
    let reference = (8.0 * 2f64.ln() - 5.0) / 6.0;
    let eta = 1e-1;
    let result =
        atlas::flux::ri1_stage2(&stage, &FaceRegion::Polygon { arcs }, &stage2_config(eta));

    assert!(
        result.certified,
        "the curved face must certify (got {:?})",
        result.refusal
    );
    assert!(
        contains(result.enclosure, reference),
        "Phi must contain {reference}: {:?}",
        result.enclosure
    );
    assert!(width(result.enclosure) <= eta, "the retained width <= eta");
}

// ---------------------------------------------------------------------------
// (d) AT-7 width monotonicity.
// ---------------------------------------------------------------------------

#[test]
fn at7_width_monotonicity() {
    let stage = stage1_fixture(fixture_f1());

    let loose = atlas::flux::ri1_stage2(&stage, &FaceRegion::UnitSquare, &stage2_config(1e-1));
    let medium = atlas::flux::ri1_stage2(&stage, &FaceRegion::UnitSquare, &stage2_config(1e-2));
    let tight = atlas::flux::ri1_stage2(&stage, &FaceRegion::UnitSquare, &stage2_config(1e-3));

    assert!(
        width(medium.enclosure) <= width(loose.enclosure),
        "eta_2 must not expand the enclosure"
    );
    assert!(
        width(tight.enclosure) <= width(medium.enclosure),
        "eta_3 must not expand the enclosure"
    );
    // The retained enclosures are nested, since every one contains the flux.
    assert!(loose.enclosure[0] <= medium.enclosure[0] && medium.enclosure[1] <= loose.enclosure[1]);
    assert!(medium.enclosure[0] <= tight.enclosure[0] && tight.enclosure[1] <= medium.enclosure[1]);
}

// ---------------------------------------------------------------------------
// (e) AT-8 determinism.
// ---------------------------------------------------------------------------

#[test]
fn at8_determinism() {
    let stage = stage1_fixture(fixture_f9());
    let config = stage2_config(1e-1);
    let first = atlas::flux::ri1_stage2(&stage, &FaceRegion::UnitSquare, &config);
    let second = atlas::flux::ri1_stage2(&stage, &FaceRegion::UnitSquare, &config);

    assert_eq!(first.enclosure, second.enclosure, "bit-identical endpoints");
    assert_eq!(first.candidate, second.candidate);
    assert_eq!(first.j_contour, second.j_contour);
    assert_eq!(first.orders, second.orders, "identical refinement metadata");
    assert_eq!(first.global_order_bound, second.global_order_bound);
    assert_eq!(first.refusal, second.refusal);
    assert_eq!(first, second, "the whole report is bit-reproducible");
}

// ---------------------------------------------------------------------------
// (f) RI1-POLY regression.
// ---------------------------------------------------------------------------

/// The W == 1 polynomial patch `P = N = (u, v, 1)`, so `g = 1/3`.
fn fixture_poly_unit_flux() -> (VectorNet, ScalarNet) {
    let degree = (1usize, 1usize);
    let numerator = VectorNet::try_new(
        degree,
        vec![
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
        ],
    )
    .expect("polynomial numerator");
    let weights = ScalarNet::try_new(degree, vec![1.0; 4]).expect("W == 1");
    (numerator, weights)
}

#[test]
fn ri1_poly_dispatch_matches_polynomial_contour() {
    let (numerator, weights) = fixture_poly_unit_flux();
    let config = Stage1Config {
        depth_ceiling: 8,
        upstream_weight_positive: true,
    };
    let stage = atlas::flux::ri1_stage1(&numerator, &weights, &config).expect("stage 1");
    assert_eq!(stage.path, FluxPath::Poly, "W == 1 routes RI1-POLY");

    let result = atlas::flux::ri1_stage2(&stage, &FaceRegion::UnitSquare, &stage2_config(1e-6));
    assert!(result.certified, "the polynomial dispatch is exact");
    assert_eq!(
        result.exact_flux,
        Some(rat(1, 3)),
        "the flux of 1/3 over [0,1]^2 is exactly 1/3"
    );
    assert!(contains(result.enclosure, 1.0 / 3.0));
    assert_eq!(result.e_recip, 0.0, "no reciprocal tail for W == 1");

    // The landed polynomial contour operator agrees exactly (spec AT-1).
    let zero = Rat::zero();
    let one = Rat::one();
    let unit_square = vec![
        flux_poly_arc([&zero, &zero], [&one, &zero]),
        flux_poly_arc([&one, &zero], [&one, &one]),
        flux_poly_arc([&one, &one], [&zero, &one]),
        flux_poly_arc([&zero, &one], [&zero, &zero]),
    ];
    let face = atlas::flux_poly::PolyFace {
        selector: 1,
        outer: atlas::flux_poly::PolyContour { arcs: unit_square },
        holes: Vec::new(),
    };
    let integrand = atlas::flux_poly::PolyIntegrand {
        terms: vec![atlas::flux_poly::PolyTerm {
            u_pow: 0,
            v_pow: 0,
            coeff: rat(1, 3),
        }],
    };
    let certificate =
        atlas::flux_poly::flux_resolved_poly(&face, &integrand).expect("polynomial contour");
    assert_eq!(certificate.exact, rat(1, 3), "analytic polynomial flux");
    assert_eq!(
        result.exact_flux,
        Some(certificate.exact),
        "the RI1-POLY dispatch shares the polynomial contour value"
    );
}

/// Builds a landed [`atlas::flux_poly::PolyArc`] segment with a zero tube.
fn flux_poly_arc(start: [&Rat; 2], end: [&Rat; 2]) -> atlas::flux_poly::PolyArc {
    atlas::flux_poly::PolyArc {
        coeffs: vec![
            [start[0].clone(), start[1].clone()],
            [
                end[0].sub(start[0]).expect("du"),
                end[1].sub(start[1]).expect("dv"),
            ],
        ],
        tube: atlas::flux_poly::TubeSpan::zero(),
    }
}
