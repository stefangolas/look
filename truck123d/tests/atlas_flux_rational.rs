//! CT-405B-RESOLVED-FLUX-RATIONAL required suite — the exact Green-contour flux
//! over resolved RATIONAL arrangement faces (RI1).
//!
//! The harness under test is `truck123d/src/atlas/flux_rational.rs`. The CT-000
//! spine (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this
//! Wave-4 leaf, and the packet's `write_allow` covers only the module and this
//! suite, so no module-registration edit is made (the CT-202 / CT-400 / CT-404
//! / CT-405A precedent). The suite compiles `contract.rs`, `flux_poly.rs` and
//! `flux_rational.rs` directly with `#[path]` and re-exports them under an
//! `atlas` module so the module's `crate::atlas::...` paths resolve exactly as
//! they will once a later integration packet registers it. A minimal stand-in
//! refusal vocabulary supplies the slug this suite exercises.
//!
//! WAVE-MODE FLATTENED: the fixtures own their synthetic rational contours and
//! tube data (mirroring the frozen CT-000 contracts), not CT-403b/CT-403c's
//! landed outputs.
//!
//! The suite pins the packet's four done-when fixtures:
//!
//! (a) a rational contour face with a hand-derived analytic flux: exact
//!     rational match (bit-for-bit);
//! (b) a face whose integrand has a pole inside: `RationalPoleInsideFace`
//!     refusal (adversarial — the upstream-junction composition test);
//! (c) a mixed polynomial + rational contour: the per-segment dispatch matches
//!     a whole-rational computation;
//! (d) the build is deterministic bit-for-bit.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/flux_poly.rs"]
pub mod flux_poly;

#[path = "../src/atlas/flux_rational.rs"]
pub mod flux_rational;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols this suite pulls in. The names mirror the frozen spec
    /// §26 slugs, so the shared `Uncertified` postfix is intentional.
    pub mod refusal {
        #[allow(clippy::enum_variant_names)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            ResolvedFluxUncertified,
        }
    }
    pub use crate::{contract, flux_poly, flux_rational};
}

use atlas::flux_poly::{PolyIntegrand, PolyTerm, Rat, TubeSpan};
use atlas::flux_rational::{
    RatArc, RatContour, RatFace, RationalRefusal, flux_resolved_rational, reciprocal_power_integral,
};

// ---------------------------------------------------------------------------
// Fixture helpers.
// ---------------------------------------------------------------------------

/// An exact rational literal.
fn r(num: i128, den: i128) -> Rat {
    Rat::new(num, den)
}

/// An integer coefficient list.
fn ints(coeffs: &[i128]) -> Vec<Rat> {
    coeffs.iter().map(|value| Rat::int(*value)).collect()
}

/// A rational arc from integer numerator/weight coefficients with no tube data.
fn arc(u: &[i128], v: &[i128], w: &[i128]) -> RatArc {
    arc_tube(u, v, w, TubeSpan::zero())
}

/// A rational arc with certified tube data.
fn arc_tube(u: &[i128], v: &[i128], w: &[i128], tube: TubeSpan) -> RatArc {
    RatArc {
        u: ints(u),
        v: ints(v),
        w: ints(w),
        tube,
    }
}

/// A rational arc with exact rational coefficients and no tube data.
fn arc_r(u: Vec<Rat>, v: Vec<Rat>) -> RatArc {
    RatArc {
        u,
        v,
        w: ints(&[1]),
        tube: TubeSpan::zero(),
    }
}

/// The rational unit square `[0, 1]^2`, every side the rational arc
/// `(U/W, V/W)` with the Möbius weight `W(t) = 1 + t`; the walk is
/// counter-clockwise. Its exact area is `1`.
fn rational_square() -> RatContour {
    RatContour {
        arcs: vec![
            arc(&[0, 2], &[0], &[1, 1]),
            arc(&[1, 1], &[0, 2], &[1, 1]),
            arc(&[1, -1], &[1, 1], &[1, 1]),
            arc(&[0], &[1, -1], &[1, 1]),
        ],
    }
}

/// The polynomial unit square `[0, 1]^2` (constant weight `W = 1`), the
/// CT-405A representation, counter-clockwise.
fn polynomial_square() -> RatContour {
    RatContour {
        arcs: vec![
            arc(&[0, 1], &[0], &[1]),
            arc(&[1], &[0, 1], &[1]),
            arc(&[1, -1], &[1], &[1]),
            arc(&[0], &[1, -1], &[1]),
        ],
    }
}

/// The same unit square with the first and third sides polynomial (constant
/// weight) and the second and fourth rational (Möbius weight) — the mixed
/// per-segment dispatch fixture.
fn mixed_square() -> RatContour {
    RatContour {
        arcs: vec![
            arc(&[0, 1], &[0], &[1]),
            arc(&[1, 1], &[0, 2], &[1, 1]),
            arc(&[1, -1], &[1], &[1]),
            arc(&[0], &[1, -1], &[1, 1]),
        ],
    }
}

/// The unit square where the polynomial sides are re-expressed as genuinely
/// rational arcs with the same geometry: `u = t` becomes `U = t(1 + t)`,
/// `W = 1 + t`. Every arc is rational, so the whole-rational computation never
/// takes the constant-weight fast path.
fn whole_rational_square() -> RatContour {
    RatContour {
        arcs: vec![
            arc(&[0, 1, 1], &[0], &[1, 1]),
            arc(&[1, 1], &[0, 2], &[1, 1]),
            arc(&[1, 0, -1], &[1, 1], &[1, 1]),
            arc(&[0], &[1, -1], &[1, 1]),
        ],
    }
}

/// A face whose second arc's weight `W(t) = -1 + 3t` vanishes at `t = 1/3`,
/// inside the face's parameter domain: the certified weight hull is not
/// strictly positive, so the pole is not isolated.
fn pole_face() -> RatFace {
    RatFace {
        selector: 1,
        outer: RatContour {
            arcs: vec![
                arc(&[0, 2], &[0], &[1, 1]),
                arc(&[-1, 3], &[0, 2], &[-1, 3]),
                arc(&[1, -1], &[1, 1], &[1, 1]),
                arc(&[0], &[1, -1], &[1, 1]),
            ],
        },
        holes: Vec::new(),
    }
}

/// A constant integrand `g(u, v) = value`.
fn constant_integrand(value: Rat) -> PolyIntegrand {
    PolyIntegrand {
        terms: vec![PolyTerm {
            u_pow: 0,
            v_pow: 0,
            coeff: value,
        }],
    }
}

/// The monomial integrand `g(u, v) = u`.
fn linear_u_integrand() -> PolyIntegrand {
    PolyIntegrand {
        terms: vec![PolyTerm {
            u_pow: 1,
            v_pow: 0,
            coeff: Rat::one(),
        }],
    }
}

// ---------------------------------------------------------------------------
// (a) Exact match to the hand-derived analytic flux.
// ---------------------------------------------------------------------------

#[test]
fn rational_face_matches_analytic_flux_bit_for_bit() {
    let face = RatFace {
        selector: 1,
        outer: rational_square(),
        holes: Vec::new(),
    };

    // integral_R 1 dA = area = 1. The rational contour is genuinely rational
    // (W = 1 + t), and the finite reciprocal-power reduction is exact.
    let area = flux_resolved_rational(&face, &constant_integrand(Rat::one()))
        .expect("the constant flux must certify");
    assert_eq!(
        area.exact,
        Rat::one(),
        "the exact area of the rational unit square is 1"
    );
    assert!(
        area.correction.is_zero(),
        "no tube data and a finite reduction means no correction"
    );

    // integral_R u dA = 1/2 (first moment about u = 0).
    let moment =
        flux_resolved_rational(&face, &linear_u_integrand()).expect("the linear flux must certify");
    assert_eq!(
        moment.exact,
        r(1, 2),
        "integral_R u dA over the unit square is 1/2"
    );
    assert!(moment.correction.is_zero(), "the reduction is finite");

    eprintln!(
        "CT-405B fixture (a): area={}/{} moment={}/{}",
        area.exact.num(),
        area.exact.den(),
        moment.exact.num(),
        moment.exact.den()
    );
}

#[test]
fn finite_reciprocal_reduction_is_exact() {
    // The affine reduction of integral_0^1 W^{-2} with W = 1 + t: the exact
    // value 1/2 and a zero tail.
    let (value, tail) = reciprocal_power_integral(&ints(&[1, 1]), 2).expect("must reduce");
    assert_eq!(value, r(1, 2), "integral_0^1 1/(1+t)^2 dt = 1/2");
    assert!(tail.is_zero(), "a finite reduction has no truncation tail");

    // W = 1 + t, power 1: the simple pole is off [0, 1] but the residue is
    // nonzero, so the FHC-G1 certified truncation carries a positive tail that
    // still contains the exact value ln 2.
    let (value, tail) = reciprocal_power_integral(&ints(&[1, 1]), 1).expect("must certify");
    let ln2 = std::f64::consts::LN_2;
    assert!(
        value.to_f64_down() - tail.to_f64_up() <= ln2
            && ln2 <= value.to_f64_up() + tail.to_f64_up(),
        "the certified bracket must contain ln 2 = {ln2}, got value={} tail={}",
        value.to_f64(),
        tail.to_f64()
    );
    assert!(tail.is_positive(), "the truncation tail is nonzero");
}

// ---------------------------------------------------------------------------
// (b) A pole inside the face refuses `RationalPoleInsideFace`.
// ---------------------------------------------------------------------------

#[test]
fn pole_inside_face_refuses() {
    let face = pole_face();
    let refusal = flux_resolved_rational(&face, &constant_integrand(Rat::one()))
        .expect_err("a weight vanishing inside the face must refuse");
    assert_eq!(refusal, RationalRefusal::RationalPoleInsideFace);
    assert_eq!(
        refusal.atlas_refusal(),
        atlas::refusal::AtlasRefusal::ResolvedFluxUncertified
    );
    eprintln!("CT-405B fixture (b): refusal={}", refusal.code());
}

#[test]
fn finite_reduction_requires_the_pole_guard() {
    // W = -1 + 3t has a root at t = 1/3: the positivity admission fires before
    // any principal-value temptation.
    let refusal = reciprocal_power_integral(&ints(&[-1, 3]), 2)
        .expect_err("a non-positive weight hull must refuse");
    assert_eq!(refusal, RationalRefusal::RationalPoleInsideFace);
}

// ---------------------------------------------------------------------------
// (c) Mixed polynomial + rational dispatch matches the whole-rational route.
// ---------------------------------------------------------------------------

#[test]
fn mixed_dispatch_matches_whole_rational() {
    let mixed = RatFace {
        selector: 1,
        outer: mixed_square(),
        holes: Vec::new(),
    };
    let whole = RatFace {
        selector: 1,
        outer: whole_rational_square(),
        holes: Vec::new(),
    };
    let mixed_area = flux_resolved_rational(&mixed, &constant_integrand(Rat::one()))
        .expect("the mixed face must certify");
    let whole_area = flux_resolved_rational(&whole, &constant_integrand(Rat::one()))
        .expect("the whole-rational face must certify");
    assert_eq!(mixed_area.exact, Rat::one(), "the mixed-dispatch area is 1");
    assert_eq!(
        mixed_area.exact, whole_area.exact,
        "the per-segment dispatch must match the whole-rational computation"
    );

    // The polynomial-only representation of the same square agrees too.
    let polynomial = RatFace {
        selector: 1,
        outer: polynomial_square(),
        holes: Vec::new(),
    };
    let polynomial_area = flux_resolved_rational(&polynomial, &constant_integrand(Rat::one()))
        .expect("the polynomial face must certify");
    assert_eq!(
        polynomial_area.exact, mixed_area.exact,
        "the polynomial fast path must agree with the rational dispatch"
    );
    eprintln!(
        "CT-405B fixture (c): mixed={}/{} whole={}/{} polynomial={}/{}",
        mixed_area.exact.num(),
        mixed_area.exact.den(),
        whole_area.exact.num(),
        whole_area.exact.den(),
        polynomial_area.exact.num(),
        polynomial_area.exact.den()
    );
}

// ---------------------------------------------------------------------------
// (d) Determinism: the certificate reproduces bit-for-bit.
// ---------------------------------------------------------------------------

#[test]
fn flux_certificate_is_bit_for_bit_deterministic() {
    let tube = TubeSpan {
        half_width: r(1, 10),
        selector_diameter: r(2, 1),
        flux_bound: Rat::one(),
    };
    let face = RatFace {
        selector: 1,
        outer: RatContour {
            arcs: vec![
                arc_tube(&[0, 2], &[0], &[1, 1], tube.clone()),
                arc_tube(&[1, 1], &[0, 2], &[1, 1], tube.clone()),
                arc_tube(&[1, -1], &[1, 1], &[1, 1], tube.clone()),
                arc_tube(&[0], &[1, -1], &[1, 1], tube),
            ],
        },
        holes: Vec::new(),
    };
    let integrand = PolyIntegrand {
        terms: vec![
            PolyTerm {
                u_pow: 2,
                v_pow: 1,
                coeff: r(3, 7),
            },
            PolyTerm {
                u_pow: 0,
                v_pow: 0,
                coeff: r(-5, 11),
            },
        ],
    };
    let first = flux_resolved_rational(&face, &integrand).expect("first");
    let second = flux_resolved_rational(&face, &integrand).expect("second");
    assert_eq!(first.exact, second.exact, "exact value");
    assert_eq!(first.correction, second.correction, "correction");
    assert_eq!(
        first.envelope[0].to_bits(),
        second.envelope[0].to_bits(),
        "lower envelope endpoint"
    );
    assert_eq!(
        first.envelope[1].to_bits(),
        second.envelope[1].to_bits(),
        "upper envelope endpoint"
    );
    assert_eq!(first.width.to_bits(), second.width.to_bits(), "width");
    assert_eq!(
        first.correction_over_width.to_bits(),
        second.correction_over_width.to_bits(),
        "correction/width ratio"
    );
    eprintln!(
        "CT-405B fixture (d): exact={}/{} correction={}/{} envelope=[{:#018x},{:#018x}]",
        first.exact.num(),
        first.exact.den(),
        first.correction.num(),
        first.correction.den(),
        first.envelope[0].to_bits(),
        first.envelope[1].to_bits()
    );
}

// ---------------------------------------------------------------------------
// Supporting: orientation, holes, selectors, and the refusal vocabulary.
// ---------------------------------------------------------------------------

#[test]
fn clockwise_outer_contour_refuses_orientation() {
    // The same rational unit square traversed clockwise (negative signed area):
    // not a valid outer walk.
    let clockwise = RatContour {
        arcs: vec![
            arc(&[0], &[0, 2], &[1, 1]),
            arc(&[0, 2], &[1, 1], &[1, 1]),
            arc(&[1, 1], &[1, -1], &[1, 1]),
            arc(&[1, -1], &[0], &[1, 1]),
        ],
    };
    let face = RatFace {
        selector: 1,
        outer: clockwise,
        holes: Vec::new(),
    };
    let refusal = flux_resolved_rational(&face, &constant_integrand(Rat::one()))
        .expect_err("a reversed walk must refuse");
    assert_eq!(refusal, RationalRefusal::ContourOrientationUncertified);
    eprintln!("CT-405B supporting: refusal={}", refusal.code());
}

#[test]
fn non_closed_contour_refuses_uncertified() {
    let open = RatContour {
        arcs: vec![arc(&[0, 2], &[0], &[1, 1]), arc(&[1, 1], &[0, 2], &[1, 1])],
    };
    let face = RatFace {
        selector: 1,
        outer: open,
        holes: Vec::new(),
    };
    let refusal = flux_resolved_rational(&face, &constant_integrand(Rat::one()))
        .expect_err("an open walk must refuse");
    assert_eq!(refusal, RationalRefusal::ResolvedFluxUncertified);
}

#[test]
fn invalid_selector_refuses_uncertified() {
    let face = RatFace {
        selector: 2,
        outer: rational_square(),
        holes: Vec::new(),
    };
    let refusal = flux_resolved_rational(&face, &constant_integrand(Rat::one()))
        .expect_err("a selector outside {-1, 0, +1} must refuse");
    assert_eq!(refusal, RationalRefusal::ResolvedFluxUncertified);
}

#[test]
fn selector_scales_exact_value_and_correction() {
    let tube = TubeSpan {
        half_width: r(1, 100),
        selector_diameter: r(2, 1),
        flux_bound: Rat::one(),
    };
    let outer = RatContour {
        arcs: vec![
            arc_tube(&[0, 2], &[0], &[1, 1], tube.clone()),
            arc_tube(&[1, 1], &[0, 2], &[1, 1], tube.clone()),
            arc_tube(&[1, -1], &[1, 1], &[1, 1], tube.clone()),
            arc_tube(&[0], &[1, -1], &[1, 1], tube),
        ],
    };
    let negative = flux_resolved_rational(
        &RatFace {
            selector: -1,
            outer: outer.clone(),
            holes: Vec::new(),
        },
        &constant_integrand(Rat::one()),
    )
    .expect("must certify");
    assert_eq!(
        negative.exact,
        Rat::int(-1),
        "the reversed selector negates the exact value"
    );
    assert!(
        negative.correction.is_positive(),
        "the correction is a magnitude"
    );

    let zero = flux_resolved_rational(
        &RatFace {
            selector: 0,
            outer,
            holes: Vec::new(),
        },
        &constant_integrand(Rat::one()),
    )
    .expect("must certify");
    assert!(zero.exact.is_zero());
    assert!(zero.correction.is_zero());
}

#[test]
fn clockwise_hole_subtracts_exactly() {
    // Outer rational unit square (area 1) with a clockwise polynomial hole of
    // area 1/4: the exact flux is 3/4.
    let hole = RatContour {
        arcs: vec![
            arc_r(vec![Rat::zero()], vec![Rat::zero(), r(1, 2)]),
            arc_r(vec![Rat::zero(), r(1, 2)], vec![r(1, 2)]),
            arc_r(vec![r(1, 2)], vec![r(1, 2), r(-1, 2)]),
            arc_r(vec![r(1, 2), r(-1, 2)], vec![Rat::zero()]),
        ],
    };
    let face = RatFace {
        selector: 1,
        outer: rational_square(),
        holes: vec![hole],
    };
    let certificate =
        flux_resolved_rational(&face, &constant_integrand(Rat::one())).expect("must certify");
    assert_eq!(certificate.exact, r(3, 4), "1 - 1/4 = 3/4");
    eprintln!(
        "CT-405B supporting: hole flux={}/{}",
        certificate.exact.num(),
        certificate.exact.den()
    );
}

#[test]
fn refusal_codes_are_stable() {
    assert_eq!(
        RationalRefusal::ContourOrientationUncertified.code(),
        "contour_orientation_uncertified"
    );
    assert_eq!(
        RationalRefusal::RationalPoleInsideFace.code(),
        "rational_pole_inside_face"
    );
    assert_eq!(
        RationalRefusal::ResolvedFluxUncertified.code(),
        "resolved_flux_uncertified"
    );
    assert_eq!(
        RationalRefusal::ArithmeticOverflow.code(),
        "arithmetic_overflow"
    );
    assert_eq!(
        RationalRefusal::RationalPoleInsideFace.atlas_refusal(),
        atlas::refusal::AtlasRefusal::ResolvedFluxUncertified
    );
}
