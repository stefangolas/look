//! CT-405A-RESOLVED-FLUX-POLY required suite — the exact Green-contour flux
//! over resolved polynomial arrangement faces.
//!
//! The harness under test is `truck123d/src/atlas/flux_poly.rs`. The CT-000
//! spine (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this
//! Wave-4 leaf, and the packet's `write_allow` covers only the module and this
//! suite, so no module-registration edit is made (the CT-202 / CT-400 / CT-404
//! precedent). The suite compiles `contract.rs` and `flux_poly.rs` directly
//! with `#[path]` and re-exports them under an `atlas` module so the module's
//! `crate::atlas::...` paths resolve exactly as they will once a later
//! integration packet registers it. A minimal stand-in refusal vocabulary
//! supplies the slug this suite exercises.
//!
//! WAVE-MODE FLATTENED: the fixtures own their synthetic polynomial contours
//! and tube data, mirroring the frozen contracts, rather than consuming
//! CT-403b/CT-403c's landed outputs.
//!
//! The suite pins the packet's four done-when fixtures:
//!
//! (a) a polynomial face with hand-derived analytic flux: exact match to the
//!     rational ground truth (bit-for-bit);
//! (b) a face whose tube correction is nonzero: the envelope contains the
//!     analytic value and the correction dominates the width (tightness);
//! (c) a deliberately mis-oriented contour fixture refuses
//!     `ContourOrientationUncertified` (adversarial);
//! (d) the build is deterministic bit-for-bit.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/flux_poly.rs"]
pub mod flux_poly;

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
    pub use crate::{contract, flux_poly};
}

use atlas::flux_poly::{
    FluxRefusal, PolyArc, PolyContour, PolyFace, PolyIntegrand, PolyTerm, Rat, TubeSpan,
    flux_resolved_poly,
};

// ---------------------------------------------------------------------------
// Fixture helpers.
// ---------------------------------------------------------------------------

/// An exact rational literal.
fn r(num: i128, den: i128) -> Rat {
    Rat::new(num, den)
}

/// A straight arc from `from` to `to` with the trivial tube.
fn line_arc(from: [i128; 2], to: [i128; 2]) -> PolyArc {
    line_arc_tube(from, to, TubeSpan::zero())
}

/// A straight arc from `from` to `to` with certified tube data.
fn line_arc_tube(from: [i128; 2], to: [i128; 2], tube: TubeSpan) -> PolyArc {
    PolyArc {
        coeffs: vec![
            [Rat::int(from[0]), Rat::int(from[1])],
            [Rat::int(to[0] - from[0]), Rat::int(to[1] - from[1])],
        ],
        tube,
    }
}

/// The counter-clockwise unit square `[0, 1]^2`.
fn unit_square_ccw() -> PolyContour {
    PolyContour {
        arcs: vec![
            line_arc([0, 0], [1, 0]),
            line_arc([1, 0], [1, 1]),
            line_arc([1, 1], [0, 1]),
            line_arc([0, 1], [0, 0]),
        ],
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

/// The hand-derived parabolic region fixture:
/// `R = {0 <= u <= 1, 0 <= v <= u^2}` with the counter-clockwise boundary walk
/// `(0,0) -> (1,0) -> (1,1) -> back along v = u^2`. Its exact area is `1/3`.
fn parabolic_face(selector: i8) -> PolyFace {
    PolyFace {
        selector,
        outer: PolyContour {
            arcs: vec![
                line_arc([0, 0], [1, 0]),
                line_arc([1, 0], [1, 1]),
                // The reversed parabola u(t) = 1 - t, v(t) = (1 - t)^2.
                PolyArc {
                    coeffs: vec![[r(1, 1), r(1, 1)], [r(-1, 1), r(-2, 1)], [r(0, 1), r(1, 1)]],
                    tube: TubeSpan::zero(),
                },
            ],
        },
        holes: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// (a) Exact match to the hand-derived rational ground truth.
// ---------------------------------------------------------------------------

#[test]
fn polynomial_face_matches_analytic_flux_bit_for_bit() {
    let face = parabolic_face(1);

    // integral_R 1 dA = area = 1/3.
    let area = flux_resolved_poly(&face, &constant_integrand(Rat::one()))
        .expect("the constant flux must certify");
    assert_eq!(
        area.exact,
        r(1, 3),
        "the exact area of the parabolic region is 1/3"
    );
    assert!(
        area.correction.is_zero(),
        "no tube data means no correction"
    );

    // integral_R u dA = 1/4.
    let linear = flux_resolved_poly(
        &face,
        &PolyIntegrand {
            terms: vec![PolyTerm {
                u_pow: 1,
                v_pow: 0,
                coeff: Rat::one(),
            }],
        },
    )
    .expect("the linear flux must certify");
    assert_eq!(linear.exact, r(1, 4), "integral_R u dA = 1/4");

    // integral_R u v dA = 1/12.
    let bilinear = flux_resolved_poly(
        &face,
        &PolyIntegrand {
            terms: vec![PolyTerm {
                u_pow: 1,
                v_pow: 1,
                coeff: Rat::one(),
            }],
        },
    )
    .expect("the bilinear flux must certify");
    assert_eq!(bilinear.exact, r(1, 12), "integral_R u v dA = 1/12");

    // A rectangular control with an exact polynomial value: the unit square
    // with g = u + v has integral 1/2 + 1/2 = 1.
    let square = PolyFace {
        selector: 1,
        outer: unit_square_ccw(),
        holes: Vec::new(),
    };
    let sum = flux_resolved_poly(
        &square,
        &PolyIntegrand {
            terms: vec![
                PolyTerm {
                    u_pow: 1,
                    v_pow: 0,
                    coeff: Rat::one(),
                },
                PolyTerm {
                    u_pow: 0,
                    v_pow: 1,
                    coeff: Rat::one(),
                },
            ],
        },
    )
    .expect("the sum flux must certify");
    assert_eq!(sum.exact, Rat::one(), "integral over [0,1]^2 of u+v is 1");

    eprintln!(
        "CT-405A fixture (a): area={}/{} linear={}/{} bilinear={}/{} sum={}/{}",
        area.exact.num(),
        area.exact.den(),
        linear.exact.num(),
        linear.exact.den(),
        bilinear.exact.num(),
        bilinear.exact.den(),
        sum.exact.num(),
        sum.exact.den()
    );
}

#[test]
fn antiderivative_has_the_spec_form() {
    // P with dP/du = g: g = u -> P = u^2 / 2.
    let antiderivative = atlas::flux_poly::antiderivative(&PolyIntegrand {
        terms: vec![PolyTerm {
            u_pow: 1,
            v_pow: 0,
            coeff: Rat::one(),
        }],
    })
    .expect("the antiderivative must exist");
    assert_eq!(antiderivative.len(), 1);
    assert_eq!(antiderivative[0].u_pow, 2);
    assert_eq!(antiderivative[0].v_pow, 0);
    assert_eq!(antiderivative[0].coeff, r(1, 2));
}

// ---------------------------------------------------------------------------
// (b) The tube correction is nonzero, contains the analytic value, and
// dominates the certificate width.
// ---------------------------------------------------------------------------

#[test]
fn tube_correction_contains_analytic_value_and_dominates_width() {
    // Nominal square [0, 11/10]^2, tube half-width 1/10. The TRUE region is the
    // unit square [0, 1]^2, whose boundary lies within the tube of the nominal
    // walk; its analytic area is 1.
    let tube = TubeSpan {
        half_width: r(1, 10),
        selector_diameter: r(2, 1),
        flux_bound: Rat::one(),
    };
    let side = r(11, 10);
    let nominal = PolyFace {
        selector: 1,
        outer: PolyContour {
            arcs: vec![
                PolyArc {
                    coeffs: vec![[Rat::zero(), Rat::zero()], [side.clone(), Rat::zero()]],
                    tube: tube.clone(),
                },
                PolyArc {
                    coeffs: vec![[side.clone(), Rat::zero()], [Rat::zero(), side.clone()]],
                    tube: tube.clone(),
                },
                PolyArc {
                    coeffs: vec![[side.clone(), side.clone()], [side.neg(), Rat::zero()]],
                    tube: tube.clone(),
                },
                PolyArc {
                    coeffs: vec![[Rat::zero(), side.clone()], [Rat::zero(), side.neg()]],
                    tube,
                },
            ],
        },
        holes: Vec::new(),
    };

    let certificate =
        flux_resolved_poly(&nominal, &constant_integrand(Rat::one())).expect("must certify");

    // The exact nominal flux is (11/10)^2 = 121/100.
    assert_eq!(
        certificate.exact,
        r(121, 100),
        "the nominal area is 121/100"
    );
    assert!(
        certificate.correction.is_positive(),
        "the tube correction must be nonzero"
    );

    // The analytic value 1 lies inside the envelope.
    let analytic = 1.0_f64;
    assert!(
        certificate.envelope[0] <= analytic && analytic <= certificate.envelope[1],
        "the envelope {:?} must contain the analytic value {analytic}",
        certificate.envelope
    );

    // The correction dominates the width: the ratio is near its 1/2 maximum.
    assert!(
        certificate.correction_over_width > 0.49 && certificate.correction_over_width < 0.51,
        "the correction/width ratio {} must be near 1/2",
        certificate.correction_over_width
    );

    eprintln!(
        "CT-405A fixture (b): exact={}/{} correction={}/{} envelope=[{:.12},{:.12}] \
         width={:.12} correction/width={:.12}",
        certificate.exact.num(),
        certificate.exact.den(),
        certificate.correction.num(),
        certificate.correction.den(),
        certificate.envelope[0],
        certificate.envelope[1],
        certificate.width,
        certificate.correction_over_width
    );
}

// ---------------------------------------------------------------------------
// (c) A mis-oriented contour refuses `ContourOrientationUncertified`.
// ---------------------------------------------------------------------------

#[test]
fn clockwise_outer_contour_refuses_orientation() {
    // The unit square traversed clockwise is not a valid outer walk.
    let clockwise = PolyContour {
        arcs: vec![
            line_arc([0, 0], [0, 1]),
            line_arc([0, 1], [1, 1]),
            line_arc([1, 1], [1, 0]),
            line_arc([1, 0], [0, 0]),
        ],
    };
    let face = PolyFace {
        selector: 1,
        outer: clockwise,
        holes: Vec::new(),
    };
    let refusal =
        flux_resolved_poly(&face, &constant_integrand(Rat::one())).expect_err("must refuse");
    assert_eq!(refusal, FluxRefusal::ContourOrientationUncertified);
    assert_eq!(
        refusal.atlas_refusal(),
        atlas::refusal::AtlasRefusal::ResolvedFluxUncertified
    );
    eprintln!("CT-405A fixture (c): refusal={}", refusal.code());
}

#[test]
fn counter_clockwise_hole_refuses_orientation() {
    // A hole must be clockwise; a counter-clockwise hole contradicts the walk.
    let hole = PolyContour {
        arcs: vec![
            line_arc([1, 1], [2, 1]),
            line_arc([2, 1], [2, 2]),
            line_arc([2, 2], [1, 2]),
            line_arc([1, 2], [1, 1]),
        ],
    };
    let face = PolyFace {
        selector: 1,
        outer: unit_square_ccw(),
        holes: vec![hole],
    };
    let refusal =
        flux_resolved_poly(&face, &constant_integrand(Rat::one())).expect_err("must refuse");
    assert_eq!(refusal, FluxRefusal::ContourOrientationUncertified);
    eprintln!("CT-405A fixture (c'): refusal={}", refusal.code());
}

#[test]
fn non_closed_contour_refuses_uncertified() {
    let open = PolyContour {
        arcs: vec![line_arc([0, 0], [1, 0]), line_arc([1, 0], [1, 1])],
    };
    let face = PolyFace {
        selector: 1,
        outer: open,
        holes: Vec::new(),
    };
    let refusal =
        flux_resolved_poly(&face, &constant_integrand(Rat::one())).expect_err("must refuse");
    assert_eq!(refusal, FluxRefusal::ResolvedFluxUncertified);
    eprintln!("CT-405A fixture (c''): refusal={}", refusal.code());
}

// ---------------------------------------------------------------------------
// (d) Determinism: the certificate reproduces bit-for-bit.
// ---------------------------------------------------------------------------

#[test]
fn flux_certificate_is_bit_for_bit_deterministic() {
    let face = parabolic_face(1);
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
    let first = flux_resolved_poly(&face, &integrand).expect("first");
    let second = flux_resolved_poly(&face, &integrand).expect("second");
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
        "CT-405A fixture (d): exact={}/{} envelope=[{:#018x},{:#018x}]",
        first.exact.num(),
        first.exact.den(),
        first.envelope[0].to_bits(),
        first.envelope[1].to_bits()
    );
}

// ---------------------------------------------------------------------------
// Supporting: holes, selectors, and the refusal vocabulary.
// ---------------------------------------------------------------------------

#[test]
fn clockwise_hole_subtracts_exactly() {
    // Outer [0, 2]^2 (area 4), hole [1/2, 3/2]^2 (area 1) traversed clockwise:
    // the exact flux is 4 - 1 = 3.
    let outer = PolyContour {
        arcs: vec![
            line_arc([0, 0], [2, 0]),
            line_arc([2, 0], [2, 2]),
            line_arc([2, 2], [0, 2]),
            line_arc([0, 2], [0, 0]),
        ],
    };
    let hole = PolyContour {
        arcs: vec![
            line_arc([1, 1], [1, 2]),
            line_arc([1, 2], [2, 2]),
            line_arc([2, 2], [2, 1]),
            line_arc([2, 1], [1, 1]),
        ],
    };
    let face = PolyFace {
        selector: 1,
        outer,
        holes: vec![hole],
    };
    let certificate =
        flux_resolved_poly(&face, &constant_integrand(Rat::one())).expect("must certify");
    assert_eq!(certificate.exact, Rat::int(3), "4 - 1 = 3");
    eprintln!(
        "CT-405A supporting: hole flux={}/{}",
        certificate.exact.num(),
        certificate.exact.den()
    );
}

#[test]
fn selector_scales_exact_value_and_correction() {
    let tube = TubeSpan {
        half_width: r(1, 100),
        selector_diameter: r(2, 1),
        flux_bound: Rat::one(),
    };
    let face = PolyFace {
        selector: -1,
        outer: PolyContour {
            arcs: vec![
                line_arc_tube([0, 0], [1, 0], tube.clone()),
                line_arc_tube([1, 0], [1, 1], tube.clone()),
                line_arc_tube([1, 1], [0, 1], tube.clone()),
                line_arc_tube([0, 1], [0, 0], tube),
            ],
        },
        holes: Vec::new(),
    };
    let negative =
        flux_resolved_poly(&face, &constant_integrand(Rat::one())).expect("must certify");
    assert_eq!(
        negative.exact,
        Rat::int(-1),
        "the reversed selector negates"
    );
    assert!(
        negative.correction.is_positive(),
        "the correction is a magnitude"
    );

    let zero = PolyFace {
        selector: 0,
        ..face
    };
    let zeroed = flux_resolved_poly(&zero, &constant_integrand(Rat::one())).expect("must certify");
    assert!(zeroed.exact.is_zero());
    assert!(zeroed.correction.is_zero());
    eprintln!(
        "CT-405A supporting: selector(-1) exact={} correction={}/{}",
        negative.exact.num(),
        negative.correction.num(),
        negative.correction.den()
    );
}

#[test]
fn invalid_selector_refuses_uncertified() {
    let face = PolyFace {
        selector: 2,
        outer: unit_square_ccw(),
        holes: Vec::new(),
    };
    let refusal =
        flux_resolved_poly(&face, &constant_integrand(Rat::one())).expect_err("must refuse");
    assert_eq!(refusal, FluxRefusal::ResolvedFluxUncertified);
}

#[test]
fn refusal_codes_are_stable() {
    assert_eq!(
        FluxRefusal::ContourOrientationUncertified.code(),
        "contour_orientation_uncertified"
    );
    assert_eq!(
        FluxRefusal::ResolvedFluxUncertified.code(),
        "resolved_flux_uncertified"
    );
    assert_eq!(
        FluxRefusal::ArithmeticOverflow.code(),
        "arithmetic_overflow"
    );
    assert_eq!(
        FluxRefusal::ContourOrientationUncertified.atlas_refusal(),
        atlas::refusal::AtlasRefusal::ResolvedFluxUncertified
    );
}
