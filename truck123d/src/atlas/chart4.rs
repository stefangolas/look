//! LP-ADM-2L-R4-CHARTS — the certified `R^4 -> R^3` chart certificate (the
//! dimension-up mirror of the landed `chart_inclusion` `R^3 -> R^2` one).
//!
//! Chain: ... 2J -> 2K -> **2L (this)**. The 2K measurement falsified the
//! elimination route: the Bernstein-tightened prune fires (0 -> 209,985
//! exclusions) but the uniform-in-box elimination certificate `phi_range` is
//! structurally unreachable on the measure-zero contact locus (`phi_hits=0`).
//! The owner adjudication (recorded in the 2K ledger) replaces the
//! elimination -> seed -> lift sequencing with the chart certificate run
//! DIRECTLY on the pair contact system `G(u,v,s,t) = P_p(u,v) - P_q(s,t)`:
//! `R^4 -> R^3`, a one-dimensional zero locus — the same shape the landed R^3
//! machinery certifies, one axis wider. Spec Theorem 10 is dimension-generic;
//! this leaf cites it and does not re-derive it.
//!
//! # The certificate
//!
//! Choose one coordinate `t` of `(u,v,s,t)` as the marching parameter and write
//! the remaining three as `y in R^3`. The contact equations become `G(t, y) = 0`
//! (spec section 8, equation (7)). Let `T` be the marching interval and `Y` the
//! graph box. With `y0` the graph-box midpoint and `R` a floating approximation
//! of the inverse of `D_y G` at a chosen center, the uniform parametric
//! Krawczyk enclosure is
//!
//! ```text
//! K(T,Y) = y0 - R G(T,y0) + (I - R D_y G(T,Y)) (Y - y0)      (spec (8))
//! ```
//!
//! and `K(T,Y) subset int(Y)` is the C1 chart certificate (spec (9), Theorem
//! 10): for every `t in T` there is exactly one `y(t) in Y` with `G(t,y(t))=0`,
//! and every zero in `T x Y` lies on that graph. All terms are interval-valued
//! and outward rounded; the center term `G(T,y0)` is taken over the FULL
//! marching interval (the AUD-004-sound center, never the point center).
//!
//! # 3x3 minor selection and axis handoff (the packet's new content)
//!
//! The graph coordinates are the three axes other than the marching axis, so
//! the certificate's `D_y G` is the 3x3 minor of the 3x4 Jacobian obtained by
//! deleting the marching column. The marching axis is the dominant component of
//! the curve tangent (the null direction of the 3x4 Jacobian, read from the
//! interval midpoints; ties to the lowest index — the landed convention). The
//! selection is *certified*: the interval determinant of the chosen 3x3 minor
//! must exclude zero. When the dominant minor does not certify, the next
//! candidate axis (descending tangent magnitude, canonical tie-break) with a
//! certified nonsingular minor is selected and the handoff is recorded in the
//! chart's evidence ([`AxisHandoff`]) — never silent.
//!
//! # Scope
//!
//! This leaf is additive and inert: nothing runs outside the `LOOK_TRACE`
//! census and the certified boolean funnel is untouched. It adds no SSI theory;
//! it is the landed Krawczyk discipline with the matrix dimension raised from
//! 2x2 to 3x3. Singular and tangential points stay out of 2L (the events /
//! junction vocabulary and the CTE layer own them).

use serde::{Deserialize, Serialize};

use crate::atlas::chart_inclusion::Interval;
use crate::atlas::contract::{interval_width, next_down, next_up};

/// A box in the four contact parameters `(u, v, s, t)`.
pub type ContactBox4 = [Interval; 4];

/// A box in the three graph coordinates of a 4-D chart.
pub type GraphBox3 = [Interval; 3];

/// The interval Jacobian `dG_r/dx_c`, row-major `[equation][variable]` (3x4).
pub type ContactJacobian4 = [[Interval; 4]; 3];

/// The canonical subdivision-tightening depth of the 4-D chart Jacobian
/// enclosure (LP-ADM-2M): each chart test encloses `D_yG` over the chart box by
/// `2^depth` canonical widest-axis subdivision leaves, unioning the interval
/// Jacobian at the leaves. The union is a sound enclosure (inclusion-isotone
/// interval extension) that contracts with the leaf diameter, which is what
/// makes the Krawczyk contraction factor `|I - R D_yG(B)^[]|` drop below one at
/// a computable box size. Depth zero is the landed control-hull enclosure.
pub const CHART_JACOBIAN_SUBDIVISION_DEPTH: u32 = 4;

/// The `R^4 -> R^3` contact system the 4-D chart certifies.
///
/// The split mirrors the landed `chart_inclusion::ContactSystem`: a point
/// residual, an outward-rounded interval residual over a 4-box, and the
/// outward-rounded 3x4 interval Jacobian over a 4-box. The operator holds no
/// linear-algebra machinery beyond the 3x3 midpoint inverse it must form for the
/// graph coordinates.
pub trait ContactSystem4 {
    /// `G` at a POINT, evaluated exactly (used only for the recorded seed
    /// residual). Never evaluate `G` over a box here.
    fn residual(&self, point: [f64; 4]) -> [f64; 3];
    /// The outward-rounded interval residual `G(X)` over a 4-box: one interval
    /// per equation. This is the center term's evaluator — called on the graph
    /// midpoint with the full marching interval, it returns the AUD-004-sound
    /// `G(y0, T)` enclosure.
    fn residual_interval(&self, domain: &ContactBox4) -> [Interval; 3];
    /// The outward-rounded 3x4 interval Jacobian over a 4-box, row-major
    /// `jacobian(b)[equation][variable]`.
    fn jacobian(&self, domain: &ContactBox4) -> ContactJacobian4;

    /// The subdivision-tightened 3x4 interval Jacobian over a 4-box
    /// (LP-ADM-2M): `depth` levels of canonical widest-axis subdivision, the
    /// union of [`jacobian`](Self::jacobian) over the `2^depth` leaves.
    ///
    /// The default is the generic 4-box tightening, sound for any system whose
    /// `jacobian` is an inclusion-isotone interval extension: the union of the
    /// leaf enclosures contains the Jacobian range over the whole box, and it
    /// contracts toward the point Jacobian as the leaves shrink. An adapter
    /// whose Jacobian factors over the patches (the pair system) overrides this
    /// with the per-patch tightening, which is strictly tighter at the same
    /// depth. Depth zero is the landed `jacobian`.
    fn jacobian_tightened(&self, domain: &ContactBox4, depth: u32) -> ContactJacobian4 {
        if depth == 0 {
            return self.jacobian(domain);
        }
        let mut lo = [[f64::INFINITY; 4]; 3];
        let mut hi = [[f64::NEG_INFINITY; 4]; 3];
        let mut stack: Vec<(ContactBox4, u32)> = vec![(*domain, depth)];
        while let Some((box_, level)) = stack.pop() {
            if level == 0 {
                let leaf = self.jacobian(&box_);
                for row in 0..3 {
                    for col in 0..4 {
                        lo[row][col] = lo[row][col].min(leaf[row][col][0]);
                        hi[row][col] = hi[row][col].max(leaf[row][col][1]);
                    }
                }
                continue;
            }
            let axis = widest_axis4(&box_);
            let mid = midpoint(box_[axis]);
            let mut lower = box_;
            lower[axis][1] = mid;
            let mut upper = box_;
            upper[axis][0] = mid;
            stack.push((lower, level - 1));
            stack.push((upper, level - 1));
        }
        let mut tightened = [[degenerate(0.0); 4]; 3];
        for row in 0..3 {
            for col in 0..4 {
                tightened[row][col] = [lo[row][col], hi[row][col]];
            }
        }
        tightened
    }

    /// The certified C0 exclusion over the box: whether `0` is excluded from
    /// some residual component.
    ///
    /// The default is the raw interval residual (sound for any system). An
    /// adapter with a tighter certified enclosure — the pair system's landed
    /// LP-ADM-2K subdivision-tightened Bernstein/control-hull range — overrides
    /// this so the cheap front-end exclusion runs BEFORE any 4-D chart test
    /// (the binding runtime architecture of the packet).
    fn exclude(&self, domain: &ContactBox4) -> bool {
        self.residual_interval(domain)
            .iter()
            .any(|component| !interval_contains_zero(*component))
    }
}

/// The recorded, never-silent axis handoff of one chart: the dominant tangent
/// axis that did not carry a certified nonsingular minor, the axis that did, and
/// the certified margin (the distance of the interval determinant from zero).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AxisHandoff {
    /// The dominant tangent axis (the preferred marching coordinate).
    pub from: usize,
    /// The certified marching coordinate actually selected.
    pub to: usize,
    /// The certified determinant margin of the selected 3x3 minor.
    pub margin: f64,
}

/// Why a 4-D chart certificate could not be produced.
///
/// Exactly one cause is exposed, mirroring the landed R^3 leaf: the packet's
/// obligation is to prove the local branch or refuse, never to subdivide and
/// retry (that loop is the coverage engine's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Chart4Refusal {
    /// No Krawczyk inclusion certificate exists for this parameter box: no
    /// candidate 3x3 minor certifies nonsingular, the midpoint Jacobian is
    /// singular, or the Krawczyk containment failed.
    NoChartCertificate,
}

/// A certified C1 4-D chart: a unique contact-curve branch through a parameter
/// box.
///
/// `krawczyk_box subset interior(graph_box)` is the certificate.
/// `containment_ratio` is the tightness telemetry the sizing law consumes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartCertificate4 {
    /// The certified seed point supplied by the caller.
    pub seed: [f64; 4],
    /// The residual `G(seed)` as evaluated (telemetry).
    pub seed_residual: [f64; 3],
    /// The chart domain: the parameter 4-box `X`.
    pub domain: ContactBox4,
    /// The marching coordinate: `0..3` names `u, v, s, t`.
    pub marching: usize,
    /// The three graph coordinates, in ascending axis order.
    pub graph_axes: [usize; 3],
    /// The graph box `B`: the graph-coordinate axes of the domain.
    pub graph_box: GraphBox3,
    /// The Krawczyk image `K(B)`.
    pub krawczyk_box: GraphBox3,
    /// The certified determinant margin of the selected 3x3 minor (the
    /// distance of the interval determinant from zero; strictly positive).
    pub minor_margin: f64,
    /// The recorded axis handoff, or `None` when the dominant tangent axis
    /// carried the certificate.
    pub handoff: Option<AxisHandoff>,
}

impl ChartCertificate4 {
    /// The observed containment ratio `Krawczyk box / seed box`: the largest
    /// per-axis width ratio `width(K_i) / width(B_i)` over the graph axes with
    /// a positive seed width. Strictly below one for a certificate.
    pub fn containment_ratio(&self) -> f64 {
        let mut ratio = 0.0_f64;
        for axis in 0..3 {
            let seed_width = interval_width(self.graph_box[axis]);
            if seed_width > 0.0 {
                let image_width = interval_width(self.krawczyk_box[axis]);
                ratio = ratio.max(image_width / seed_width);
            }
        }
        ratio
    }

    /// The name of the marching coordinate (`"u"`, `"v"`, `"s"`, or `"t"`).
    pub fn marching_name(&self) -> &'static str {
        match self.marching {
            0 => "u",
            1 => "v",
            2 => "s",
            _ => "t",
        }
    }

    /// The certified interval of the curve's coordinate `axis` over the chart:
    /// the exact marching interval on the marching axis, the certified
    /// Krawczyk graph interval otherwise. Used by the overlapping-chart
    /// consistency test.
    pub fn graph_interval(&self, axis: usize) -> Interval {
        if axis == self.marching {
            self.domain[axis]
        } else {
            self.krawczyk_box[graph_position4(self, axis)]
        }
    }
}

/// The certified agreement of two face-adjacent charts on their shared face:
/// the shared axis, the shared coordinate, and whether the two charts' certified
/// graph intervals overlap on each of the other three axes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FaceAgreement {
    /// The axis perpendicular to the shared face.
    pub axis: usize,
    /// The shared face coordinate.
    pub coordinate: f64,
    /// Whether the certified graph intervals overlap on each of the other axes
    /// (in ascending axis order, skipping [`FaceAgreement::axis`]).
    pub overlaps: [bool; 3],
}

/// The shared-face agreement of two charts, or `None` when the two domains do
/// not share a face exactly. The consistency test that makes a chart chain one
/// locus rather than fragments: charts certified in adjacent boxes must agree
/// on the shared face.
pub fn charts_agree_on_face(a: &ChartCertificate4, b: &ChartCertificate4) -> Option<FaceAgreement> {
    let axis = shared_face_axis(&a.domain, &b.domain)?;
    let coordinate = if a.domain[axis][1] == b.domain[axis][0] {
        a.domain[axis][1]
    } else {
        a.domain[axis][0]
    };
    let mut overlaps = [false; 3];
    let mut slot = 0usize;
    for other in 0..4 {
        if other == axis {
            continue;
        }
        let ia = a.graph_interval(other);
        let ib = b.graph_interval(other);
        overlaps[slot] = intervals_overlap(ia, ib);
        slot += 1;
    }
    Some(FaceAgreement {
        axis,
        coordinate,
        overlaps,
    })
}

/// Whether two charts agree on their shared face (all three other axes'
/// certified graph intervals overlap).
pub fn consistent_on_face(a: &ChartCertificate4, b: &ChartCertificate4) -> bool {
    charts_agree_on_face(a, b)
        .map(|agreement| agreement.overlaps.iter().all(|&overlap| overlap))
        .unwrap_or(false)
}

/// The axis on which two domains are exactly face-adjacent, if any.
fn shared_face_axis(a: &ContactBox4, b: &ContactBox4) -> Option<usize> {
    for axis in 0..4 {
        let adjacent = a[axis][1] == b[axis][0] || a[axis][0] == b[axis][1];
        if !adjacent {
            continue;
        }
        let others_match = (0..4)
            .filter(|&other| other != axis)
            .all(|other| a[other] == b[other]);
        if others_match {
            return Some(axis);
        }
    }
    None
}

fn intervals_overlap(a: Interval, b: Interval) -> bool {
    a[0] <= b[1] && b[0] <= a[1]
}

/// Certifies a unique 4-D contact-curve branch through `domain`, anchored at the
/// certified `seed` point.
///
/// The marching coordinate is selected by [`select_marching`] (dominant tangent
/// axis, certified 3x3 minor, canonical axis handoff). The result is the
/// Krawczyk containment certificate, or [`Chart4Refusal::NoChartCertificate`]
/// when no candidate minor certifies, the midpoint inverse is singular, or the
/// containment fails. No subdivision or retry happens here.
///
/// The Jacobian enclosure is the subdivision-tightened one at the canonical
/// [`CHART_JACOBIAN_SUBDIVISION_DEPTH`] (LP-ADM-2M); the containment test itself
/// is the landed Krawczyk discipline, unchanged.
pub fn certify_chart4(
    system: &impl ContactSystem4,
    seed: [f64; 4],
    domain: ContactBox4,
) -> Result<ChartCertificate4, Chart4Refusal> {
    certify_chart4_with_depth(system, seed, domain, CHART_JACOBIAN_SUBDIVISION_DEPTH)
}

/// The chart certificate at an explicit Jacobian tightening depth (LP-ADM-2M).
/// Depth zero is the pre-2M control-hull certificate.
pub fn certify_chart4_with_depth(
    system: &impl ContactSystem4,
    seed: [f64; 4],
    domain: ContactBox4,
    depth: u32,
) -> Result<ChartCertificate4, Chart4Refusal> {
    if !valid_box4(&domain) {
        return Err(Chart4Refusal::NoChartCertificate);
    }
    if !(0..4).all(|axis| seed[axis] >= domain[axis][0] && seed[axis] <= domain[axis][1]) {
        return Err(Chart4Refusal::NoChartCertificate);
    }
    let attempt =
        attempt_chart4(system, &domain, depth).ok_or(Chart4Refusal::NoChartCertificate)?;
    if !attempt.contained() {
        return Err(Chart4Refusal::NoChartCertificate);
    }
    Ok(ChartCertificate4 {
        seed,
        seed_residual: system.residual(seed),
        domain,
        marching: attempt.marching,
        graph_axes: attempt.axes,
        graph_box: attempt.graph_box,
        krawczyk_box: attempt.krawczyk_box,
        minor_margin: attempt.minor_margin,
        handoff: attempt.handoff,
    })
}

/// The observed Krawczyk contraction of one box at the canonical tightening
/// depth (LP-ADM-2M): the largest per-axis ratio of the Krawczyk image width to
/// the graph-box width, or `None` when no minor certifies or the preconditioner
/// is singular. A ratio at or below one is a containment certificate; a ratio
/// just above one is the "close to closing" signal the graduated coverage
/// spends subdivision on. Telemetry only — never a certificate.
pub fn krawczyk_ratio4(system: &impl ContactSystem4, domain: &ContactBox4) -> Option<f64> {
    if !valid_box4(domain) {
        return None;
    }
    let attempt = attempt_chart4(system, domain, CHART_JACOBIAN_SUBDIVISION_DEPTH)?;
    Some(attempt.contraction_ratio())
}

/// The intermediate state of one chart test: the selected marching axis, the
/// graph box, the Krawczyk image, and the certified minor margin. Shared by
/// [`certify_chart4_with_depth`] and [`krawczyk_ratio4`] so the tightened
/// Jacobian and the preconditioner are computed exactly once.
struct Chart4Attempt {
    marching: usize,
    axes: [usize; 3],
    graph_box: GraphBox3,
    krawczyk_box: GraphBox3,
    minor_margin: f64,
    handoff: Option<AxisHandoff>,
}

impl Chart4Attempt {
    /// Strict interior containment on all three graph axes (non-strict proves
    /// existence only; an empty image is not a certificate).
    fn contained(&self) -> bool {
        (0..3).all(|axis| {
            self.krawczyk_box[axis][0] <= self.krawczyk_box[axis][1]
                && self.krawczyk_box[axis][0] > self.graph_box[axis][0]
                && self.krawczyk_box[axis][1] < self.graph_box[axis][1]
        })
    }

    /// The largest per-axis Krawczyk-image-width to graph-box-width ratio over
    /// the axes with a positive graph width.
    fn contraction_ratio(&self) -> f64 {
        let mut ratio = 0.0_f64;
        for axis in 0..3 {
            let graph_width = interval_width(self.graph_box[axis]);
            if graph_width > 0.0 {
                let image_width = interval_width(self.krawczyk_box[axis]);
                ratio = ratio.max(image_width / graph_width);
            }
        }
        ratio
    }
}

/// The chart-test computation up to the Krawczyk image, at an explicit Jacobian
/// tightening depth. `None` when no candidate minor certifies or the midpoint
/// inverse is singular.
fn attempt_chart4(
    system: &impl ContactSystem4,
    domain: &ContactBox4,
    depth: u32,
) -> Option<Chart4Attempt> {
    // The interval 3x4 Jacobian over the whole chart box, tightened by
    // canonical subdivision (LP-ADM-2M pre-made judgement 1). Computed once and
    // reused for both the minor selection and the Krawczyk contraction term.
    let jacobian = system.jacobian_tightened(domain, depth);
    let (marching, minor_margin, handoff) = select_marching_from(&jacobian)?;
    let axes = graph_axes4(marching);

    // Preconditioner: the float inverse of the graph Jacobian at the domain
    // midpoint (the house midpoint-inverse convention).
    let point = [
        midpoint(domain[0]),
        midpoint(domain[1]),
        midpoint(domain[2]),
        midpoint(domain[3]),
    ];
    let point_jacobian = system.jacobian(&[
        degenerate(point[0]),
        degenerate(point[1]),
        degenerate(point[2]),
        degenerate(point[3]),
    ]);
    let mut point_minor = [[0.0_f64; 3]; 3];
    for row in 0..3 {
        for (col, axis) in axes.iter().enumerate() {
            point_minor[row][col] = midpoint(point_jacobian[row][*axis]);
        }
    }
    let inverse = point_inverse3(&point_minor)?;

    // The center term `G(y0, T)`: the graph coordinates fixed at their box
    // midpoint, the marching coordinate left as its full interval.
    let mut center_box = [
        degenerate(point[0]),
        degenerate(point[1]),
        degenerate(point[2]),
        degenerate(point[3]),
    ];
    center_box[marching] = domain[marching];
    let center = system.residual_interval(&center_box);

    // The interval 3x3 graph Jacobian over the whole chart box.
    let mut graph_jacobian = [[degenerate(0.0); 3]; 3];
    for row in 0..3 {
        for (col, axis) in axes.iter().enumerate() {
            graph_jacobian[row][col] = jacobian[row][*axis];
        }
    }
    let graph_box = [domain[axes[0]], domain[axes[1]], domain[axes[2]]];
    let graph_midpoint = [point[axes[0]], point[axes[1]], point[axes[2]]];
    let krawczyk_box = krawczyk_image3(
        &graph_box,
        &graph_midpoint,
        &inverse,
        &center,
        &graph_jacobian,
    );
    Some(Chart4Attempt {
        marching,
        axes,
        graph_box,
        krawczyk_box,
        minor_margin,
        handoff,
    })
}

/// The 3x3 minor-selection rule: the marching coordinate whose 3x3 graph minor
/// is certified nonsingular, preferring the dominant tangent axis.
///
/// The tangent is the null direction of the 3x4 Jacobian, the vector of signed
/// 3x3 minors (the cross-product generalization). Candidate axes are ordered by
/// descending tangent magnitude (ties to the lowest index). The first candidate
/// whose interval minor determinant excludes zero (with a finite positive
/// margin) is selected. A selection other than the dominant axis is a recorded
/// [`AxisHandoff`].
///
/// The minor determinant is certified from the subdivision-tightened Jacobian
/// (LP-ADM-2M), so a box whose landed control-hull minor straddles zero can
/// still certify once the enclosure is tightened.
pub fn select_marching(
    system: &impl ContactSystem4,
    domain: &ContactBox4,
) -> Option<(usize, f64, Option<AxisHandoff>)> {
    select_marching_with_depth(system, domain, CHART_JACOBIAN_SUBDIVISION_DEPTH)
}

/// The minor-selection rule at an explicit Jacobian tightening depth (LP-ADM-2M).
pub fn select_marching_with_depth(
    system: &impl ContactSystem4,
    domain: &ContactBox4,
    depth: u32,
) -> Option<(usize, f64, Option<AxisHandoff>)> {
    let jacobian = system.jacobian_tightened(domain, depth);
    select_marching_from(&jacobian)
}

/// The minor-selection rule over an already-computed interval Jacobian. Shared
/// by the public selection entry points and by [`certify_chart4_with_depth`] so
/// the tightened Jacobian is computed exactly once per chart test.
fn select_marching_from(jacobian: &ContactJacobian4) -> Option<(usize, f64, Option<AxisHandoff>)> {
    let mut point_rows = [[0.0_f64; 4]; 3];
    for row in 0..3 {
        for col in 0..4 {
            point_rows[row][col] = midpoint(jacobian[row][col]);
        }
    }
    let tangent = null_vector(&point_rows);
    let dominant = dominant_axis4(tangent);
    let mut order = [0usize, 1, 2, 3];
    order.sort_by(|&left, &right| {
        tangent[right]
            .abs()
            .total_cmp(&tangent[left].abs())
            .then_with(|| left.cmp(&right))
    });
    for &axis in &order {
        let minor = minor3(jacobian, axis);
        let determinant = det3(&minor);
        if !determinant[0].is_finite() || !determinant[1].is_finite() {
            continue;
        }
        let margin = determinant_margin(determinant);
        if margin > 0.0 {
            let handoff = if axis == dominant {
                None
            } else {
                Some(AxisHandoff {
                    from: dominant,
                    to: axis,
                    margin,
                })
            };
            return Some((axis, margin, handoff));
        }
    }
    None
}

/// The certified C0 exclusion: whether any residual component excludes zero over
/// the 4-box. Sound: a box containing a root has every component's interval
/// residual containing zero.
pub fn exclude4(system: &impl ContactSystem4, domain: &ContactBox4) -> bool {
    system.exclude(domain)
}

// ---------------------------------------------------------------------------
// The 3x3 Krawczyk image and its linear algebra.
// ---------------------------------------------------------------------------

/// The Krawczyk image `K(Y) = y0 - R G(T,y0) + (I - R D_yG(T,Y)) (Y - y0)`
/// over the three graph coordinates. Row `r`:
/// `y0[r] - Σ_c R[r][c] G[c] + Σ_c (δ(r,c) - Σ_k R[r][k] J[k][c]) (Y[c] - y0[c])`,
/// row-major throughout.
fn krawczyk_image3(
    graph_box: &GraphBox3,
    midpoint: &[f64; 3],
    inverse: &[[f64; 3]; 3],
    center: &[Interval; 3],
    jacobian: &[[Interval; 3]; 3],
) -> GraphBox3 {
    let mut image = [degenerate(0.0); 3];
    for row in 0..3 {
        let center_row = degenerate(midpoint[row]);
        let mut contraction = degenerate(0.0);
        for col in 0..3 {
            contraction = interval_add(
                contraction,
                interval_mul(degenerate(inverse[row][col]), center[col]),
            );
        }
        let mut linear = degenerate(0.0);
        for col in 0..3 {
            let delta = degenerate(if col == row { 1.0 } else { 0.0 });
            let mut inner = delta;
            for k in 0..3 {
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

/// The 3x3 minor of the 3x4 Jacobian obtained by deleting column `axis`.
fn minor3(jacobian: &ContactJacobian4, axis: usize) -> [[Interval; 3]; 3] {
    let mut minor = [[degenerate(0.0); 3]; 3];
    for row in 0..3 {
        let mut col = 0usize;
        for source in 0..4 {
            if source == axis {
                continue;
            }
            minor[row][col] = jacobian[row][source];
            col += 1;
        }
    }
    minor
}

/// The outward-rounded determinant of a 3x3 interval matrix.
fn det3(m: &[[Interval; 3]; 3]) -> Interval {
    let aei = interval_mul(
        m[0][0],
        interval_sub(
            interval_mul(m[1][1], m[2][2]),
            interval_mul(m[1][2], m[2][1]),
        ),
    );
    let bfh = interval_mul(
        m[0][1],
        interval_sub(
            interval_mul(m[1][0], m[2][2]),
            interval_mul(m[1][2], m[2][0]),
        ),
    );
    let cdg = interval_mul(
        m[0][2],
        interval_sub(
            interval_mul(m[1][0], m[2][1]),
            interval_mul(m[1][1], m[2][0]),
        ),
    );
    interval_add(interval_sub(aei, bfh), cdg)
}

/// The distance of an interval determinant from zero: `min(|lo|, |hi|)` when the
/// interval excludes zero, zero otherwise.
fn determinant_margin(determinant: Interval) -> f64 {
    if interval_contains_zero(determinant) {
        0.0
    } else {
        determinant[0].abs().min(determinant[1].abs())
    }
}

/// The float inverse of a 3x3 matrix, or `None` when it is singular.
fn point_inverse3(m: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let determinant = point_det3(m);
    if determinant == 0.0 || !determinant.is_finite() {
        return None;
    }
    let mut inverse = [[0.0_f64; 3]; 3];
    for row in 0..3 {
        for col in 0..3 {
            let minor = point_minor2(m, col, row);
            let sign = if (row + col) % 2 == 0 { 1.0 } else { -1.0 };
            inverse[row][col] = sign * minor / determinant;
        }
    }
    Some(inverse)
}

fn point_det3(m: &[[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// The 2x2 minor of a 3x3 matrix obtained by deleting row `row` and column
/// `col`.
fn point_minor2(m: &[[f64; 3]; 3], row: usize, col: usize) -> f64 {
    let rows: Vec<usize> = (0..3).filter(|&r| r != row).collect();
    let cols: Vec<usize> = (0..3).filter(|&c| c != col).collect();
    m[rows[0]][cols[0]] * m[rows[1]][cols[1]] - m[rows[0]][cols[1]] * m[rows[1]][cols[0]]
}

/// The null direction of a 3x4 matrix: the signed 3x3 minors (the cross-product
/// generalization). `n[i] = (-1)^i det(M without column i)`.
fn null_vector(rows: &[[f64; 4]; 3]) -> [f64; 4] {
    let mut null = [0.0_f64; 4];
    for (axis, slot) in null.iter_mut().enumerate() {
        let mut minor = [[0.0_f64; 3]; 3];
        for row in 0..3 {
            let mut col = 0usize;
            for source in 0..4 {
                if source == axis {
                    continue;
                }
                minor[row][col] = rows[row][source];
                col += 1;
            }
        }
        let sign = if axis % 2 == 0 { 1.0 } else { -1.0 };
        *slot = sign * point_det3(&minor);
    }
    null
}

/// The index of the largest-magnitude component of a 4-vector, ties to the
/// lowest index.
fn dominant_axis4(vector: [f64; 4]) -> usize {
    let mut axis = 0usize;
    let mut best = vector[0].abs();
    for (index, value) in vector.iter().enumerate().skip(1) {
        let magnitude = value.abs();
        if magnitude > best {
            best = magnitude;
            axis = index;
        }
    }
    axis
}

/// The three non-marching axes, in ascending order.
fn graph_axes4(marching: usize) -> [usize; 3] {
    let mut axes = [0usize; 3];
    let mut slot = 0usize;
    for axis in 0..4 {
        if axis != marching {
            axes[slot] = axis;
            slot += 1;
        }
    }
    axes
}

/// The graph-axis slot (`0..3`) of a non-marching axis.
fn graph_position4(chart: &ChartCertificate4, axis: usize) -> usize {
    if chart.graph_axes[0] == axis {
        0
    } else if chart.graph_axes[1] == axis {
        1
    } else {
        2
    }
}

/// Whether a 4-box is finite and ordered on every axis.
pub fn valid_box4(domain: &ContactBox4) -> bool {
    domain
        .iter()
        .all(|axis| axis[0].is_finite() && axis[1].is_finite() && axis[0] <= axis[1])
}

/// The index of the widest axis of a 4-box, ties to the lowest index (the
/// canonical subdivision axis of the tightened Jacobian enclosure).
fn widest_axis4(domain: &ContactBox4) -> usize {
    let mut axis = 0usize;
    let mut best = f64::NEG_INFINITY;
    for (index, interval) in domain.iter().enumerate() {
        let width = interval[1] - interval[0];
        if width > best {
            best = width;
            axis = index;
        }
    }
    axis
}

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers.
// ---------------------------------------------------------------------------

fn interval_add(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
}

fn interval_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

fn interval_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

fn interval_contains_zero(a: Interval) -> bool {
    a[0] <= 0.0 && a[1] >= 0.0
}

fn degenerate(x: f64) -> Interval {
    [x, x]
}

fn midpoint(a: Interval) -> f64 {
    0.5 * a[0] + 0.5 * a[1]
}
