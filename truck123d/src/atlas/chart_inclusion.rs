//! CT-401A-CHART-INCLUSION — the Krawczyk chart certificate C1.
//!
//! Build-spec Wave 4. Normative theory: `docs/CONTACT_ATLAS_SPEC.md` §8
//! (parametric certified graph charts); the theory gap is
//! `docs/THEORY_GAPS_ADMISSION_CONTACT.md`. Given a certified seed point on a
//! transversal contact curve — a point where the contact residual `F(p) = 0`
//! is already proven (the admission path) — this module certifies the LOCAL
//! branch through a parameter box `X`: the C1 chart.
//!
//! # The contact system
//!
//! The contact system is `F : R^3 -> R^2`, `F(x, y, t) = 0`, built from the
//! CT-000 residual model. Its zero set is a one-dimensional curve. A chart
//! selects one *marching coordinate* and treats the other two as the graph
//! coordinates of the curve over the marching interval, so the chart domain is
//! the parameter box `X = marching-interval x graph-box`.
//!
//! # The certificate
//!
//! This adapts the landed BG-CK Krawczyk machinery
//! (`vendor/truck/truck-evidence/src/num/krawczyk.rs`) to the three-variable
//! contact setting. For a fixed marching coordinate the contact system becomes
//! a square 2x2 system in the graph coordinates, parameterized by the marching
//! interval `T`. The parametric Krawczyk operator
//!
//! ```text
//! K(B) = m - Y F(m, T) + (I - Y J(B, T)) (B - m)
//! ```
//!
//! uses `m`, the graph-box midpoint; `Y`, the float inverse of the graph
//! Jacobian at the domain midpoint (the house midpoint-inverse preconditioner,
//! never re-invented); `F(m, T)`, the OUTWARD-ROUNDED interval residual over
//! the full marching interval (the AUD-004-sound center term — never the point
//! center `F(m, t_mid)`); and `J(B, T)`, the outward-rounded interval graph
//! Jacobian over the whole chart box. `K(B) ⊆ interior(B)` proves that for
//! every marching parameter in `T` the contact system has exactly one graph
//! solution in `B`: a unique branch passes through the chart. The operator
//! containment is the certificate.
//!
//! # Marching-coordinate selection (deterministic)
//!
//! The tangent of the contact curve is the null direction of the Jacobian, the
//! cross product of its two rows. The marching coordinate is the axis of the
//! largest interval-midpoint tangent component; ties break to the lowest index.
//! The chart records the marching coordinate — CT-402's continuation consumes
//! this record.
//!
//! # Refusals
//!
//! The packet refuses; it never retries a smaller box. A degenerate midpoint
//! Jacobian (the interval midpoint inverse contains a zero) or a failed
//! Krawczyk containment is [`ChartRefusal::NoChartCertificate`]. Seed
//! discovery and any subdivision loop belong to the caller (CT-402). The
//! module is additive and inert: it changes no solver behavior and the
//! certified boolean funnel is untouched.

use serde::{Deserialize, Serialize};

use crate::atlas::contract::{interval_add, interval_width, next_down, next_up};

/// A closed interval `[lo, hi]`, `lo <= hi`.
pub type Interval = [f64; 2];

/// A box in the three contact parameters `(x, y, t)`.
pub type ContactBox = [Interval; 3];

/// A box in the two graph coordinates of a chart.
pub type GraphBox = [Interval; 2];

/// The interval Jacobian `dF_r/dx_c`, row-major `[equation][variable]`.
pub type ContactJacobian = [[Interval; 3]; 2];

/// The contact system `F : R^3 -> R^2` the chart certifies.
///
/// The split mirrors the landed BG-CK `KrawczykSystem` contract: a point
/// residual, an outward-rounded interval residual over a box, and the interval
/// Jacobian over a box. The operator holds no linear-algebra machinery beyond
/// the 2x2 midpoint inverse it must form for the graph coordinates.
pub trait ContactSystem {
    /// `F` at a POINT, evaluated exactly (used only for the recorded seed
    /// residual). Never evaluate `F` over a box here.
    fn residual(&self, point: [f64; 3]) -> [f64; 2];
    /// The outward-rounded interval residual `F(X)` over a box: one interval
    /// per equation. This is the center term's evaluator — called on the graph
    /// midpoint with the full marching interval, it returns the AUD-004-sound
    /// `F(m, T)` enclosure.
    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2];
    /// The outward-rounded interval Jacobian over a box, row-major
    /// `jacobian(b)[equation][variable]`.
    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian;
}

/// Why a chart certificate could not be produced.
///
/// Exactly one cause is exposed: the packet's obligation is to prove the local
/// branch or refuse, never to subdivide and retry (that loop is CT-402's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartRefusal {
    /// No Krawczyk inclusion certificate exists for this parameter box: the
    /// interval midpoint inverse contains a zero (a degenerate midpoint
    /// Jacobian) or the Krawczyk containment test failed.
    NoChartCertificate,
}

/// A certified C1 chart: a unique contact-curve branch through a parameter box.
///
/// `krawczyk_box ⊆ interior(graph_box)` is the certificate. `containment_ratio`
/// is the tightness telemetry the sizing law consumes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartCertificate {
    /// The certified seed point supplied by the caller (a proven root).
    pub seed: [f64; 3],
    /// The residual `F(seed)` as evaluated (telemetry).
    pub seed_residual: [f64; 2],
    /// The chart domain: the parameter box `X`.
    pub domain: ContactBox,
    /// The marching coordinate: `0 = x`, `1 = y`, `2 = t`.
    pub marching: usize,
    /// The two graph coordinates, in ascending axis order.
    pub graph_axes: [usize; 2],
    /// The graph box `B`: the graph-coordinate axes of the domain.
    pub graph_box: GraphBox,
    /// The Krawczyk image `K(B)`.
    pub krawczyk_box: GraphBox,
}

impl ChartCertificate {
    /// The observed containment ratio `Krawczyk box / seed box`: the largest
    /// per-axis width ratio `width(K_i) / width(B_i)` over the graph axes with
    /// a positive seed width. Strictly below one for a certificate.
    pub fn containment_ratio(&self) -> f64 {
        let mut ratio = 0.0_f64;
        for axis in 0..2 {
            let seed_width = interval_width(self.graph_box[axis]);
            if seed_width > 0.0 {
                let image_width = interval_width(self.krawczyk_box[axis]);
                ratio = ratio.max(image_width / seed_width);
            }
        }
        ratio
    }

    /// The name of the marching coordinate (`"x"`, `"y"`, or `"t"`).
    pub fn marching_name(&self) -> &'static str {
        match self.marching {
            0 => "x",
            1 => "y",
            _ => "t",
        }
    }
}

/// Certifies a unique contact-curve branch through `domain`, anchored at the
/// certified `seed` point.
///
/// The marching coordinate is the dominant axis of the interval-midpoint
/// tangent, ties to the lowest index. The graph coordinates are the other two
/// axes; the preconditioner is the float inverse of the graph Jacobian at the
/// domain midpoint. The result is the Krawczyk containment certificate, or
/// [`ChartRefusal::NoChartCertificate`] when the midpoint Jacobian is singular
/// or the containment fails. No subdivision or retry happens here.
pub fn certify_chart(
    system: &impl ContactSystem,
    seed: [f64; 3],
    domain: ContactBox,
) -> Result<ChartCertificate, ChartRefusal> {
    // The chart domain must be a finite, ordered box containing the seed. A
    // seed outside its own chart is not the local branch the caller means.
    for axis in &domain {
        if !axis[0].is_finite() || !axis[1].is_finite() || axis[0] > axis[1] {
            return Err(ChartRefusal::NoChartCertificate);
        }
    }
    if !(0..3).all(|axis| seed[axis] >= domain[axis][0] && seed[axis] <= domain[axis][1]) {
        return Err(ChartRefusal::NoChartCertificate);
    }

    // The interval Jacobian over the whole chart box.
    let jacobian = system.jacobian(&domain);

    // Marching-coordinate selection: the tangent is the null direction of the
    // Jacobian (the cross product of its two rows), read from the interval
    // midpoints. Ties break to the lowest index.
    let tangent = cross(row_midpoint(&jacobian[0]), row_midpoint(&jacobian[1]));
    let marching = dominant_axis(tangent);
    let axes = graph_axes(marching);

    // Preconditioner: the float inverse of the graph Jacobian at the domain
    // midpoint (the house midpoint-inverse convention).
    let point = [
        midpoint(domain[0]),
        midpoint(domain[1]),
        midpoint(domain[2]),
    ];
    let point_jacobian = system.jacobian(&[
        degenerate(point[0]),
        degenerate(point[1]),
        degenerate(point[2]),
    ]);
    let a = midpoint(point_jacobian[0][axes[0]]);
    let b = midpoint(point_jacobian[0][axes[1]]);
    let c = midpoint(point_jacobian[1][axes[0]]);
    let d = midpoint(point_jacobian[1][axes[1]]);
    let determinant = a * d - b * c;
    if determinant == 0.0 || !determinant.is_finite() {
        return Err(ChartRefusal::NoChartCertificate);
    }
    let inverse = [
        [d / determinant, -b / determinant],
        [-c / determinant, a / determinant],
    ];

    // The center term `F(m, T)`: the graph coordinates fixed at their box
    // midpoint, the marching coordinate left as its full interval.
    let mut center_box = [
        degenerate(point[0]),
        degenerate(point[1]),
        degenerate(point[2]),
    ];
    center_box[marching] = domain[marching];
    let center = system.residual_interval(&center_box);

    // The interval graph Jacobian over the whole chart box.
    let graph_jacobian = [
        [jacobian[0][axes[0]], jacobian[0][axes[1]]],
        [jacobian[1][axes[0]], jacobian[1][axes[1]]],
    ];
    let graph_box = [domain[axes[0]], domain[axes[1]]];
    let graph_midpoint = [point[axes[0]], point[axes[1]]];
    let krawczyk_box = krawczyk_image(
        &graph_box,
        &graph_midpoint,
        &inverse,
        &center,
        &graph_jacobian,
    );

    // Strict interior containment on both graph axes (non-strict proves
    // existence only; an empty image is not a certificate).
    let contained = (0..2).all(|axis| {
        krawczyk_box[axis][0] <= krawczyk_box[axis][1]
            && krawczyk_box[axis][0] > graph_box[axis][0]
            && krawczyk_box[axis][1] < graph_box[axis][1]
    });
    if !contained {
        return Err(ChartRefusal::NoChartCertificate);
    }

    Ok(ChartCertificate {
        seed,
        seed_residual: system.residual(seed),
        domain,
        marching,
        graph_axes: axes,
        graph_box,
        krawczyk_box,
    })
}

/// The Krawczyk image `K(B) = m - Y F(m, T) + (I - Y J(B, T)) (B - m)` over
/// the graph coordinates. Row `r`:
/// `m[r] - Σ_c Y[r][c] F[c] + Σ_c (δ(r,c) - Σ_k Y[r][k] J[k][c]) (B[c] - m[c])`,
/// row-major throughout — the row-major Jacobian convention is relied on, never
/// transposed (the landed BG-NUM-003-CONTRACT matrix-product form).
fn krawczyk_image(
    graph_box: &GraphBox,
    midpoint: &[f64; 2],
    inverse: &[[f64; 2]; 2],
    center: &[Interval; 2],
    jacobian: &[[Interval; 2]; 2],
) -> GraphBox {
    let mut image = [degenerate(0.0); 2];
    for row in 0..2 {
        let center_row = degenerate(midpoint[row]);
        let mut contraction = degenerate(0.0);
        for col in 0..2 {
            contraction = interval_add(
                contraction,
                interval_mul(degenerate(inverse[row][col]), center[col]),
            );
        }
        let mut linear = degenerate(0.0);
        for col in 0..2 {
            let delta = degenerate(if col == row { 1.0 } else { 0.0 });
            let mut inner = delta;
            for k in 0..2 {
                inner = interval_sub(
                    inner,
                    interval_mul(degenerate(inverse[row][k]), jacobian[k][col]),
                );
            }
            linear = interval_add(
                linear,
                interval_mul(
                    inner,
                    interval_sub(graph_box[col], degenerate(midpoint[col])),
                ),
            );
        }
        image[row] = interval_add(interval_sub(center_row, contraction), linear);
    }
    image
}

/// The outward-rounded interval product `a * b`.
fn interval_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

/// The outward-rounded interval difference `a - b`.
fn interval_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

/// The degenerate interval `[x, x]`.
fn degenerate(x: f64) -> Interval {
    [x, x]
}

/// The midpoint of an interval as a convex combination (overflow-safe).
fn midpoint(a: Interval) -> f64 {
    0.5 * a[0] + 0.5 * a[1]
}

/// The entrywise midpoint of a Jacobian row.
fn row_midpoint(row: &[Interval; 3]) -> [f64; 3] {
    [midpoint(row[0]), midpoint(row[1]), midpoint(row[2])]
}

/// The exact cross product `a x b`.
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The index of the largest-magnitude component, ties to the lowest index.
fn dominant_axis(vector: [f64; 3]) -> usize {
    let mut axis = 0usize;
    let mut best = vector[0].abs();
    for index in 1..3 {
        let magnitude = vector[index].abs();
        if magnitude > best {
            best = magnitude;
            axis = index;
        }
    }
    axis
}

/// The two non-marching axes, in ascending order.
fn graph_axes(marching: usize) -> [usize; 2] {
    match marching {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    }
}
