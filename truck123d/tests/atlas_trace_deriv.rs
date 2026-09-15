//! CT-403A-DERIVATIVE-ENCLOSURES required suite — P9: certified derivative
//! enclosures through order k+1, seam-split at knots.
//!
//! The harness under test is `truck123d/src/atlas/trace_deriv.rs`. The CT-000
//! spine (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this
//! Wave-4 leaf, and the packet's `write_allow` covers only the module and this
//! suite, so no module-registration edit is made (that would be a writeset
//! violation). The suite compiles `contract.rs` and `trace_deriv.rs` directly
//! with `#[path]` and re-exports them under an `atlas` module so the module's
//! `crate::atlas::contract` paths resolve exactly as they will once a later
//! integration packet registers it — the landed `atlas_cover.rs` /
//! `atlas_flux_poly.rs` pattern.
//!
//! The suite pins the packet's four obligations:
//!
//! (a) a plane-plane line contact: the enclosure of the first derivative
//!     contains the analytic constant derivative and is tight (relative width
//!     `< 1e-9`);
//! (b) a spline-spline transversal contact crossing one knot: the enclosure
//!     SPLITS at the knot — no interval spans it (asserted structurally);
//! (c) a curved contact: the enclosure contains the analytically computed first
//!     and second derivatives of a hand-derived rational Bezier contact (the
//!     ground-truth fixture);
//! (d) determinism: bit-for-bit identical enclosures on repeated runs.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/trace_deriv.rs"]
pub mod trace_deriv;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract.rs` symbols this suite pulls in.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
        }
    }
    pub use crate::{contract, trace_deriv};
}

use atlas::trace_deriv::{
    DerivativeEnclosure, KnotEvent, RationalSegment, RationalSpline, TraceDerivRefusal,
    enclose_chart_derivatives,
};

// ---------------------------------------------------------------------------
// Geometry helpers.
// ---------------------------------------------------------------------------

/// The exact cross product `a x b`.
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

// ---------------------------------------------------------------------------
// Fixture (a): two planes `n1 . p = 0` and `n2 . p = 0`. Their contact is the
// line through the origin with the constant direction `d = n1 x n2`, so the
// chart marching along the line has the analytic constant derivative `d`.
// ---------------------------------------------------------------------------

/// The plane-plane line contact as a degree-1 rational spline over `[0, 1]`.
fn plane_line_spline() -> RationalSpline {
    let normal_1 = [1.0, 1.0, 0.0];
    let normal_2 = [0.0, 1.0, 1.0];
    let direction = cross(normal_1, normal_2);
    let segment =
        RationalSegment::new(vec![[0.0, 0.0, 0.0], direction], vec![1.0, 1.0]).expect("segment");
    RationalSpline::new(vec![segment], vec![0.0, 1.0]).expect("spline")
}

#[test]
fn plane_plane_line_contact_encloses_constant_derivative_tightly() {
    let spline = plane_line_spline();
    let enclosures =
        enclose_chart_derivatives::<2>(&spline, 2, [0.0, 1.0]).expect("the line must enclose");

    assert_eq!(enclosures.len(), 1, "a single segment yields one enclosure");
    let enclosure = &enclosures[0];
    assert_eq!(enclosure.span, [0.0, 1.0]);
    assert_eq!(enclosure.segment, 0);
    assert_eq!(enclosure.marching, 2);

    // The analytic derivative of `c(t) = t d` is the constant `d`.
    let direction = cross([1.0, 1.0, 0.0], [0.0, 1.0, 1.0]);
    assert!(
        enclosure.contains_derivative(1, direction),
        "the first-derivative enclosure must contain {direction:?}: {:?}",
        enclosure.derivative(1)
    );
    let relative = enclosure.relative_width(1);
    assert!(
        relative < 1.0e-9,
        "the constant derivative must be tight, relative width {relative}"
    );

    // The second derivative of a straight line is zero, and it is enclosed.
    assert!(enclosure.contains_derivative(2, [0.0, 0.0, 0.0]));

    // The position enclosure contains the analytic line at sample parameters.
    for step in 0..=4 {
        let t = step as f64 / 4.0;
        let expected = [t * direction[0], t * direction[1], t * direction[2]];
        assert!(enclosure.contains_derivative(0, expected));
    }
}

// ---------------------------------------------------------------------------
// Fixture (b): a spline-spline transversal contact whose certified trace is a
// two-segment rational spline meeting at the knot `t = 0.5`. The enclosure must
// split there: no returned span contains the knot in its interior.
// ---------------------------------------------------------------------------

/// The two-segment contact spline, knot at `0.5`.
fn two_segment_spline() -> RationalSpline {
    let left = RationalSegment::new(
        vec![[0.0, 0.0, 0.0], [0.5, 1.0, 0.0], [1.0, 0.0, 0.0]],
        vec![1.0, 1.0, 1.0],
    )
    .expect("left segment");
    let right = RationalSegment::new(
        vec![[1.0, 0.0, 0.0], [1.5, -1.0, 0.0], [2.0, 0.0, 0.0]],
        vec![1.0, 1.0, 1.0],
    )
    .expect("right segment");
    RationalSpline::new(vec![left, right], vec![0.0, 0.5, 1.0]).expect("spline")
}

/// Whether any knot lies strictly inside the span.
fn spans_a_knot(span: [f64; 2], knots: &[f64]) -> bool {
    knots.iter().any(|knot| span[0] < *knot && *knot < span[1])
}

#[test]
fn transversal_spline_contact_splits_at_the_knot() {
    let spline = two_segment_spline();
    assert_eq!(
        spline.knot_events(),
        vec![KnotEvent {
            parameter: 0.5,
            left_segment: 0,
            right_segment: 1,
        }],
        "the interior knot is a typed event"
    );

    let enclosures =
        enclose_chart_derivatives::<2>(&spline, 0, [0.0, 1.0]).expect("the spline must enclose");
    assert_eq!(enclosures.len(), 2, "one enclosure per segment");
    assert_eq!(enclosures[0].span, [0.0, 0.5]);
    assert_eq!(enclosures[0].segment, 0);
    assert_eq!(enclosures[1].span, [0.5, 1.0]);
    assert_eq!(enclosures[1].segment, 1);

    // Structural seam obligation: no enclosure interval spans the knot.
    for enclosure in &enclosures {
        assert!(
            !spans_a_knot(enclosure.span, &spline.knots),
            "an enclosure spans the knot: {:?}",
            enclosure.span
        );
    }

    // A partial request crossing the knot also splits at it.
    let partial =
        enclose_chart_derivatives::<2>(&spline, 0, [0.25, 0.75]).expect("partial must enclose");
    assert_eq!(partial.len(), 2);
    assert_eq!(partial[0].span, [0.25, 0.5]);
    assert_eq!(partial[1].span, [0.5, 0.75]);
    for enclosure in &partial {
        assert!(
            !spans_a_knot(enclosure.span, &spline.knots),
            "a partial enclosure spans the knot: {:?}",
            enclosure.span
        );
    }
}

// ---------------------------------------------------------------------------
// Fixture (c): a curved rational Bezier contact. Control points
// `(0,0,0), (1,1,0), (2,0,0)` with weights `(1, 2, 1)` give the hand-derived
// closed forms
//   W(u)  = 1 + 2u - 2u^2,
//   x(u)  = (4u - 2u^2) / W,   y(u) = (4u - 4u^2) / W,
//   x'(u) = 4(1 - u + u^2) / W^2,  y'(u) = 4(1 - 2u) / W^2,
//   x''(u) = ((8u - 4) W - 8(1 - u + u^2)(2 - 4u)) / W^3,
//   y''(u) = (-8 W - 8(1 - 2u)(2 - 4u)) / W^3.
// ---------------------------------------------------------------------------

/// The curved contact spline (one rational quadratic segment).
fn curved_spline() -> RationalSpline {
    let segment = RationalSegment::new(
        vec![[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]],
        vec![1.0, 2.0, 1.0],
    )
    .expect("curved segment");
    RationalSpline::new(vec![segment], vec![0.0, 1.0]).expect("spline")
}

/// The analytic weight `W(u)`.
fn curved_weight(u: f64) -> f64 {
    1.0 + 2.0 * u - 2.0 * u * u
}

/// The analytic position `(x, y, z)`.
fn curved_position(u: f64) -> [f64; 3] {
    let w = curved_weight(u);
    [
        (4.0 * u - 2.0 * u * u) / w,
        (4.0 * u - 4.0 * u * u) / w,
        0.0,
    ]
}

/// The analytic first derivative `(x', y', z')`.
fn curved_first_derivative(u: f64) -> [f64; 3] {
    let w = curved_weight(u);
    [
        4.0 * (1.0 - u + u * u) / (w * w),
        4.0 * (1.0 - 2.0 * u) / (w * w),
        0.0,
    ]
}

/// The analytic second derivative `(x'', y'', z'')`.
fn curved_second_derivative(u: f64) -> [f64; 3] {
    let w = curved_weight(u);
    let w_prime = 2.0 - 4.0 * u;
    let numerator_x = (8.0 * u - 4.0) * w - 8.0 * (1.0 - u + u * u) * w_prime;
    let numerator_y = -8.0 * w - 8.0 * (1.0 - 2.0 * u) * w_prime;
    [numerator_x / (w * w * w), numerator_y / (w * w * w), 0.0]
}

#[test]
fn curved_contact_encloses_hand_derived_derivatives() {
    let spline = curved_spline();
    let enclosures =
        enclose_chart_derivatives::<2>(&spline, 0, [0.0, 1.0]).expect("the curve must enclose");
    assert_eq!(enclosures.len(), 1);
    let enclosure = &enclosures[0];

    for step in 0..=8 {
        let u = step as f64 / 8.0;
        let position = curved_position(u);
        assert!(
            enclosure.contains_derivative(0, position),
            "position at u = {u}: {position:?} not in {:?}",
            enclosure.derivative(0)
        );
        let first = curved_first_derivative(u);
        assert!(
            enclosure.contains_derivative(1, first),
            "first derivative at u = {u}: {first:?} not in {:?}",
            enclosure.derivative(1)
        );
        let second = curved_second_derivative(u);
        assert!(
            enclosure.contains_derivative(2, second),
            "second derivative at u = {u}: {second:?} not in {:?}",
            enclosure.derivative(2)
        );
    }

    // The enclosure is a genuine bounded interval, not a vacuous one.
    assert!(enclosure.derivative_width(1).is_finite());
    assert!(enclosure.derivative_width(1) < 10.0);
}

// ---------------------------------------------------------------------------
// Fixture (d): determinism — bit-for-bit identical enclosures on repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn derivative_enclosures_are_deterministic() {
    let cases: [RationalSpline; 3] = [plane_line_spline(), two_segment_spline(), curved_spline()];

    for spline in &cases {
        let first: Vec<DerivativeEnclosure<2>> =
            enclose_chart_derivatives::<2>(spline, 0, [0.0, 1.0]).expect("first");
        let second: Vec<DerivativeEnclosure<2>> =
            enclose_chart_derivatives::<2>(spline, 0, [0.0, 1.0]).expect("second");

        assert_eq!(first, second, "enclosures must match bit for bit");
        let first_json = serde_json::to_string(&first).expect("first serializes");
        let second_json = serde_json::to_string(&second).expect("second serializes");
        assert_eq!(first_json, second_json, "serialized enclosures must match");
    }
}

// ---------------------------------------------------------------------------
// Construction refusals: the positive-weight certificate is enforced, and the
// types stay machine-readable.
// ---------------------------------------------------------------------------

#[test]
fn non_positive_weight_is_refused() {
    let refusal = RationalSegment::new(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]], vec![1.0, -1.0])
        .expect_err("a non-positive weight must refuse");
    assert_eq!(refusal, TraceDerivRefusal::WeightNotPositive);
    assert_eq!(refusal.code(), "weight_not_positive");
}

// ---------------------------------------------------------------------------
// Tightness telemetry: the per-fixture enclosure widths the packet's
// RESULT.json records. Printed with `--nocapture`; asserted finite here so the
// telemetry can never be vacuous.
// ---------------------------------------------------------------------------

#[test]
fn report_enclosure_widths() {
    let plane = plane_line_spline();
    let transversal = two_segment_spline();
    let curved = curved_spline();

    let plane_enc = enclose_chart_derivatives::<2>(&plane, 2, [0.0, 1.0]).expect("plane encloses");
    let transversal_enc =
        enclose_chart_derivatives::<2>(&transversal, 0, [0.0, 1.0]).expect("spline encloses");
    let curved_enc =
        enclose_chart_derivatives::<2>(&curved, 0, [0.0, 1.0]).expect("curve encloses");

    let telemetry = serde_json::json!({
        "plane_plane_line": {
            "position_width": plane_enc[0].derivative_width(0),
            "derivative_widths": plane_enc[0].derivative_widths(),
            "first_relative_width": plane_enc[0].relative_width(1),
        },
        "transversal_spline_knot": transversal_enc
            .iter()
            .map(|enclosure| serde_json::json!({
                "span": enclosure.span,
                "segment": enclosure.segment,
                "derivative_widths": enclosure.derivative_widths(),
            }))
            .collect::<Vec<_>>(),
        "curved_rational_bezier": {
            "position_width": curved_enc[0].derivative_width(0),
            "derivative_widths": curved_enc[0].derivative_widths(),
            "first_relative_width": curved_enc[0].relative_width(1),
        },
    });

    for enclosure in plane_enc
        .iter()
        .chain(transversal_enc.iter())
        .chain(curved_enc.iter())
    {
        assert!(enclosure.derivative_width(1).is_finite());
        assert!(enclosure.max_derivative_width().is_finite());
    }

    println!("TRACE_DERIV_TELEMETRY {telemetry}");
}
