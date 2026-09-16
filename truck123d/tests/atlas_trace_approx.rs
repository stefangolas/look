//! CT-403B-APPROXIMANT-REMAINDER required suite — P10 at k = 1: the order-k
//! Taylor approximant with certified remainder.
//!
//! The harness under test is `truck123d/src/atlas/trace_approx.rs`. The CT-000
//! spine (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this
//! Wave-4 leaf, and the packet's `write_allow` covers only the module and this
//! suite, so no module-registration edit is made (that would be a writeset
//! violation). The suite compiles `contract.rs`, `trace_deriv.rs` and
//! `trace_approx.rs` directly with `#[path]` and re-exports them under an
//! `atlas` module so the module's `crate::atlas::...` paths resolve exactly as
//! they will once a later integration packet registers it — the landed
//! `atlas_trace_deriv.rs` pattern.
//!
//! The suite pins the packet's four obligations:
//!
//! (a) a plane-plane line contact: the order-1 approximant is the line itself
//!     and the certified remainder is identically the interval `[0, 0]` — the
//!     exact case, where outward rounding must not lift zero;
//! (b) a curved rational Bezier contact with a hand-derived analytic curve: the
//!     certified remainder bound contains the true maximum error and is within
//!     10x of it (the tightness assertion);
//! (c) a knot-crossing chart: the radius field respects the seam split — no
//!     radius spans a knot;
//! (d) determinism: bit-for-bit identical approximants on repeated runs.
//!
//! It additionally pins the judgement-3 refusal: a radius exceeding the chart
//! box's half-width is the typed `TubeRadiusExcessive`.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/trace_deriv.rs"]
pub mod trace_deriv;

#[path = "../src/atlas/trace_approx.rs"]
pub mod trace_approx;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract.rs` symbols this suite pulls in.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
        }
    }
    pub use crate::{contract, trace_approx, trace_deriv};
}

use atlas::trace_approx::{
    ApproxRefusal, ChartApproximant, ENCLOSURE_ORDER, approximate_chart, approximate_span,
};
use atlas::trace_deriv::{DerivativeEnclosure, RationalSegment, RationalSpline};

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

/// The outward-free hull `[min(a, b), max(a, b)]`.
fn hull_of(a: f64, b: f64) -> [f64; 2] {
    [a.min(b), a.max(b)]
}

/// Whether any knot lies strictly inside the span.
fn spans_a_knot(span: [f64; 2], knots: &[f64]) -> bool {
    knots.iter().any(|knot| span[0] < *knot && *knot < span[1])
}

/// The Euclidean distance between two points.
fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let mut squared = 0.0;
    for axis in 0..3 {
        let error = a[axis] - b[axis];
        squared += error * error;
    }
    squared.sqrt()
}

// ---------------------------------------------------------------------------
// Fixture (a): two planes `n1 . p = 0` and `n2 . p = 0`. Their contact is the
// line through the origin with the constant direction `d = n1 x n2`; the exact
// CT-403a enclosure is the line's position hull, the constant first derivative
// `d`, and the identically-zero second derivative.
// ---------------------------------------------------------------------------

/// The analytic plane-plane line direction `d = n1 x n2`.
fn line_direction() -> [f64; 3] {
    cross([1.0, 1.0, 0.0], [0.0, 1.0, 1.0])
}

/// The exact line enclosure: `c(t) = t d` on `[0, 1]`.
fn exact_line_enclosure() -> DerivativeEnclosure<2> {
    let d = line_direction();
    let position = [hull_of(0.0, d[0]), hull_of(0.0, d[1]), hull_of(0.0, d[2])];
    let first = [[d[0], d[0]], [d[1], d[1]], [d[2], d[2]]];
    let second = [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]];
    DerivativeEnclosure {
        marching: 2,
        segment: 0,
        span: [0.0, 1.0],
        position,
        derivatives: [first, second],
    }
}

/// The plane-plane line contact as a degree-1 rational spline over `[0, 1]`
/// (the CT-403a pipeline input).
fn plane_line_spline() -> RationalSpline {
    let direction = line_direction();
    let segment = RationalSegment::new(vec![[0.0, 0.0, 0.0], direction], vec![1.0, 1.0])
        .expect("line segment");
    RationalSpline::new(vec![segment], vec![0.0, 1.0]).expect("line spline")
}

#[test]
fn plane_plane_line_contact_is_exact() {
    let enclosure = exact_line_enclosure();
    let approximant =
        approximate_span::<2>(&enclosure, 10.0).expect("the exact line must approximate");

    assert!(
        approximant.radius.is_exact_zero(),
        "the exact remainder must be [0, 0], got {:?}",
        approximant.radius.interval
    );
    assert_eq!(approximant.radius.interval, [0.0, 0.0]);
    assert_eq!(approximant.radius.span, [0.0, 1.0]);
    assert_eq!(approximant.midpoint, 0.5);
    assert_eq!(approximant.segment, 0);
    assert_eq!(approximant.marching, 2);
    assert_eq!(approximant.degree(), 1);

    // The order-1 Taylor coefficients are the line's anchor and direction.
    assert_eq!(approximant.coefficients[0], [0.5, -0.5, 0.5]);
    assert_eq!(approximant.coefficients[1], [1.0, -1.0, 1.0]);

    // The approximant IS the line, and its radius is zero everywhere.
    let d = line_direction();
    for step in 0..=8 {
        let s = step as f64 / 8.0;
        let expected = [s * d[0], s * d[1], s * d[2]];
        assert!(
            distance(approximant.evaluate(s), expected) < 1.0e-12,
            "the approximant is not the line at s = {s}"
        );
        assert_eq!(approximant.radius_at(s), 0.0);
        assert!(approximant.contains_point(s, expected));
    }
    assert_eq!(approximant.max_radius(), 0.0);
}

#[test]
fn plane_plane_line_pipeline_is_at_the_rounding_floor() {
    let spline = plane_line_spline();
    let approximants = approximate_chart::<2>(&spline, 2, [0.0, 1.0], 10.0)
        .expect("the line pipeline must approximate");
    assert_eq!(approximants.len(), 1);
    let approximant = &approximants[0];

    // The enclosure midpoints reconstruct the line to rounding accuracy.
    let d = line_direction();
    for step in 0..=8 {
        let s = step as f64 / 8.0;
        let expected = [s * d[0], s * d[1], s * d[2]];
        assert!(
            distance(approximant.evaluate(s), expected) < 1.0e-9,
            "the pipeline approximant is not the line at s = {s}"
        );
    }
    // The floating-point enclosure cannot certify an exact zero, but the
    // radius is at the outward-rounding floor, not a real tube.
    assert!(
        approximant.max_radius() < 1.0e-9,
        "the line radius must be at the rounding floor, got {}",
        approximant.max_radius()
    );
}

// ---------------------------------------------------------------------------
// Fixture (b): a curved rational Bezier contact. Control points
// `(0,0,0), (1,1,0), (2,0,0)` with weights `(1, 2, 1)` give the hand-derived
// closed forms
//   W(u)  = 1 + 2u - 2u^2,
//   x(u)  = (4u - 2u^2) / W,   y(u) = (4u - 4u^2) / W.
// ---------------------------------------------------------------------------

/// The curved contact spline (one rational quadratic segment).
fn curved_spline() -> RationalSpline {
    let segment = RationalSegment::new(
        vec![[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]],
        vec![1.0, 2.0, 1.0],
    )
    .expect("curved segment");
    RationalSpline::new(vec![segment], vec![0.0, 1.0]).expect("curved spline")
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

/// The true maximum Euclidean error of the approximant over `[lo, hi]`,
/// measured by dense sampling of the hand-derived curve.
fn true_max_error<const ORDER: usize>(
    approximant: &ChartApproximant<ORDER>,
    lo: f64,
    hi: f64,
) -> f64 {
    let steps = 4000;
    let mut worst = 0.0f64;
    for step in 0..=steps {
        let s = lo + (hi - lo) * (step as f64 / steps as f64);
        worst = worst.max(distance(curved_position(s), approximant.evaluate(s)));
    }
    worst
}

#[test]
fn curved_contact_remainder_contains_and_is_tight() {
    let spline = curved_spline();
    let approximants =
        approximate_chart::<2>(&spline, 0, [0.0, 1.0], 10.0).expect("the curve must approximate");
    assert_eq!(approximants.len(), 1);
    let approximant = &approximants[0];

    let true_max = true_max_error(approximant, 0.0, 1.0);
    assert!(true_max > 0.0, "the fixture must be genuinely curved");

    assert!(
        approximant.max_radius() + 1.0e-12 >= true_max,
        "the certified bound {} must contain the true max error {true_max}",
        approximant.max_radius()
    );
    assert!(
        approximant.max_radius() <= 10.0 * true_max,
        "the certified bound {} must be within 10x of the true max error {true_max}",
        approximant.max_radius()
    );
    assert!(approximant.radius.contains(true_max));
}

// ---------------------------------------------------------------------------
// Fixture (c): a knot-crossing chart. The certified trace is a two-segment
// rational spline meeting at `t = 0.5`; the radius field must split there — no
// radius spans a knot.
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

#[test]
fn knot_crossing_chart_splits_and_no_radius_spans_a_knot() {
    let spline = two_segment_spline();
    let approximants = approximate_chart::<2>(&spline, 0, [0.0, 1.0], 100.0)
        .expect("the knot-crossing chart must approximate");
    assert_eq!(approximants.len(), 2, "one approximant per segment");
    assert_eq!(approximants[0].span, [0.0, 0.5]);
    assert_eq!(approximants[0].segment, 0);
    assert_eq!(approximants[1].span, [0.5, 1.0]);
    assert_eq!(approximants[1].segment, 1);

    for approximant in &approximants {
        assert_eq!(approximant.radius.span, approximant.span);
        assert!(
            !spans_a_knot(approximant.span, &spline.knots),
            "an approximant spans the knot: {:?}",
            approximant.span
        );
        assert!(
            !spans_a_knot(approximant.radius.span, &spline.knots),
            "a radius field spans the knot: {:?}",
            approximant.radius.span
        );
    }

    // A partial request crossing the knot also splits at it.
    let partial = approximate_chart::<2>(&spline, 0, [0.25, 0.75], 100.0)
        .expect("the partial chart must approximate");
    assert_eq!(partial.len(), 2);
    assert_eq!(partial[0].span, [0.25, 0.5]);
    assert_eq!(partial[1].span, [0.5, 0.75]);
    for approximant in &partial {
        assert!(!spans_a_knot(approximant.radius.span, &spline.knots));
    }
}

// ---------------------------------------------------------------------------
// Fixture (d): determinism — bit-for-bit identical approximants on repeats.
// ---------------------------------------------------------------------------

#[test]
fn approximants_are_deterministic() {
    let splines = [plane_line_spline(), two_segment_spline(), curved_spline()];
    let spans = [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];

    for (spline, span) in splines.iter().zip(spans) {
        let first = approximate_chart::<2>(spline, 0, span, 100.0).expect("first");
        let second = approximate_chart::<2>(spline, 0, span, 100.0).expect("second");
        assert_eq!(first, second, "approximants must match bit for bit");

        let first_json = serde_json::to_string(&first).expect("first serializes");
        let second_json = serde_json::to_string(&second).expect("second serializes");
        assert_eq!(
            first_json, second_json,
            "serialized approximants must match"
        );
    }
}

// ---------------------------------------------------------------------------
// Judgement 3: the radius field refuses the chart box it cannot fit in.
// ---------------------------------------------------------------------------

#[test]
fn excessive_radius_is_refused() {
    let spline = curved_spline();
    let refusal = approximate_chart::<2>(&spline, 0, [0.4, 0.6], 1.0e-6)
        .expect_err("a radius beyond the chart box must refuse");
    assert_eq!(refusal, ApproxRefusal::TubeRadiusExcessive);
    assert_eq!(refusal.code(), "tube_radius_excessive");
}

#[test]
fn non_positive_chart_box_is_refused() {
    let enclosure = exact_line_enclosure();
    assert_eq!(
        approximate_span::<2>(&enclosure, 0.0).expect_err("zero half-width"),
        ApproxRefusal::DegenerateChartBox
    );
    assert_eq!(
        approximate_span::<2>(&enclosure, -1.0).expect_err("negative half-width"),
        ApproxRefusal::DegenerateChartBox
    );
    assert_eq!(
        ApproxRefusal::DegenerateChartBox.code(),
        "degenerate_chart_box"
    );
}

// ---------------------------------------------------------------------------
// Tightness telemetry: the per-fixture max radius and true error ratio the
// packet's RESULT.json records. Printed with `--nocapture`; asserted finite
// here so the telemetry can never be vacuous.
// ---------------------------------------------------------------------------

#[test]
fn report_radius_ratios() {
    let line = approximate_chart::<2>(&plane_line_spline(), 2, [0.0, 1.0], 10.0)
        .expect("line approximates");
    let curved =
        approximate_chart::<2>(&curved_spline(), 0, [0.0, 1.0], 10.0).expect("curve approximates");
    let curved_true = true_max_error(&curved[0], 0.0, 1.0);
    let curved_ratio = curved[0].max_radius() / curved_true;
    let knot = approximate_chart::<2>(&two_segment_spline(), 0, [0.0, 1.0], 100.0)
        .expect("knot approximates");
    let exact = approximate_span::<2>(&exact_line_enclosure(), 10.0).expect("exact line");

    let telemetry = serde_json::json!({
        "plane_plane_line_exact": {
            "max_radius": exact.max_radius(),
            "exact_zero": exact.radius.is_exact_zero(),
        },
        "plane_plane_line_pipeline": {
            "max_radius": line[0].max_radius(),
            "curvature": line[0].curvature,
        },
        "curved_rational_bezier": {
            "max_radius": curved[0].max_radius(),
            "curvature": curved[0].curvature,
            "true_max_error": curved_true,
            "ratio": curved_ratio,
        },
        "knot_crossing_chart": knot
            .iter()
            .map(|approximant| serde_json::json!({
                "span": approximant.span,
                "segment": approximant.segment,
                "max_radius": approximant.max_radius(),
                "curvature": approximant.curvature,
            }))
            .collect::<Vec<_>>(),
    });

    assert!(line[0].max_radius().is_finite());
    assert!(curved[0].max_radius().is_finite());
    assert!(curved_true > 0.0);
    assert!(curved_ratio.is_finite());

    println!("TRACE_APPROX_TELEMETRY {telemetry}");
}

// ---------------------------------------------------------------------------
// CT-403D: the k = 3 (ORDER = 4) exponent flip. The same four fixtures run on
// the const-generic chain instantiated at the flipped ENCLOSURE_ORDER, plus the
// h -> h/2 convergence measurement that is the exponent-change evidence.
// ---------------------------------------------------------------------------

/// The exact line enclosure at k = 3: the line position hull, the constant first
/// derivative `d`, and derivatives two through four identically zero.
fn exact_line_enclosure_k3() -> DerivativeEnclosure<ENCLOSURE_ORDER> {
    let d = line_direction();
    let position = [hull_of(0.0, d[0]), hull_of(0.0, d[1]), hull_of(0.0, d[2])];
    let first = [[d[0], d[0]], [d[1], d[1]], [d[2], d[2]]];
    let zero = [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]];
    DerivativeEnclosure {
        marching: 2,
        segment: 0,
        span: [0.0, 1.0],
        position,
        derivatives: [first, zero, zero, zero],
    }
}

#[test]
fn k3_plane_plane_line_contact_is_exact() {
    let enclosure = exact_line_enclosure_k3();
    let approximant = approximate_span::<ENCLOSURE_ORDER>(&enclosure, 10.0)
        .expect("the exact line must approximate");

    assert!(
        approximant.radius.is_exact_zero(),
        "the exact remainder must stay [0, 0] at k = 3, got {:?}",
        approximant.radius.interval
    );
    assert_eq!(approximant.radius.interval, [0.0, 0.0]);
    assert_eq!(approximant.degree(), 3);

    // The order-3 Taylor coefficients reduce to the line's anchor and direction.
    assert_eq!(approximant.coefficients[0], [0.5, -0.5, 0.5]);
    assert_eq!(approximant.coefficients[1], [1.0, -1.0, 1.0]);
    assert_eq!(approximant.coefficients[2], [0.0, 0.0, 0.0]);
    assert_eq!(approximant.coefficients[3], [0.0, 0.0, 0.0]);

    let d = line_direction();
    for step in 0..=8 {
        let s = step as f64 / 8.0;
        let expected = [s * d[0], s * d[1], s * d[2]];
        assert!(
            distance(approximant.evaluate(s), expected) < 1.0e-12,
            "the k = 3 approximant is not the line at s = {s}"
        );
        assert_eq!(approximant.radius_at(s), 0.0);
        assert!(approximant.contains_point(s, expected));
    }
    assert_eq!(approximant.max_radius(), 0.0);
}

#[test]
fn k3_plane_plane_line_pipeline_is_at_the_rounding_floor() {
    let spline = plane_line_spline();
    let approximants = approximate_chart::<ENCLOSURE_ORDER>(&spline, 2, [0.0, 1.0], 10.0)
        .expect("the line pipeline must approximate");
    assert_eq!(approximants.len(), 1);
    let approximant = &approximants[0];

    let d = line_direction();
    for step in 0..=8 {
        let s = step as f64 / 8.0;
        let expected = [s * d[0], s * d[1], s * d[2]];
        assert!(
            distance(approximant.evaluate(s), expected) < 1.0e-9,
            "the k = 3 pipeline approximant is not the line at s = {s}"
        );
    }
    assert!(
        approximant.max_radius() < 1.0e-9,
        "the k = 3 line radius must be at the rounding floor, got {}",
        approximant.max_radius()
    );
}

#[test]
fn k3_curved_contact_remainder_contains_and_is_tight() {
    let spline = curved_spline();
    let approximants = approximate_chart::<ENCLOSURE_ORDER>(&spline, 0, [0.0, 1.0], 10.0)
        .expect("the curve must approximate");
    assert_eq!(approximants.len(), 1);
    let approximant = &approximants[0];

    let true_max = true_max_error(approximant, 0.0, 1.0);
    assert!(true_max > 0.0, "the fixture must be genuinely curved");

    assert!(
        approximant.max_radius() + 1.0e-12 >= true_max,
        "the k = 3 certified bound {} must contain the true max error {true_max}",
        approximant.max_radius()
    );
    assert!(
        approximant.max_radius() <= 10.0 * true_max,
        "the k = 3 certified bound {} must be within 10x of the true max error {true_max}",
        approximant.max_radius()
    );
    assert!(approximant.radius.contains(true_max));
}

#[test]
fn k3_knot_crossing_chart_splits_and_no_radius_spans_a_knot() {
    let spline = two_segment_spline();
    let approximants = approximate_chart::<ENCLOSURE_ORDER>(&spline, 0, [0.0, 1.0], 100.0)
        .expect("the knot-crossing chart must approximate");
    assert_eq!(approximants.len(), 2, "one approximant per segment");
    assert_eq!(approximants[0].span, [0.0, 0.5]);
    assert_eq!(approximants[0].segment, 0);
    assert_eq!(approximants[1].span, [0.5, 1.0]);
    assert_eq!(approximants[1].segment, 1);

    for approximant in &approximants {
        assert_eq!(approximant.radius.span, approximant.span);
        assert!(
            !spans_a_knot(approximant.radius.span, &spline.knots),
            "a k = 3 radius field spans the knot: {:?}",
            approximant.radius.span
        );
    }

    let partial = approximate_chart::<ENCLOSURE_ORDER>(&spline, 0, [0.25, 0.75], 100.0)
        .expect("the partial k = 3 chart must approximate");
    assert_eq!(partial.len(), 2);
    assert_eq!(partial[0].span, [0.25, 0.5]);
    assert_eq!(partial[1].span, [0.5, 0.75]);
    for approximant in &partial {
        assert!(!spans_a_knot(approximant.radius.span, &spline.knots));
    }
}

#[test]
fn k3_approximants_are_deterministic() {
    let splines = [plane_line_spline(), two_segment_spline(), curved_spline()];

    for spline in &splines {
        let first =
            approximate_chart::<ENCLOSURE_ORDER>(spline, 0, [0.0, 1.0], 100.0).expect("first");
        let second =
            approximate_chart::<ENCLOSURE_ORDER>(spline, 0, [0.0, 1.0], 100.0).expect("second");
        assert_eq!(first, second, "k = 3 approximants must match bit for bit");

        let first_json = serde_json::to_string(&first).expect("first serializes");
        let second_json = serde_json::to_string(&second).expect("second serializes");
        assert_eq!(
            first_json, second_json,
            "serialized k = 3 approximants must match"
        );
    }
}

#[test]
fn k3_excessive_radius_is_refused() {
    let spline = curved_spline();
    let refusal = approximate_chart::<ENCLOSURE_ORDER>(&spline, 0, [0.4, 0.6], 1.0e-6)
        .expect_err("a radius beyond the chart box must refuse at k = 3");
    assert_eq!(refusal, ApproxRefusal::TubeRadiusExcessive);
    assert_eq!(refusal.code(), "tube_radius_excessive");
}

/// The largest certified radius of the `ORDER` chart approximant when the
/// fixture span `[0, 1]` is split into `subdivisions` equal sub-intervals.
fn chart_max_radius<const ORDER: usize>(spline: &RationalSpline, subdivisions: usize) -> f64 {
    let mut worst = 0.0f64;
    for index in 0..subdivisions {
        let lo = index as f64 / subdivisions as f64;
        let hi = (index + 1) as f64 / subdivisions as f64;
        let approximants = approximate_chart::<ORDER>(spline, 0, [lo, hi], 1.0e9)
            .expect("the sub-interval must approximate");
        for approximant in &approximants {
            worst = worst.max(approximant.max_radius());
        }
    }
    worst
}

#[test]
fn k3_curved_radius_converges_as_fourth_order() {
    let spline = curved_spline();
    let k1_h = chart_max_radius::<2>(&spline, 1);
    let k1_half = chart_max_radius::<2>(&spline, 2);
    let k3_h = chart_max_radius::<ENCLOSURE_ORDER>(&spline, 1);
    let k3_half = chart_max_radius::<ENCLOSURE_ORDER>(&spline, 2);
    let ratio_k1 = k1_h / k1_half;
    let ratio_k3 = k3_h / k3_half;

    assert!(
        ratio_k3 >= 8.0,
        "k = 3 must shrink at least 8x per halving (O(h^4)), got {ratio_k3}"
    );
    assert!(
        ratio_k3 >= 2.0 * ratio_k1,
        "k = 3 ({ratio_k3}) must be strictly tighter than k = 1 ({ratio_k1})"
    );
    assert!(
        ratio_k1 >= 2.0,
        "k = 1 must show a real O(h^2) reduction, got {ratio_k1}"
    );

    let k3_span = approximate_chart::<ENCLOSURE_ORDER>(&spline, 0, [0.0, 1.0], 1.0e9)
        .expect("the k = 3 span must approximate");
    let k3_true_max = true_max_error(&k3_span[0], 0.0, 1.0);
    let k3_tightness = k3_span[0].max_radius() / k3_true_max;

    let telemetry = serde_json::json!({
        "fixture": "curved_rational_bezier",
        "k1": {
            "order": 2,
            "radius_h": k1_h,
            "radius_half": k1_half,
            "ratio": ratio_k1,
        },
        "k3": {
            "order": ENCLOSURE_ORDER,
            "radius_h": k3_h,
            "radius_half": k3_half,
            "ratio": ratio_k3,
            "true_max_error": k3_true_max,
            "bound_over_true": k3_tightness,
        },
    });
    println!("TRACE_APPROX_K3_CONVERGENCE {telemetry}");
}
