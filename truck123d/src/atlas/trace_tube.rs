//! CT-403C-TUBE-FLUX-BOUND — P11: the tube flux bound (spec eq. 12).
//!
//! Build-spec Wave 4, tube tranche. Normative theory:
//! `docs/CONTACT_ATLAS_SPEC.md` §11 (tube area and selector uncertainty,
//! Theorem 15 / equation (12)) and §19 P11 ("prove the flux supremum `M_i`,
//! selector diameter `S_i`, and geometric tube-area bound used in (12)"). The
//! theory gap is `docs/THEORY_GAPS_ADMISSION_CONTACT.md`.
//!
//! # The obligation
//!
//! CT-403b certifies, per knot-free chart sub-interval, a Taylor approximant of
//! the contact curve and a tube radius field `rho_i` such that the true contact
//! arc lies in `Tube(c_tilde_i, rho_i)`. This module consumes that radius field
//! and bounds the flux contribution of the region the certified tube could
//! POSSIBLY cover — the eq.-12 ambiguity `w_i` that lets an UNRESOLVED tube be
//! safely bounded instead of subdivided forever:
//!
//! ```text
//! w_i <= S_i M_i (2 L_i rho_i + pi rho_i^2).                (12)
//! ```
//!
//! The bound is an UPPER bound only (pre-made judgement 2): the tube's exact
//! flux is never computed here. The bound's consumer (the scheduler / CT-210 /
//! CT-310 integration) decides whether the residual budget absorbs it. A bound
//! exceeding the caller's residual budget refuses
//! [`TubeFluxRefusal::TubeBudgetExceeded`] for that sub-interval — typed, never
//! silently absorbed (pre-made judgement 3).
//!
//! # The three certified inputs (pre-made judgement 1)
//!
//! * **The CT-403b radius field** ([`TubeRadius`]): the tube half-width
//!   envelope `rho_i` is its upper endpoint; a zero radius is exactly zero and
//!   must not be lifted by outward rounding.
//! * **The certified outward normal enclosure** ([`NormalEnclosure`], from the
//!   CT-000 residual model): the per-axis interval enclosure of the patch's
//!   outward unit normal `n_hat` over the sub-interval. Together with the
//!   ambient flux enclosure `Phi_ambient` it gives the outward-rounded interval
//!   enclosure of `|Phi_ambient . n_hat|`; the flux supremum `M_i` is that
//!   enclosure's largest magnitude.
//! * **The surface element enclosure along the tube** ([`SurfaceElement`]):
//!   the nominal surface element `|c_tilde'(m)|` at the sub-interval midpoint
//!   and a certified enclosure of its parameter derivative `|c_tilde''|` over
//!   the span. The nominal arc length `L_i` is the midpoint-rule quadrature
//!
//!   ```text
//!   L_i <= |c_tilde'(m)| h_i + sup |c_tilde''| h_i^2 / 4,
//!   ```
//!
//!   with the certified remainder supplied by the derivative enclosure — the
//!   same midpoint-anchor / derivative-remainder pattern as CT-403b.
//!
//! Every product is outward-rounded, and an exact-zero factor keeps the whole
//! bound exactly `[0, 0]` (outward rounding must not lift a zero bound).
//!
//! # Order
//!
//! The module is const-generic over the CT-403b approximant's `ORDER = k + 1`.
//! CT-403c landed the bound on the `k = 1` (`ORDER = 2`) chain; CT-403d flips
//! the chain's [`crate::atlas::trace_approx::ENCLOSURE_ORDER`] constant to
//! `k = 3` (`ORDER = 4`). The eq.-12 bound inherits the radius field, so it
//! shrinks with the `O(h^4)` of the `k = 3` remainder as the span is refined;
//! at a fixed coarse span the larger `(k+1)`-th derivative constant can make the
//! `k = 3` bound the wider of the two, which the curved fixture records.
//!
//! # Module registration
//!
//! The CT-000 spine (`truck123d/src/atlas/mod.rs`) is frozen and does not
//! declare this Wave-4 leaf; the packet's `write_allow` covers only this module
//! and its suite, so no module-registration edit is made (the CT-403a / CT-403b
//! precedent). The suite compiles `contract.rs`, `trace_deriv.rs`,
//! `trace_approx.rs` and this file directly with `#[path]`.

use serde::{Deserialize, Serialize};

use crate::atlas::contract::{interval_add, next_down, next_up};
use crate::atlas::trace_approx::{ChartApproximant, TubeRadius};

/// A closed interval `[lo, hi]`, `lo <= hi`.
pub type Interval = [f64; 2];

/// An interval triple: one interval per coordinate.
pub type Vec3 = [Interval; 3];

/// The rational upper bound `355/113 > pi`, so the geometric area factor stays
/// an exact, outward-rounded f64 envelope.
fn pi_upper() -> f64 {
    355.0 / 113.0
}

// ---------------------------------------------------------------------------
// Refusals.
// ---------------------------------------------------------------------------

/// Why a tube flux bound could not be certified for a sub-interval.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TubeFluxRefusal {
    /// The sub-interval span is non-finite or reversed.
    DegenerateSpan,
    /// An input enclosure carries a non-finite endpoint; nothing is certified.
    NonFiniteEnclosure,
    /// The radius envelope is negative or not a finite length.
    NegativeRadius,
    /// The selector diameter is outside `[0, 2]`.
    SelectorDiameterUncertified,
    /// The approximant has no derivative to build a surface element from.
    InsufficientOrder,
    /// The certified bound exceeds the caller's residual budget: the scheduler
    /// must subdivide or refuse, never silently absorb it.
    TubeBudgetExceeded {
        /// The certified bound `w_i`.
        bound: f64,
        /// The caller's residual budget.
        budget: f64,
    },
}

impl TubeFluxRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            TubeFluxRefusal::DegenerateSpan => "degenerate_span",
            TubeFluxRefusal::NonFiniteEnclosure => "non_finite_enclosure",
            TubeFluxRefusal::NegativeRadius => "negative_radius",
            TubeFluxRefusal::SelectorDiameterUncertified => "selector_diameter_uncertified",
            TubeFluxRefusal::InsufficientOrder => "insufficient_order",
            TubeFluxRefusal::TubeBudgetExceeded { .. } => "tube_budget_exceeded",
        }
    }
}

// ---------------------------------------------------------------------------
// The input model.
// ---------------------------------------------------------------------------

/// The certified outward-normal enclosure of a patch over one chart
/// sub-interval (the CT-000 residual model's normal evidence).
///
/// `normal` is the per-axis interval enclosure of the outward unit normal
/// `n_hat`. It is the input to the flux-density enclosure; the module never
/// re-derives the normal.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalEnclosure {
    /// The per-axis enclosure of the outward unit normal.
    pub normal: Vec3,
}

impl NormalEnclosure {
    /// The degenerate enclosure `[n, n]` of a point normal.
    pub fn point(normal: [f64; 3]) -> NormalEnclosure {
        NormalEnclosure {
            normal: [
                [normal[0], normal[0]],
                [normal[1], normal[1]],
                [normal[2], normal[2]],
            ],
        }
    }

    /// Whether every endpoint is finite.
    fn is_finite(self) -> bool {
        self.normal
            .iter()
            .all(|axis| axis[0].is_finite() && axis[1].is_finite())
    }
}

/// The certified surface element (arc-length density) along the tube over one
/// chart sub-interval.
///
/// `midpoint` is the nominal `|c_tilde'(m)|` at the sub-interval midpoint;
/// `derivative` is a certified upper bound on `|c_tilde''|` over the span;
/// `enclosure` is the resulting interval enclosure of `|c_tilde'(t)|`. The
/// midpoint rule with the derivative remainder turns these into the certified
/// arc-length upper bound.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SurfaceElement {
    /// The nominal surface element `|c_tilde'(m)|` at the midpoint.
    pub midpoint: f64,
    /// A certified upper bound on `|c_tilde''|` over the span.
    pub derivative: f64,
    /// The certified enclosure of `|c_tilde'(t)|` over the span.
    pub enclosure: Interval,
}

impl SurfaceElement {
    /// The degenerate zero surface element (no certified length).
    pub fn zero() -> SurfaceElement {
        SurfaceElement {
            midpoint: 0.0,
            derivative: 0.0,
            enclosure: [0.0, 0.0],
        }
    }

    /// Whether the surface element is the exact degenerate `[0, 0]`.
    pub fn is_exact_zero(self) -> bool {
        self.midpoint == 0.0 && self.derivative == 0.0 && self.enclosure == [0.0, 0.0]
    }

    /// Whether every entry is finite.
    fn is_finite(self) -> bool {
        self.midpoint.is_finite()
            && self.derivative.is_finite()
            && self.enclosure[0].is_finite()
            && self.enclosure[1].is_finite()
    }
}

/// The certified inputs of one chart sub-interval's tube flux bound.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TubeFluxSpan {
    /// The knot-free chart-parameter span `[lo, hi]`.
    pub span: [f64; 2],
    /// The CT-403b certified tube radius field.
    pub radius: TubeRadius,
    /// The enclosure of the ambient flux field `Phi_ambient` over the span.
    pub ambient_flux: Vec3,
    /// The patch's certified outward-normal enclosure.
    pub normal: NormalEnclosure,
    /// The certified surface element along the tube.
    pub surface_element: SurfaceElement,
    /// The selector diameter `S_i` in `[0, 2]`.
    pub selector_diameter: f64,
}

impl TubeFluxSpan {
    /// The outward-rounded enclosure of `|Phi_ambient . n_hat|` over the span.
    ///
    /// The dot product is interval-evaluated; the magnitude enclosure's largest
    /// endpoint is the flux supremum `M_i`.
    pub fn flux_density_interval(self) -> Interval {
        let mut accumulator = [0.0, 0.0];
        for axis in 0..3 {
            let product = interval_mul(self.ambient_flux[axis], self.normal.normal[axis]);
            accumulator = interval_add(accumulator, product);
        }
        abs_interval(accumulator)
    }

    /// The certified flux supremum `M_i`.
    pub fn flux_density_upper(self) -> f64 {
        self.flux_density_interval()[1]
    }

    /// Whether every input endpoint is finite.
    fn is_finite(self) -> bool {
        self.span[0].is_finite()
            && self.span[1].is_finite()
            && self.radius.span[0].is_finite()
            && self.radius.span[1].is_finite()
            && self.radius.interval[0].is_finite()
            && self.radius.interval[1].is_finite()
            && self
                .ambient_flux
                .iter()
                .all(|axis| axis[0].is_finite() && axis[1].is_finite())
            && self.normal.is_finite()
            && self.surface_element.is_finite()
            && self.selector_diameter.is_finite()
    }
}

// ---------------------------------------------------------------------------
// The output model.
// ---------------------------------------------------------------------------

/// The certified tube flux bound of one chart sub-interval.
///
/// `bound` is `[0, w_i]`: the bound is one-sided by construction. The
/// components are reported separately so the consumer can see the strip and
/// cap shares and the budget headroom.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TubeFluxBound {
    /// The sub-interval span.
    pub span: [f64; 2],
    /// The tube half-width `rho_i` (the radius envelope's upper endpoint).
    pub radius: f64,
    /// The flux supremum `M_i >= sup |Phi_ambient . n_hat|`.
    pub flux_density: f64,
    /// The certified nominal arc length `L_i`.
    pub arc_length: f64,
    /// The strip term `2 L_i rho_i`.
    pub strip: f64,
    /// The cap term `pi rho_i^2`.
    pub cap: f64,
    /// The tube area `2 L_i rho_i + pi rho_i^2`.
    pub tube_area: f64,
    /// The selector diameter `S_i`.
    pub selector_diameter: f64,
    /// The certified bound interval `[0, w_i]`.
    pub bound: [f64; 2],
    /// The caller's residual budget.
    pub budget: f64,
    /// The remaining budget `budget - w_i` (`>= 0` on success).
    pub headroom: f64,
}

impl TubeFluxBound {
    /// The upper endpoint `w_i` of the certified bound.
    pub fn upper(self) -> f64 {
        self.bound[1]
    }

    /// Whether the certified bound is the exact degenerate `[0, 0]`.
    pub fn is_exact_zero(self) -> bool {
        self.bound[0] == 0.0 && self.bound[1] == 0.0
    }

    /// Whether `value` lies in the certified bound interval.
    pub fn contains(self, value: f64) -> bool {
        self.bound[0] <= value && value <= self.bound[1]
    }
}

// ---------------------------------------------------------------------------
// The entry points.
// ---------------------------------------------------------------------------

/// Bounds the flux contribution of the region one certified tube could cover
/// over a single chart sub-interval (spec eq. 12).
///
/// Returns `[0, w_i]` with
/// `w_i = S_i M_i (2 L_i rho_i + pi rho_i^2)`, all factors outward-rounded. A
/// bound exceeding `budget` refuses
/// [`TubeFluxRefusal::TubeBudgetExceeded`] with the bound and budget attached.
/// Nothing is silently clamped.
pub fn bound_span(input: &TubeFluxSpan, budget: f64) -> Result<TubeFluxBound, TubeFluxRefusal> {
    if !input.is_finite() || budget.is_nan() {
        return Err(TubeFluxRefusal::NonFiniteEnclosure);
    }
    if !(input.span[0] <= input.span[1]) {
        return Err(TubeFluxRefusal::DegenerateSpan);
    }
    if !(input.radius.interval[0] >= 0.0 && input.radius.interval[1] >= 0.0) {
        return Err(TubeFluxRefusal::NegativeRadius);
    }
    if !(0.0..=2.0).contains(&input.selector_diameter) {
        return Err(TubeFluxRefusal::SelectorDiameterUncertified);
    }

    let width = input.span[1] - input.span[0];
    let rho = input.radius.max();
    let flux_density = input.flux_density_upper();
    let surface = input.surface_element;

    // The certified nominal arc length by midpoint quadrature with the
    // derivative remainder: L <= |c'(m)| h + sup|c''| h^2 / 4.
    let arc_length = midpoint_quadrature(surface.midpoint, surface.derivative, width);
    let strip = scale_nonneg(2.0, multiply_nonneg(arc_length, rho));
    let cap = multiply_nonneg(pi_upper(), multiply_nonneg(rho, rho));
    let tube_area = add_nonneg(strip, cap);
    let upper = multiply_nonneg(
        input.selector_diameter,
        multiply_nonneg(flux_density, tube_area),
    );

    if upper > budget {
        return Err(TubeFluxRefusal::TubeBudgetExceeded {
            bound: upper,
            budget,
        });
    }

    Ok(TubeFluxBound {
        span: input.span,
        radius: rho,
        flux_density,
        arc_length,
        strip,
        cap,
        tube_area,
        selector_diameter: input.selector_diameter,
        bound: [0.0, upper],
        budget,
        headroom: budget - upper,
    })
}

/// Bounds the tube flux over every sub-interval in order.
///
/// The first sub-interval whose bound exceeds `budget` refuses
/// [`TubeFluxRefusal::TubeBudgetExceeded`] (pre-made judgement 3); the caller
/// subdivides that sub-interval and retries. The returned bounds are ascending.
pub fn bound_spans(
    inputs: &[TubeFluxSpan],
    budget: f64,
) -> Result<Vec<TubeFluxBound>, TubeFluxRefusal> {
    inputs
        .iter()
        .map(|input| bound_span(input, budget))
        .collect()
}

/// Builds the certified [`SurfaceElement`] of a CT-403b approximant.
///
/// The nominal speed at the midpoint is `|T_k'(m)| = |coefficients[1]|` (the
/// order-1 Taylor coefficient); the derivative remainder is the certified
/// per-axis sup of `T_k''` over the span, obtained from the higher Taylor
/// coefficients — the derivative enclosure's information as carried by the
/// approximant. `ORDER < 2` has no derivative and refuses
/// [`TubeFluxRefusal::InsufficientOrder`].
pub fn surface_element<const ORDER: usize>(
    approximant: &ChartApproximant<ORDER>,
) -> Result<SurfaceElement, TubeFluxRefusal> {
    if ORDER < 2 {
        return Err(TubeFluxRefusal::InsufficientOrder);
    }
    let half = (approximant.midpoint - approximant.span[0])
        .max(approximant.span[1] - approximant.midpoint);
    let mut per_axis = [0.0; 3];
    for order in 2..ORDER {
        let factor = (order * (order - 1)) as f64 * half.powi(order as i32 - 2);
        for axis in 0..3 {
            per_axis[axis] += approximant.coefficients[order][axis].abs() * factor;
        }
    }
    let derivative = euclidean_upper(per_axis);
    let speed = euclidean_norm(approximant.coefficients[1]);
    let spread = if derivative == 0.0 {
        0.0
    } else {
        next_up(derivative * half)
    };
    let enclosure = [(speed - spread).max(0.0), speed + spread];
    Ok(SurfaceElement {
        midpoint: speed,
        derivative,
        enclosure,
    })
}

// ---------------------------------------------------------------------------
// Outward-rounded helpers. An exact zero stays exactly zero.
// ---------------------------------------------------------------------------

/// The outward-rounded interval product `a * b`.
fn interval_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

/// The outward-rounded interval enclosure of `|a|`.
fn abs_interval(a: Interval) -> Interval {
    if a[0] >= 0.0 {
        a
    } else if a[1] <= 0.0 {
        [-a[1], -a[0]]
    } else {
        [0.0, a[0].abs().max(a[1].abs())]
    }
}

/// The outward-rounded product of two non-negative factors; exactly zero when
/// either factor is zero.
fn multiply_nonneg(a: f64, b: f64) -> f64 {
    if a == 0.0 || b == 0.0 {
        0.0
    } else {
        next_up(a * b)
    }
}

/// The outward-rounded scaling of a non-negative value; exactly zero at zero.
fn scale_nonneg(factor: f64, value: f64) -> f64 {
    multiply_nonneg(factor, value)
}

/// The outward-rounded sum of two non-negative values; exactly zero at zero.
fn add_nonneg(a: f64, b: f64) -> f64 {
    if a == 0.0 {
        return b;
    }
    if b == 0.0 {
        return a;
    }
    next_up(a + b)
}

/// The certified midpoint-rule upper bound of `integral |c'(t)| dt` over a span
/// of width `width`, with the derivative remainder from `|c''| <= derivative`:
/// `|c'(m)| width + derivative width^2 / 4`.
fn midpoint_quadrature(midpoint: f64, derivative: f64, width: f64) -> f64 {
    let linear = multiply_nonneg(midpoint, width);
    let remainder = if derivative == 0.0 || width == 0.0 {
        0.0
    } else {
        next_up(derivative * width * width / 4.0)
    };
    add_nonneg(linear, remainder)
}

/// The Euclidean norm of a point vector.
fn euclidean_norm(value: [f64; 3]) -> f64 {
    (value[0] * value[0] + value[1] * value[1] + value[2] * value[2]).sqrt()
}

/// An outward-rounded upper bound on the Euclidean norm of a non-negative
/// component vector. A zero component contributes exactly zero, so an all-zero
/// input yields exactly zero.
fn euclidean_upper(components: [f64; 3]) -> f64 {
    let mut sum = 0.0f64;
    for component in components {
        if component == 0.0 {
            continue;
        }
        let square = next_up(component * component);
        sum = if sum == 0.0 {
            square
        } else {
            next_up(sum + square)
        };
    }
    if sum == 0.0 { 0.0 } else { next_up(sum.sqrt()) }
}
