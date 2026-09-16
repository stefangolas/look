//! CT-403C-TUBE-FLUX-BOUND required suite — P11: the tube flux bound
//! (spec eq. 12).
//!
//! The harness under test is `truck123d/src/atlas/trace_tube.rs`. The CT-000
//! spine (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this
//! Wave-4 leaf, and the packet's `write_allow` covers only the module and this
//! suite, so no module-registration edit is made (the landed `atlas_trace_approx`
//! pattern). The suite compiles `contract.rs`, `trace_deriv.rs`,
//! `trace_approx.rs` and `trace_tube.rs` directly with `#[path]` and re-exports
//! them under an `atlas` module so the modules' `crate::atlas::...` paths resolve
//! exactly as they will once a later integration packet registers it.
//!
//! The suite pins the packet's four obligations:
//!
//! (a) a plane-plane line contact with a zero CT-403b tube radius: the certified
//!     flux bound is exactly `[0, 0]` — outward rounding must not lift zero;
//! (b) a curved rational Bezier contact: the certified bound contains the
//!     hand-derived nominal tube flux and is within 10x of it (tightness);
//! (c) a fat-tube adversarial fixture: the typed `TubeBudgetExceeded` fires at
//!     the configured budget;
//! (d) determinism: bit-for-bit identical bounds on repeated runs.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/trace_deriv.rs"]
pub mod trace_deriv;

#[path = "../src/atlas/trace_approx.rs"]
pub mod trace_approx;

#[path = "../src/atlas/trace_tube.rs"]
pub mod trace_tube;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract.rs` symbols this suite pulls in.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
        }
    }
    pub use crate::{contract, trace_approx, trace_deriv, trace_tube};
}

use atlas::trace_approx::{ChartApproximant, ENCLOSURE_ORDER, TubeRadius, approximate_span};
use atlas::trace_deriv::{
    DerivativeEnclosure, RationalSegment, RationalSpline, enclose_chart_derivatives,
};
use atlas::trace_tube::{
    NormalEnclosure, SurfaceElement, TubeFluxRefusal, TubeFluxSpan, bound_span, bound_spans,
    surface_element,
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

/// The outward-free hull `[min(a, b), max(a, b)]`.
fn hull_of(a: f64, b: f64) -> [f64; 2] {
    [a.min(b), a.max(b)]
}

/// The degenerate enclosure of a point vector.
fn point_vec(value: [f64; 3]) -> [[f64; 2]; 3] {
    [
        [value[0], value[0]],
        [value[1], value[1]],
        [value[2], value[2]],
    ]
}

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

/// The curved contact spline (one rational quadratic segment) from CT-403b:
/// control points `(0,0,0), (1,1,0), (2,0,0)`, weights `(1, 2, 1)`.
fn curved_spline() -> RationalSpline {
    let segment = RationalSegment::new(
        vec![[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]],
        vec![1.0, 2.0, 1.0],
    )
    .expect("curved segment");
    RationalSpline::new(vec![segment], vec![0.0, 1.0]).expect("curved spline")
}

/// The derivative `T_k'(s)` of a CT-403b Taylor approximant.
fn approximant_derivative<const ORDER: usize>(
    approximant: &ChartApproximant<ORDER>,
    s: f64,
) -> [f64; 3] {
    let offset = s - approximant.midpoint;
    let mut out = [0.0; 3];
    for order in 1..ORDER {
        let factor = order as f64 * offset.powi(order as i32 - 1);
        for axis in 0..3 {
            out[axis] += approximant.coefficients[order][axis] * factor;
        }
    }
    out
}

/// The true nominal arc length `integral |T_k'(s)| ds` by fine Simpson
/// quadrature (the hand-derived tube-flux reference).
fn nominal_arc_length<const ORDER: usize>(approximant: &ChartApproximant<ORDER>) -> f64 {
    let (lo, hi) = (approximant.span[0], approximant.span[1]);
    let steps = 20_000usize;
    let step = (hi - lo) / steps as f64;
    let mut sum = 0.0;
    for index in 0..=steps {
        let s = lo + index as f64 * step;
        let derivative = approximant_derivative(approximant, s);
        let speed = (derivative[0] * derivative[0]
            + derivative[1] * derivative[1]
            + derivative[2] * derivative[2])
            .sqrt();
        let weight = if index == 0 || index == steps {
            1.0
        } else if index % 2 == 1 {
            4.0
        } else {
            2.0
        };
        sum += weight * speed;
    }
    sum * step / 3.0
}

/// The true analytic tube area `2 L rho + pi rho^2` of the nominal curve.
fn true_tube_area(length: f64, rho: f64) -> f64 {
    2.0 * length * rho + std::f64::consts::PI * rho * rho
}

// ---------------------------------------------------------------------------
// Fixture (a): the plane-plane line contact with a zero tube radius. The
// CT-403b radius field is exactly `[0, 0]`, so the eq.-12 bound must be exactly
// `[0, 0]` and outward rounding must not lift it.
// ---------------------------------------------------------------------------

fn line_span() -> (ChartApproximant<2>, TubeFluxSpan) {
    let enclosure = exact_line_enclosure();
    let approximant = approximate_span::<2>(&enclosure, 10.0).expect("line approximant");
    let surface = surface_element(&approximant).expect("line surface element");
    let input = TubeFluxSpan {
        span: approximant.span,
        radius: approximant.radius,
        ambient_flux: point_vec([0.0, 0.0, 1.0]),
        normal: NormalEnclosure::point([0.0, 0.0, 1.0]),
        surface_element: surface,
        selector_diameter: 2.0,
    };
    (approximant, input)
}

#[test]
fn zero_tube_radius_bound_is_exact() {
    let (approximant, input) = line_span();
    assert!(
        approximant.radius.is_exact_zero(),
        "fixture radius must be zero"
    );

    let bound = bound_span(&input, 1.0).expect("a zero tube must bound");
    assert!(
        bound.is_exact_zero(),
        "the zero-radius bound must be exactly [0, 0], got {:?}",
        bound.bound
    );
    assert_eq!(bound.bound, [0.0, 0.0]);
    assert_eq!(bound.radius, 0.0);
    assert_eq!(bound.strip, 0.0);
    assert_eq!(bound.cap, 0.0);
    assert_eq!(bound.tube_area, 0.0);
    assert_eq!(bound.headroom, 1.0);
}

// ---------------------------------------------------------------------------
// Fixture (b): the curved rational Bezier contact. The true value is the
// hand-derived nominal tube flux `S * M * (2 L rho + pi rho^2)`; the certified
// bound must contain it and be within 10x.
// ---------------------------------------------------------------------------

fn curved_span() -> (ChartApproximant<2>, TubeFluxSpan) {
    let spline = curved_spline();
    let enclosures =
        enclose_chart_derivatives::<2>(&spline, 0, [0.0, 1.0]).expect("curved enclosures");
    assert_eq!(enclosures.len(), 1);
    let approximant = approximate_span::<2>(&enclosures[0], 10.0).expect("curved approximant");
    let surface = surface_element(&approximant).expect("curved surface element");
    let input = TubeFluxSpan {
        span: approximant.span,
        radius: approximant.radius,
        ambient_flux: point_vec([0.0, 0.0, 1.0]),
        normal: NormalEnclosure::point([0.0, 0.0, 1.0]),
        surface_element: surface,
        selector_diameter: 2.0,
    };
    (approximant, input)
}

#[test]
fn curved_contact_bound_contains_and_is_tight() {
    let (approximant, input) = curved_span();
    let bound = bound_span(&input, 1.0e9).expect("the curve must bound");

    let rho = approximant.radius.max();
    assert!(rho > 0.0, "the curved fixture must have a positive radius");
    let true_length = nominal_arc_length(&approximant);
    assert!(true_length > 0.0);
    // S = 2, M = 1 (the planar curve's constant unit normal against the
    // ambient flux), so the true flux is twice the true tube area.
    let true_flux = 2.0 * true_tube_area(true_length, rho);

    assert!(
        bound.upper() + 1.0e-12 >= true_flux,
        "the certified bound {} must contain the true flux {true_flux}",
        bound.upper()
    );
    assert!(
        bound.upper() <= 10.0 * true_flux,
        "the certified bound {} must be within 10x of the true flux {true_flux}",
        bound.upper()
    );
    assert!(bound.contains(true_flux));

    // The surface element is the nominal curve's: its anchor is the order-1
    // Taylor coefficient (the nominal derivative at the midpoint), and its
    // derivative remainder is zero for the order-1 (linear) approximant.
    assert!(input.surface_element.midpoint > 0.0);
    assert_eq!(input.surface_element.derivative, 0.0);
}

// ---------------------------------------------------------------------------
// Fixture (c): the fat-tube adversarial fixture. A tube whose bound exceeds the
// configured residual budget refuses the typed `TubeBudgetExceeded`.
// ---------------------------------------------------------------------------

fn fat_tube_span() -> TubeFluxSpan {
    TubeFluxSpan {
        span: [0.0, 1.0],
        radius: TubeRadius {
            span: [0.0, 1.0],
            interval: [0.0, 100.0],
        },
        ambient_flux: point_vec([0.0, 0.0, 1.0]),
        normal: NormalEnclosure::point([0.0, 0.0, 1.0]),
        surface_element: SurfaceElement {
            midpoint: 1.0,
            derivative: 0.0,
            enclosure: [1.0, 1.0],
        },
        selector_diameter: 2.0,
    }
}

#[test]
fn fat_tube_exceeds_budget() {
    let input = fat_tube_span();
    let refusal = bound_span(&input, 1.0).expect_err("a fat tube must refuse");
    match refusal {
        TubeFluxRefusal::TubeBudgetExceeded { bound, budget } => {
            assert!(bound > budget, "bound {bound} must exceed budget {budget}");
            assert!(bound > 1.0e4, "the fat-tube bound must be large");
            assert_eq!(budget, 1.0);
        }
        other => panic!("wrong refusal: {other:?}"),
    }
    assert_eq!(refusal.code(), "tube_budget_exceeded");

    // The same tube under a generous budget is absorbed, with positive headroom.
    let bound = bound_span(&input, 1.0e9).expect("a generous budget absorbs the tube");
    assert!(bound.headroom > 0.0);
    assert!(bound.upper() <= 1.0e9);
}

#[test]
fn malformed_inputs_are_refused() {
    let mut input = fat_tube_span();
    input.span = [1.0, 0.0];
    assert_eq!(
        bound_span(&input, 1.0e12).expect_err("reversed span"),
        TubeFluxRefusal::DegenerateSpan
    );

    let mut input = fat_tube_span();
    input.radius.interval = [-1.0, 100.0];
    assert_eq!(
        bound_span(&input, 1.0e12).expect_err("negative radius"),
        TubeFluxRefusal::NegativeRadius
    );

    let mut input = fat_tube_span();
    input.selector_diameter = 3.0;
    assert_eq!(
        bound_span(&input, 1.0e12).expect_err("bad selector"),
        TubeFluxRefusal::SelectorDiameterUncertified
    );

    let mut input = fat_tube_span();
    input.ambient_flux = point_vec([f64::INFINITY, 0.0, 1.0]);
    assert_eq!(
        bound_span(&input, 1.0e12).expect_err("non-finite flux"),
        TubeFluxRefusal::NonFiniteEnclosure
    );
}

// ---------------------------------------------------------------------------
// Fixture (d): determinism — bit-for-bit identical bounds on repeats.
// ---------------------------------------------------------------------------

#[test]
fn bounds_are_deterministic() {
    let inputs = [line_span().1, curved_span().1, fat_tube_span()];
    for input in &inputs {
        let first = bound_span(input, 1.0e9).expect("first");
        let second = bound_span(input, 1.0e9).expect("second");
        assert_eq!(first, second, "bounds must match bit for bit");

        let first_json = serde_json::to_string(&first).expect("first serializes");
        let second_json = serde_json::to_string(&second).expect("second serializes");
        assert_eq!(first_json, second_json, "serialized bounds must match");
    }

    let spans = [line_span().1, curved_span().1];
    let batch = bound_spans(&spans, 1.0e9).expect("batch");
    assert_eq!(batch.len(), 2);
    assert_eq!(batch[0], bound_span(&spans[0], 1.0e9).expect("single"));
    assert_eq!(batch[1], bound_span(&spans[1], 1.0e9).expect("single"));
}

// ---------------------------------------------------------------------------
// Tightness telemetry: the per-fixture bound/true ratios and budget headroom
// the packet's RESULT.json records. Printed with `--nocapture`; asserted finite
// here so the telemetry can never be vacuous.
// ---------------------------------------------------------------------------

#[test]
fn report_bound_ratios() {
    let (_, line_input) = line_span();
    let line_bound = bound_span(&line_input, 1.0).expect("line bound");

    let (curved_approximant, curved_input) = curved_span();
    let budget = 1.0e9;
    let curved_bound = bound_span(&curved_input, budget).expect("curved bound");
    let rho = curved_approximant.radius.max();
    let true_length = nominal_arc_length(&curved_approximant);
    let true_flux = 2.0 * true_tube_area(true_length, rho);
    let ratio = curved_bound.upper() / true_flux;

    let fat_input = fat_tube_span();
    let fat_bound = bound_span(&fat_input, 1.0e9).expect("fat bound");
    let fat_refusal = bound_span(&fat_input, 1.0).expect_err("fat refusal");

    assert!(line_bound.is_exact_zero());
    assert!(ratio.is_finite() && ratio >= 1.0);
    assert!(curved_bound.headroom > 0.0);
    assert!(fat_bound.headroom > 0.0);

    let telemetry = serde_json::json!({
        "plane_plane_line_zero_radius": {
            "bound": line_bound.bound,
            "exact_zero": line_bound.is_exact_zero(),
            "budget": line_bound.budget,
            "headroom": line_bound.headroom,
        },
        "curved_rational_bezier": {
            "radius": rho,
            "arc_length_bound": curved_bound.arc_length,
            "arc_length_true": true_length,
            "flux_density": curved_bound.flux_density,
            "bound": curved_bound.bound,
            "true_flux": true_flux,
            "bound_over_true": ratio,
            "budget": budget,
            "headroom": curved_bound.headroom,
        },
        "fat_tube": {
            "bound": fat_bound.upper(),
            "budget": 1.0,
            "refusal": fat_refusal.code(),
        },
    });
    println!("TRACE_TUBE_TELEMETRY {telemetry}");
}

// ---------------------------------------------------------------------------
// CT-403D: the k = 3 (ORDER = 4) exponent flip. The CT-403c budget fixtures
// re-run on the const-generic chain at the flipped ENCLOSURE_ORDER, plus the
// h -> h/2 convergence measurement of the certified tube radius and bound.
// ---------------------------------------------------------------------------

/// The exact line enclosure at k = 3 (derivatives two through four zero).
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

fn line_span_k3() -> (ChartApproximant<ENCLOSURE_ORDER>, TubeFluxSpan) {
    let enclosure = exact_line_enclosure_k3();
    let approximant =
        approximate_span::<ENCLOSURE_ORDER>(&enclosure, 10.0).expect("line approximant");
    let surface = surface_element(&approximant).expect("line surface element");
    let input = TubeFluxSpan {
        span: approximant.span,
        radius: approximant.radius,
        ambient_flux: point_vec([0.0, 0.0, 1.0]),
        normal: NormalEnclosure::point([0.0, 0.0, 1.0]),
        surface_element: surface,
        selector_diameter: 2.0,
    };
    (approximant, input)
}

fn curved_span_k3() -> (ChartApproximant<ENCLOSURE_ORDER>, TubeFluxSpan) {
    let spline = curved_spline();
    let enclosures = enclose_chart_derivatives::<ENCLOSURE_ORDER>(&spline, 0, [0.0, 1.0])
        .expect("curved enclosures");
    assert_eq!(enclosures.len(), 1);
    let approximant =
        approximate_span::<ENCLOSURE_ORDER>(&enclosures[0], 10.0).expect("curved approximant");
    let surface = surface_element(&approximant).expect("curved surface element");
    let input = TubeFluxSpan {
        span: approximant.span,
        radius: approximant.radius,
        ambient_flux: point_vec([0.0, 0.0, 1.0]),
        normal: NormalEnclosure::point([0.0, 0.0, 1.0]),
        surface_element: surface,
        selector_diameter: 2.0,
    };
    (approximant, input)
}

#[test]
fn k3_zero_tube_radius_bound_is_exact() {
    let (approximant, input) = line_span_k3();
    assert!(
        approximant.radius.is_exact_zero(),
        "fixture radius must stay zero at k = 3"
    );

    let bound = bound_span(&input, 1.0).expect("a zero tube must bound");
    assert!(
        bound.is_exact_zero(),
        "the k = 3 zero-radius bound must be exactly [0, 0], got {:?}",
        bound.bound
    );
    assert_eq!(bound.bound, [0.0, 0.0]);
    assert_eq!(bound.radius, 0.0);
    assert_eq!(bound.strip, 0.0);
    assert_eq!(bound.cap, 0.0);
    assert_eq!(bound.tube_area, 0.0);
    assert_eq!(bound.headroom, 1.0);
}

#[test]
fn k3_curved_contact_bound_contains_and_is_tight() {
    let (approximant, input) = curved_span_k3();
    let bound = bound_span(&input, 1.0e9).expect("the k = 3 curve must bound");

    let rho = approximant.radius.max();
    assert!(rho > 0.0, "the curved fixture must have a positive radius");
    let true_length = nominal_arc_length(&approximant);
    assert!(true_length > 0.0);
    let true_flux = 2.0 * true_tube_area(true_length, rho);

    assert!(
        bound.upper() + 1.0e-12 >= true_flux,
        "the k = 3 certified bound {} must contain the true flux {true_flux}",
        bound.upper()
    );
    assert!(
        bound.upper() <= 10.0 * true_flux,
        "the k = 3 certified bound {} must be within 10x of the true flux {true_flux}",
        bound.upper()
    );
    assert!(bound.contains(true_flux));

    // At k = 3 the surface element carries a genuine derivative remainder
    // (the order-2 and order-3 Taylor coefficients are nonzero).
    assert!(input.surface_element.midpoint > 0.0);
    assert!(input.surface_element.derivative > 0.0);
}

#[test]
fn k3_budget_fixtures_pass() {
    // The CT-403c curved budget fixture at k = 3: the certified bound still
    // fits the 1e9 residual budget with positive headroom.
    let (curved_approximant, curved_input) = curved_span_k3();
    let budget = 1.0e9;
    let curved_bound =
        bound_span(&curved_input, budget).expect("the k = 3 curve must fit the CT-403c budget");
    let rho = curved_approximant.radius.max();
    let true_flux = 2.0 * true_tube_area(nominal_arc_length(&curved_approximant), rho);
    assert!(curved_bound.headroom > 0.0);
    assert!(curved_bound.contains(true_flux));

    // The order-independent fat-tube adversarial fixture still refuses the
    // tight budget and is absorbed by the generous one.
    let fat = fat_tube_span();
    let refusal = bound_span(&fat, 1.0).expect_err("the fat tube must still refuse");
    assert_eq!(refusal.code(), "tube_budget_exceeded");
    let absorbed = bound_span(&fat, 1.0e9).expect("a generous budget absorbs the fat tube");
    assert!(absorbed.headroom > 0.0);
}

#[test]
fn k3_bounds_are_deterministic() {
    let inputs = [line_span_k3().1, curved_span_k3().1, fat_tube_span()];
    for input in &inputs {
        let first = bound_span(input, 1.0e9).expect("first");
        let second = bound_span(input, 1.0e9).expect("second");
        assert_eq!(first, second, "k = 3 bounds must match bit for bit");

        let first_json = serde_json::to_string(&first).expect("first serializes");
        let second_json = serde_json::to_string(&second).expect("second serializes");
        assert_eq!(
            first_json, second_json,
            "serialized k = 3 bounds must match"
        );
    }
}

/// The largest certified tube radius and flux bound of the `ORDER` chain when
/// the fixture span `[0, 1]` is split into `subdivisions` equal sub-intervals.
fn curved_bound_at<const ORDER: usize>(spline: &RationalSpline, subdivisions: usize) -> (f64, f64) {
    let mut worst_radius = 0.0f64;
    let mut worst_bound = 0.0f64;
    for index in 0..subdivisions {
        let lo = index as f64 / subdivisions as f64;
        let hi = (index + 1) as f64 / subdivisions as f64;
        let enclosures =
            enclose_chart_derivatives::<ORDER>(spline, 0, [lo, hi]).expect("sub-interval encloses");
        for enclosure in &enclosures {
            let approximant =
                approximate_span::<ORDER>(enclosure, 1.0e9).expect("sub-interval approximates");
            let surface = surface_element(&approximant).expect("sub-interval surface element");
            let input = TubeFluxSpan {
                span: approximant.span,
                radius: approximant.radius,
                ambient_flux: point_vec([0.0, 0.0, 1.0]),
                normal: NormalEnclosure::point([0.0, 0.0, 1.0]),
                surface_element: surface,
                selector_diameter: 2.0,
            };
            let bound = bound_span(&input, 1.0e12).expect("sub-interval bounds");
            worst_radius = worst_radius.max(approximant.max_radius());
            worst_bound = worst_bound.max(bound.upper());
        }
    }
    (worst_radius, worst_bound)
}

#[test]
fn k3_tube_radius_converges_as_fourth_order() {
    let spline = curved_spline();
    let (radius_k1_h, bound_k1_h) = curved_bound_at::<2>(&spline, 1);
    let (radius_k1_half, bound_k1_half) = curved_bound_at::<2>(&spline, 2);
    let (radius_k3_h, bound_k3_h) = curved_bound_at::<ENCLOSURE_ORDER>(&spline, 1);
    let (radius_k3_half, bound_k3_half) = curved_bound_at::<ENCLOSURE_ORDER>(&spline, 2);
    let radius_ratio_k1 = radius_k1_h / radius_k1_half;
    let radius_ratio_k3 = radius_k3_h / radius_k3_half;
    let bound_ratio_k3 = bound_k3_h / bound_k3_half;

    assert!(
        radius_ratio_k3 >= 8.0,
        "the k = 3 tube radius must shrink at least 8x per halving (O(h^4)), got {radius_ratio_k3}"
    );
    assert!(
        radius_ratio_k3 >= 2.0 * radius_ratio_k1,
        "k = 3 ({radius_ratio_k3}) must be strictly tighter than k = 1 ({radius_ratio_k1})"
    );
    assert!(
        radius_ratio_k1 >= 2.0,
        "k = 1 must show a real O(h^2) reduction, got {radius_ratio_k1}"
    );
    assert!(
        bound_ratio_k3 >= 8.0,
        "the k = 3 tube bound must also shrink at least 8x per halving, got {bound_ratio_k3}"
    );

    let (k3_approximant, k3_input) = curved_span_k3();
    let k3_bound = bound_span(&k3_input, 1.0e12).expect("the k = 3 full-span bound");
    let k3_true_flux = 2.0
        * true_tube_area(
            nominal_arc_length(&k3_approximant),
            k3_approximant.radius.max(),
        );
    let k3_bound_over_true = k3_bound.upper() / k3_true_flux;

    let telemetry = serde_json::json!({
        "fixture": "curved_rational_bezier_tube",
        "k1": {
            "order": 2,
            "radius_h": radius_k1_h,
            "radius_half": radius_k1_half,
            "radius_ratio": radius_ratio_k1,
            "bound_h": bound_k1_h,
            "bound_half": bound_k1_half,
        },
        "k3": {
            "order": ENCLOSURE_ORDER,
            "radius_h": radius_k3_h,
            "radius_half": radius_k3_half,
            "radius_ratio": radius_ratio_k3,
            "bound_h": bound_k3_h,
            "bound_half": bound_k3_half,
            "bound_ratio": bound_ratio_k3,
            "full_span_true_flux": k3_true_flux,
            "bound_over_true": k3_bound_over_true,
        },
    });
    println!("TRACE_TUBE_K3_CONVERGENCE {telemetry}");
}
