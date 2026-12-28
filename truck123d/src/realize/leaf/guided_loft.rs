#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! M4 (Track B): Guide-Rail & Centerline Lofts (L1–L4).
//!
//! Implements §I.3 of `docs/CONSTRUCTIVE_FEATURES_BUILD_SPEC.md` Rev 2, porting
//! and adapting `correspondence.rs`, `banded.rs`, and `gordon.rs` onto the
//! live `RationalNet` + `AuthoredK` + `LeafSolid` pipeline:
//!
//! - **L1 (`resolve_correspondence`, `reparameterize_piecewise_affine`):**
//!   explicit anchor first (validated order & orientation), then strict
//!   separation-margin `VertexSumSq` argmin over cyclic shifts (no forced
//!   `r = 2` bypass, per Rev 2 audit), refusing `AmbiguousCorrespondence` on
//!   ties; plus Theorem 3.1 exact piecewise-affine crossing reparameterization
//!   preserving exact curve image, degree bound `<= p`, and exact crossings.
//! - **L2 (`compute_rmf`, `build_centerline_loft_leaf`):**
//!   Theorem 3.2 Bishop parallel transport via Wang et al. Double-Reflection
//!   RMF with zero-step / degenerate-reflection guards and explicit closed-spine
//!   holonomy policy (`Open`, `DistributeLinearTwist`, `RefuseNonZeroHolonomy`).
//! - **L3/L4 (`BandedFactor`, `gordon_surface`, `build_gordon_solid_leaf`):**
//!   Theorem 3.3–3.5 & Prop 3.4 factorized Gordon transfinite interpolation
//!   `S = S_u + S_v - S_uv` using ONLY two 1-D totally-positive banded LU
//!   factorizations (`factor_u`, `factor_v`), explicit crossing reconciliation
//!   (no silent averaging), rational log-weight cycle compatibility check over
//!   the crossing bipartite graph, and strict denominator positivity audit via
//!   M3's `SeparableExtractor`.

use truck_shapeops::boolean::carrier_spline::SeparableExtractor;
use truck_shapeops::boolean::nary::{LeafSolid, RationalNet};

use super::{AuthoredK, EdgeGeom, P3, cross, dot, sub};

#[inline]
fn norm(v: P3) -> f64 {
    dot(v, v).sqrt()
}

/// Typed errors for M4 guided & centerline lofts.
#[derive(Clone, Debug, PartialEq)]
pub enum GuidedLoftError {
    /// Structural or numeric invalid input.
    InvalidInput(String),
    /// Cyclic correspondence argmin has a tie within the separation margin.
    AmbiguousCorrespondence {
        /// Station index where the tie occurred.
        station: usize,
        /// Lowest functional value.
        best: f64,
        /// Runner-up functional value.
        runner_up: f64,
        /// Required strict separation margin.
        margin: f64,
    },
    /// Closed centerline exhibits nonzero holonomy under `RefuseNonZeroHolonomy`.
    ClosedSpineHolonomy {
        /// Measured signed holonomy angle in radians.
        angle: f64,
        /// Caller-specified tolerance.
        tol: f64,
    },
    /// Totally-positive banded collocation matrix encountered a zero pivot.
    SingularInterpolationSystem {
        /// Pivot row index.
        row: usize,
    },
    /// Profile and guide curves fail to meet within `tol` at a crossing.
    IncompatibleCrossingNetwork {
        /// Guide index `i`.
        guide: usize,
        /// Profile index `j`.
        profile: usize,
        /// Measured Euclidean gap `‖P_j(u_i) - G_i(v_j)‖`.
        gap: f64,
        /// Allowed tolerance.
        tol: f64,
    },
    /// Homogeneous weights violate the bipartite log-cycle compatibility law.
    RationalWeightCycleMismatch {
        /// Maximum unsigned log-weight cycle discrepancy.
        max_log_residual: f64,
        /// Allowed tolerance.
        tol: f64,
    },
    /// Resulting rational Gordon surface has a non-positive denominator `W(u, v) <= 0`.
    NonPositiveGordonDenominator {
        /// Minimum observed / extracted Bézier weight.
        min_weight: f64,
    },
}

// ============================================================================
// L1: Cyclic Correspondence Resolution (ported from construct/correspondence.rs)
// ============================================================================

/// Caller-supplied explicit cyclic anchor for one section against the reference wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExplicitAnchor {
    /// Section vertex index paired with wire vertex `0`.
    pub shift: usize,
    /// When `true`, traverse the section in reverse (`(shift - i) mod r`).
    pub reversed: bool,
}

/// Resolved correspondence for a sequence of closed cyclic sections.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorrespondenceSolution {
    /// Per-section `(shift, reversed)` matching wire vertex `i` to section vertex
    /// `(shift + i) mod r` (if `!reversed`) or `(shift + r - (i % r)) mod r` (if `reversed`).
    pub sections: Vec<(usize, bool)>,
}

/// Resolves cyclic vertex correspondence for `sections` against `reference`
/// (L1, ported from `construct/correspondence.rs` with the Rev 2 audit fix:
/// `r = 2` is NOT forced to shift 0 without an anchor or separation margin).
///
/// Resolution order:
/// 1. Explicit caller-supplied anchor (validated for `shift < r`, never second-guessed).
/// 2. Declared `VertexSumSq` argmin over forward shifts `0..r` with strict
///    separation margin `margin` (`runner_up - best > margin`); ties refuse
///    `GuidedLoftError::AmbiguousCorrespondence`.
pub fn resolve_correspondence(
    reference: &[P3],
    sections: &[Vec<P3>],
    anchors: Option<&[ExplicitAnchor]>,
    rel_margin: f64,
) -> Result<CorrespondenceSolution, GuidedLoftError> {
    let r = reference.len();
    if r < 2 || !rel_margin.is_finite() || rel_margin < 0.0 {
        return Err(GuidedLoftError::InvalidInput(
            "reference ring must have >= 2 vertices and finite non-negative margin".into(),
        ));
    }
    for (idx, sec) in sections.iter().enumerate() {
        if sec.len() != r {
            return Err(GuidedLoftError::InvalidInput(format!(
                "section {idx} has {} vertices, expected {r}",
                sec.len()
            )));
        }
    }
    if let Some(anc) = anchors {
        if anc.len() != sections.len() {
            return Err(GuidedLoftError::InvalidInput(format!(
                "anchor count {} does not match section count {}",
                anc.len(),
                sections.len()
            )));
        }
        let mut out = Vec::with_capacity(sections.len());
        for (idx, a) in anc.iter().enumerate() {
            if a.shift >= r {
                return Err(GuidedLoftError::InvalidInput(format!(
                    "anchor[{idx}].shift {} >= ring length {r}",
                    a.shift
                )));
            }
            out.push((a.shift, a.reversed));
        }
        return Ok(CorrespondenceSolution { sections: out });
    }

    // Scale for relative separation margin.
    let mut scale = 1.0_f64;
    for p in reference
        .iter()
        .chain(sections.iter().flat_map(|s| s.iter()))
    {
        for &c in p {
            if !c.is_finite() {
                return Err(GuidedLoftError::InvalidInput("non-finite vertex".into()));
            }
            scale = scale.max(c.abs());
        }
    }
    let margin = rel_margin * scale * scale * (r as f64);

    let mut out = Vec::with_capacity(sections.len());
    for (station, sec) in sections.iter().enumerate() {
        let mut costs: Vec<(f64, usize)> = (0..r)
            .map(|shift| {
                let mut total = 0.0_f64;
                for i in 0..r {
                    let d = sub(reference[i], sec[(i + shift) % r]);
                    total += dot(d, d);
                }
                (total, shift)
            })
            .collect();
        costs.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let (best, best_shift) = costs[0];
        let runner_up = costs.get(1).map(|c| c.0).unwrap_or(f64::INFINITY);
        if runner_up - best <= margin {
            return Err(GuidedLoftError::AmbiguousCorrespondence {
                station,
                best,
                runner_up,
                margin,
            });
        }
        out.push((best_shift, false));
    }
    Ok(CorrespondenceSolution { sections: out })
}

// ============================================================================
// Homogeneous B-spline Curve & Exact Piecewise-Affine Reparameterization (Thm 3.1)
// ============================================================================

/// Clamped homogeneous rational B-spline curve `C(t) = (X(t), Y(t), Z(t)) / W(t)`.
#[derive(Clone, Debug, PartialEq)]
pub struct HomCurve {
    /// Polynomial degree `p >= 1`.
    pub degree: usize,
    /// Clamped non-decreasing knot vector (`len == ctrl.len() + degree + 1`).
    pub knots: Vec<f64>,
    /// Homogeneous control points `[wx, wy, wz, w]`.
    pub ctrl: Vec<[f64; 4]>,
}

impl HomCurve {
    /// Validates and constructs a clamped homogeneous B-spline curve.
    pub fn new(
        degree: usize,
        knots: Vec<f64>,
        ctrl: Vec<[f64; 4]>,
    ) -> Result<Self, GuidedLoftError> {
        if degree == 0 || ctrl.len() < degree + 1 || knots.len() != ctrl.len() + degree + 1 {
            return Err(GuidedLoftError::InvalidInput(
                "invalid B-spline degree/knot/control counts".into(),
            ));
        }
        if knots.iter().any(|k| !k.is_finite()) || knots.windows(2).any(|w| w[0] > w[1]) {
            return Err(GuidedLoftError::InvalidInput(
                "knots must be finite and non-decreasing".into(),
            ));
        }
        let t0 = knots[degree];
        let t1 = knots[ctrl.len()];
        if !(t1 > t0)
            || knots[..=degree].iter().any(|&k| k != t0)
            || knots[ctrl.len()..].iter().any(|&k| k != t1)
        {
            return Err(GuidedLoftError::InvalidInput(
                "knot vector must be clamped with non-empty domain".into(),
            ));
        }
        if ctrl.iter().any(|p| p.iter().any(|c| !c.is_finite())) {
            return Err(GuidedLoftError::InvalidInput(
                "non-finite control point".into(),
            ));
        }
        Ok(Self {
            degree,
            knots,
            ctrl,
        })
    }

    /// Creates a non-rational clamped B-spline curve from 3-D control points (`w = 1`).
    pub fn from_points(
        degree: usize,
        knots: Vec<f64>,
        points: &[P3],
    ) -> Result<Self, GuidedLoftError> {
        let ctrl = points.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect();
        Self::new(degree, knots, ctrl)
    }

    /// Parameter domain `(t_min, t_max)`.
    #[inline]
    pub fn domain(&self) -> (f64, f64) {
        (self.knots[self.degree], self.knots[self.ctrl.len()])
    }

    /// Evaluates the homogeneous point `[wx, wy, wz, w]` at `t`.
    pub fn eval_hom(&self, t: f64) -> [f64; 4] {
        let n = self.ctrl.len();
        let p = self.degree;
        let basis = bspline_basis_1d(&self.knots, p, n, t);
        let mut acc = [0.0_f64; 4];
        for (i, &b) in basis.iter().enumerate() {
            if b != 0.0 {
                let c = self.ctrl[i];
                for k in 0..4 {
                    acc[k] += b * c[k];
                }
            }
        }
        acc
    }

    /// Evaluates the projected Euclidean 3-D point `C(t)` (returns `None` if `w == 0`).
    pub fn eval(&self, t: f64) -> Option<P3> {
        let h = self.eval_hom(t);
        (h[3].abs() > 0.0 && h[3].is_finite()).then(|| [h[0] / h[3], h[1] / h[3], h[2] / h[3]])
    }

    /// Scales every homogeneous control point by positive scalar `s` (leaves the
    /// projected 3-D curve unchanged while multiplying `W(t)` by `s`).
    pub fn scale_homogeneous(&mut self, s: f64) {
        for c in &mut self.ctrl {
            for v in c.iter_mut() {
                *v *= s;
            }
        }
    }

    /// Inserts knot `u` once via exact Böhm knot insertion (Piegl & Tiller A5.1).
    pub fn insert_knot(&mut self, u: f64) -> Result<(), GuidedLoftError> {
        let p = self.degree;
        let n = self.ctrl.len();
        let (t0, t1) = self.domain();
        if !(u >= t0 && u <= t1) {
            return Err(GuidedLoftError::InvalidInput(
                "inserted knot outside curve domain".into(),
            ));
        }
        let mut k = p;
        while k + 1 < n && self.knots[k + 1] <= u {
            k += 1;
        }
        let mut next_ctrl = Vec::with_capacity(n + 1);
        for i in 0..=n {
            if i <= k.saturating_sub(p) {
                next_ctrl.push(self.ctrl[i]);
            } else if i > k {
                next_ctrl.push(self.ctrl[i - 1]);
            } else {
                let denom = self.knots[i + p] - self.knots[i];
                let alpha = if denom > 0.0 {
                    (u - self.knots[i]) / denom
                } else {
                    0.0
                };
                let omt = 1.0 - alpha;
                let a = self.ctrl[i - 1];
                let b = self.ctrl[i];
                next_ctrl.push([
                    omt * a[0] + alpha * b[0],
                    omt * a[1] + alpha * b[1],
                    omt * a[2] + alpha * b[2],
                    omt * a[3] + alpha * b[3],
                ]);
            }
        }
        self.knots.insert(k + 1, u);
        self.ctrl = next_ctrl;
        Ok(())
    }

    /// Ensures knot `u` has multiplicity at least `target_mult` (capped at `degree`).
    pub fn ensure_knot_multiplicity(
        &mut self,
        u: f64,
        target_mult: usize,
    ) -> Result<(), GuidedLoftError> {
        let want = target_mult.min(self.degree);
        let cur = self
            .knots
            .iter()
            .filter(|&&k| (k - u).abs() <= 1.0e-14)
            .count();
        for _ in cur..want {
            self.insert_knot(u)?;
        }
        Ok(())
    }

    /// Raises the curve degree by 1 via exact Bézier span decomposition, degree
    /// elevation, and clamped concatenation.
    pub fn elevate_degree_once(&self) -> Result<Self, GuidedLoftError> {
        let p = self.degree;
        let mut work = self.clone();
        let mut breaks = unique_knots(&work.knots);
        if breaks.len() < 2 {
            return Err(GuidedLoftError::InvalidInput(
                "degenerate knot vector".into(),
            ));
        }
        // Insert every interior breakpoint to multiplicity p so spans decouple cleanly.
        for &u in &breaks[1..breaks.len() - 1] {
            work.ensure_knot_multiplicity(u, p)?;
        }
        // Extract each Bezier span, elevate p -> p + 1, and reassemble with mult p + 1 at breaks.
        let n_spans = breaks.len() - 1;
        let new_p = p + 1;
        let mut new_ctrl: Vec<[f64; 4]> = Vec::new();
        let mut new_knots: Vec<f64> = Vec::new();
        for _ in 0..=new_p {
            new_knots.push(breaks[0]);
        }
        for s in 0..n_spans {
            let start = s * p;
            let span_ctrl = &work.ctrl[start..=start + p];
            let mut elev = Vec::with_capacity(new_p + 1);
            elev.push(span_ctrl[0]);
            for i in 1..=p {
                let alpha = (i as f64) / (new_p as f64);
                let omt = 1.0 - alpha;
                let a = span_ctrl[i - 1];
                let b = span_ctrl[i];
                elev.push([
                    alpha * a[0] + omt * b[0],
                    alpha * a[1] + omt * b[1],
                    alpha * a[2] + omt * b[2],
                    alpha * a[3] + omt * b[3],
                ]);
            }
            elev.push(span_ctrl[p]);
            if s == 0 {
                new_ctrl.extend_from_slice(&elev);
            } else {
                new_ctrl.extend_from_slice(&elev[1..]);
            }
            let mult = if s + 1 == n_spans { new_p + 1 } else { new_p };
            for _ in 0..mult {
                new_knots.push(breaks[s + 1]);
            }
        }
        breaks.clear();
        Self::new(new_p, new_knots, new_ctrl)
    }

    /// Affinely remaps the entire knot vector from `[a0, a1]` onto `[b0, b1]`.
    pub fn remap_domain(&mut self, b0: f64, b1: f64) -> Result<(), GuidedLoftError> {
        let (a0, a1) = self.domain();
        if !(b1 > b0 && a1 > a0) {
            return Err(GuidedLoftError::InvalidInput(
                "invalid domain remap bounds".into(),
            ));
        }
        let scale = (b1 - b0) / (a1 - a0);
        for k in &mut self.knots {
            *k = b0 + (*k - a0) * scale;
        }
        // Pin exact endpoints to eliminate floating drift.
        let p = self.degree;
        let n = self.ctrl.len();
        for k in &mut self.knots[..=p] {
            *k = b0;
        }
        for k in &mut self.knots[n..] {
            *k = b1;
        }
        Ok(())
    }
}

/// Theorem 3.1: Exact piecewise-affine reparameterization `C ∘ φ` mapping
/// ordered target crossing parameters `b_i` to source crossing parameters `a_i`
/// (`φ(b_i) = a_i`).
///
/// Preserves the exact curve image, exact degree bound `<= p`, and exact
/// crossing points `(C ∘ φ)(b_i) = C(a_i)` by inserting every interior `a_i`
/// to multiplicity `p` and affinely remapping each sub-interval `[a_i, a_{i+1}]`
/// onto `[b_i, b_{i+1}]`.
pub fn reparameterize_piecewise_affine(
    curve: &HomCurve,
    source_a: &[f64],
    target_b: &[f64],
) -> Result<HomCurve, GuidedLoftError> {
    let m = source_a.len();
    if m < 2 || target_b.len() != m {
        return Err(GuidedLoftError::InvalidInput(
            "piecewise-affine map requires >= 2 matching parameter pairs".into(),
        ));
    }
    if source_a.windows(2).any(|w| !(w[1] > w[0])) || target_b.windows(2).any(|w| !(w[1] > w[0])) {
        return Err(GuidedLoftError::InvalidInput(
            "source and target crossing parameters must be strictly increasing".into(),
        ));
    }
    let (dom0, dom1) = curve.domain();
    if (source_a[0] - dom0).abs() > 1.0e-12 || (source_a[m - 1] - dom1).abs() > 1.0e-12 {
        return Err(GuidedLoftError::InvalidInput(
            "source crossing endpoints must match curve domain".into(),
        ));
    }

    let p = curve.degree;
    let mut split = curve.clone();
    // Insert every interior crossing a_i to multiplicity p so C^0 breaks align with phi-breaks.
    for &a in &source_a[1..m - 1] {
        split.ensure_knot_multiplicity(a, p)?;
    }

    // Map every knot k in split.knots through the inverse piecewise-affine map phi^{-1}:
    // for k in [a_i, a_{i+1}], map linearly into [b_i, b_{i+1}].
    let mut new_knots = Vec::with_capacity(split.knots.len());
    for &k in &split.knots {
        let mut seg = m - 2;
        for i in 0..(m - 1) {
            if k <= source_a[i + 1] + 1.0e-14 {
                seg = i;
                break;
            }
        }
        let a0 = source_a[seg];
        let a1 = source_a[seg + 1];
        let b0 = target_b[seg];
        let b1 = target_b[seg + 1];
        let t = ((k - a0) / (a1 - a0)).clamp(0.0, 1.0);
        let mapped = if (k - a0).abs() <= 1.0e-14 {
            b0
        } else if (k - a1).abs() <= 1.0e-14 {
            b1
        } else {
            b0 + t * (b1 - b0)
        };
        new_knots.push(mapped);
    }
    // Enforce exact clamped endpoints.
    let n = split.ctrl.len();
    for k in &mut new_knots[..=p] {
        *k = target_b[0];
    }
    for k in &mut new_knots[n..] {
        *k = target_b[m - 1];
    }
    HomCurve::new(p, new_knots, split.ctrl)
}

/// Makes a family of homogeneous B-spline curves compatible: raises all curves
/// to the common maximum degree, remaps to `[0, 1]` (or the first curve's
/// domain), and inserts the union of all interior knots so every curve shares
/// one identical clamped knot vector.
pub fn make_curves_compatible(curves: &[HomCurve]) -> Result<Vec<HomCurve>, GuidedLoftError> {
    if curves.is_empty() {
        return Err(GuidedLoftError::InvalidInput("empty curve family".into()));
    }
    let max_deg = curves.iter().map(|c| c.degree).max().unwrap_or(1);
    let (dom0, dom1) = curves[0].domain();
    let mut out = Vec::with_capacity(curves.len());
    for c in curves {
        let mut cur = c.clone();
        cur.remap_domain(dom0, dom1)?;
        while cur.degree < max_deg {
            cur = cur.elevate_degree_once()?;
        }
        out.push(cur);
    }
    // Compute union of interior knots with maximum multiplicity across all curves.
    let mut union: Vec<(f64, usize)> = Vec::new();
    for c in &out {
        let mut i = max_deg + 1;
        let end = c.ctrl.len();
        while i < end {
            let k = c.knots[i];
            let mut mult = 1usize;
            while i + mult < end && (c.knots[i + mult] - k).abs() <= 1.0e-13 {
                mult += 1;
            }
            if let Some(slot) = union.iter_mut().find(|(uk, _)| (*uk - k).abs() <= 1.0e-13) {
                slot.1 = slot.1.max(mult);
            } else {
                union.push((k, mult));
            }
            i += mult;
        }
    }
    union.sort_by(|a, b| a.0.total_cmp(&b.0));
    for c in &mut out {
        for &(k, mult) in &union {
            c.ensure_knot_multiplicity(k, mult)?;
        }
    }
    Ok(out)
}

// ============================================================================
// L2: Double-Reflection Rotation-Minimizing Frames (RMF, Theorem 3.2)
// ============================================================================

/// Explicit closure / twist law for closed-spine RMF sweeps (Theorem 3.2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HolonomyPolicy {
    /// Open centerline (no closure constraint).
    Open,
    /// Closed centerline: measure the signed holonomy angle `θ_h ∈ (-π, π]`
    /// and distribute linear counter-twist `-θ_h * s_k / L` across stations.
    DistributeLinearTwist,
    /// Closed centerline: refuse if `|θ_h| > tol`.
    RefuseNonZeroHolonomy {
        /// Maximum allowed holonomy angle in radians.
        tol: f64,
    },
}

/// One orthonormal frame `(origin, tangent, normal_u, binormal_v)` along a spine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RmfFrame {
    /// Spine station point `X_i`.
    pub origin: P3,
    /// Unit tangent `T_i`.
    pub tangent: P3,
    /// Unit principal transport axis `U_i` (`U_i · T_i = 0`).
    pub u_axis: P3,
    /// Unit binormal `V_i = T_i × U_i`.
    pub v_axis: P3,
}

/// Output of discrete Double-Reflection RMF computation.
#[derive(Clone, Debug, PartialEq)]
pub struct RmfResult {
    /// Computed frames, aligned with input stations.
    pub frames: Vec<RmfFrame>,
    /// Maximum orthogonality / unit-length residual across all frames.
    pub max_ortho_error: f64,
    /// Measured holonomy angle (radians) for closed spines (`0.0` for open).
    pub holonomy_angle: f64,
}

/// Computes discrete Bishop parallel-transport frames along ordered spine
/// stations `(points, tangents)` using Wang et al.'s Double-Reflection RMF
/// (Theorem 3.2), with guards for zero steps, degenerate reflection vectors,
/// and explicit closed-spine holonomy handling.
pub fn compute_rmf(
    points: &[P3],
    tangents: &[P3],
    initial_u: Option<P3>,
    policy: HolonomyPolicy,
) -> Result<RmfResult, GuidedLoftError> {
    let n = points.len();
    if n < 2 || tangents.len() != n {
        return Err(GuidedLoftError::InvalidInput(
            "RMF requires >= 2 stations with matching tangents".into(),
        ));
    }
    let mut unit_t = Vec::with_capacity(n);
    for (i, &t) in tangents.iter().enumerate() {
        let len = norm(t);
        if !(len > 1.0e-12 && len.is_finite()) {
            return Err(GuidedLoftError::InvalidInput(format!(
                "degenerate spine tangent at station {i}"
            )));
        }
        unit_t.push([t[0] / len, t[1] / len, t[2] / len]);
    }

    // Build initial orthonormal U_0 orthogonal to T_0.
    let t0 = unit_t[0];
    let mut u0 = match initial_u {
        Some(hint) => {
            let proj = dot(hint, t0);
            let orth = [
                hint[0] - proj * t0[0],
                hint[1] - proj * t0[1],
                hint[2] - proj * t0[2],
            ];
            let l = norm(orth);
            if !(l > 1.0e-12 && l.is_finite()) {
                return Err(GuidedLoftError::InvalidInput(
                    "initial RMF normal is parallel to initial tangent".into(),
                ));
            }
            [orth[0] / l, orth[1] / l, orth[2] / l]
        }
        None => {
            // Deterministic least-aligned world axis.
            let ref_ax = if t0[0].abs() <= t0[1].abs() && t0[0].abs() <= t0[2].abs() {
                [1.0, 0.0, 0.0]
            } else if t0[1].abs() <= t0[2].abs() {
                [0.0, 1.0, 0.0]
            } else {
                [0.0, 0.0, 1.0]
            };
            let c = cross(t0, ref_ax);
            let l = norm(c);
            [c[0] / l, c[1] / l, c[2] / l]
        }
    };
    let v0 = cross(t0, u0);
    let mut frames = Vec::with_capacity(n);
    frames.push(RmfFrame {
        origin: points[0],
        tangent: t0,
        u_axis: u0,
        v_axis: v0,
    });

    let mut arc_len = vec![0.0_f64; n];
    for i in 0..(n - 1) {
        let v1 = sub(points[i + 1], points[i]);
        let c1 = dot(v1, v1);
        arc_len[i + 1] = arc_len[i] + c1.sqrt();
        let ti = unit_t[i];
        let ti1 = unit_t[i + 1];
        let u_next = if c1 <= 1.0e-24 {
            // Zero-length step guard: parallel-transport by minimal rotation from T_i to T_{i+1}.
            minimal_rotation_transport(u0, ti, ti1)
        } else {
            // First reflection across plane normal to v1.
            let r_l = reflect(u0, v1, c1);
            let t_l = reflect(ti, v1, c1);
            let v2 = sub(ti1, t_l);
            let c2 = dot(v2, v2);
            if c2 <= 1.0e-24 {
                // Degenerate second reflection guard: t_l already matches ti1.
                r_l
            } else {
                reflect(r_l, v2, c2)
            }
        };
        // Re-orthonormalize against T_{i+1}.
        let proj = dot(u_next, ti1);
        let orth = [
            u_next[0] - proj * ti1[0],
            u_next[1] - proj * ti1[1],
            u_next[2] - proj * ti1[2],
        ];
        let l = norm(orth);
        if !(l > 1.0e-12 && l.is_finite()) {
            return Err(GuidedLoftError::InvalidInput(format!(
                "degenerate RMF transport at station {}",
                i + 1
            )));
        }
        u0 = [orth[0] / l, orth[1] / l, orth[2] / l];
        let v_next = cross(ti1, u0);
        frames.push(RmfFrame {
            origin: points[i + 1],
            tangent: ti1,
            u_axis: u0,
            v_axis: v_next,
        });
    }

    // Closed-spine holonomy handling.
    let mut holonomy_angle = 0.0_f64;
    if !matches!(policy, HolonomyPolicy::Open) {
        let f_first = frames[0];
        let f_last = frames[n - 1];
        // Signed angle from U_{n-1} to U_0 in the initial normal plane (U_0, V_0).
        let cos_a = dot(f_last.u_axis, f_first.u_axis).clamp(-1.0, 1.0);
        let sin_a = dot(f_last.u_axis, f_first.v_axis).clamp(-1.0, 1.0);
        holonomy_angle = sin_a.atan2(cos_a);
        match policy {
            HolonomyPolicy::Open => {}
            HolonomyPolicy::RefuseNonZeroHolonomy { tol } => {
                if holonomy_angle.abs() > tol {
                    return Err(GuidedLoftError::ClosedSpineHolonomy {
                        angle: holonomy_angle,
                        tol,
                    });
                }
            }
            HolonomyPolicy::DistributeLinearTwist => {
                let total_l = arc_len[n - 1];
                if total_l > 1.0e-12 && holonomy_angle.abs() > 1.0e-15 {
                    for (i, frame) in frames.iter_mut().enumerate() {
                        let frac = arc_len[i] / total_l;
                        let angle = -holonomy_angle * frac;
                        let (s, c) = angle.sin_cos();
                        let u = frame.u_axis;
                        let v = frame.v_axis;
                        frame.u_axis = [
                            c * u[0] + s * v[0],
                            c * u[1] + s * v[1],
                            c * u[2] + s * v[2],
                        ];
                        frame.v_axis = cross(frame.tangent, frame.u_axis);
                    }
                }
            }
        }
    }

    let mut max_ortho_error = 0.0_f64;
    for f in &frames {
        let e = dot(f.tangent, f.u_axis)
            .abs()
            .max(dot(f.tangent, f.v_axis).abs())
            .max(dot(f.u_axis, f.v_axis).abs())
            .max((norm(f.u_axis) - 1.0).abs())
            .max((norm(f.v_axis) - 1.0).abs());
        max_ortho_error = max_ortho_error.max(e);
    }

    Ok(RmfResult {
        frames,
        max_ortho_error,
        holonomy_angle,
    })
}

#[inline]
fn reflect(v: P3, n: P3, n_sq: f64) -> P3 {
    let k = 2.0 * dot(v, n) / n_sq;
    [v[0] - k * n[0], v[1] - k * n[1], v[2] - k * n[2]]
}

fn minimal_rotation_transport(u: P3, t0: P3, t1: P3) -> P3 {
    let axis = cross(t0, t1);
    let sin_a = norm(axis);
    if sin_a <= 1.0e-14 {
        return u;
    }
    let k = [axis[0] / sin_a, axis[1] / sin_a, axis[2] / sin_a];
    let cos_a = dot(t0, t1).clamp(-1.0, 1.0);
    let kxu = cross(k, u);
    let kdu = dot(k, u);
    [
        u[0] * cos_a + kxu[0] * sin_a + k[0] * kdu * (1.0 - cos_a),
        u[1] * cos_a + kxu[1] * sin_a + k[1] * kdu * (1.0 - cos_a),
        u[2] * cos_a + kxu[2] * sin_a + k[2] * kdu * (1.0 - cos_a),
    ]
}

/// Builds a closed, consistently oriented `LeafSolid` by transporting a 2-D
/// CCW polygonal profile along an RMF spine (L2), with exact bilinear side
/// `RationalNet`s and planar end caps (or closed periodic loop when `closed`).
///
/// The resulting `LeafSolid` enters the live R2–R6 Boolean pipeline directly.
pub fn build_centerline_loft_leaf(
    profile_2d: &[[f64; 2]],
    rmf: &RmfResult,
    closed_spine: bool,
) -> Result<LeafSolid, GuidedLoftError> {
    let m = profile_2d.len();
    let n = rmf.frames.len();
    if m < 3 || n < 2 {
        return Err(GuidedLoftError::InvalidInput(
            "centerline loft requires profile with >= 3 vertices and >= 2 frames".into(),
        ));
    }
    let mut k = AuthoredK::default();
    let station_count = if closed_spine { n - 1 } else { n };
    if closed_spine && station_count < 3 {
        return Err(GuidedLoftError::InvalidInput(
            "closed centerline loft requires >= 4 frames (last == first)".into(),
        ));
    }
    let mut rings: Vec<Vec<usize>> = Vec::with_capacity(station_count);
    for s in 0..station_count {
        let f = rmf.frames[s];
        let mut ring = Vec::with_capacity(m);
        for &[px, py] in profile_2d {
            let p = [
                f.origin[0] + px * f.u_axis[0] + py * f.v_axis[0],
                f.origin[1] + px * f.u_axis[1] + py * f.v_axis[1],
                f.origin[2] + px * f.u_axis[2] + py * f.v_axis[2],
            ];
            ring.push(k.vertex(p));
        }
        rings.push(ring);
    }

    let band_count = if closed_spine {
        station_count
    } else {
        station_count - 1
    };
    for s in 0..band_count {
        let s_next = (s + 1) % station_count;
        for i in 0..m {
            let j = (i + 1) % m;
            let v00 = rings[s][i];
            let v10 = rings[s][j];
            let v11 = rings[s_next][j];
            let v01 = rings[s_next][i];
            let p00 = k.vertices[v00];
            let p10 = k.vertices[v10];
            let p11 = k.vertices[v11];
            let p01 = k.vertices[v01];
            let net = RationalNet::from_parts(
                1,
                1,
                vec![0.0, 0.0, 1.0, 1.0],
                vec![0.0, 0.0, 1.0, 1.0],
                vec![p00, p10, p01, p11],
                vec![1.0; 4],
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            );
            k.face_with_net(&[v00, v10, v11, v01], &[EdgeGeom::Line; 4], net);
        }
    }

    if !closed_spine {
        // Start cap (reversed so outward normal points along -T_0).
        let start_cap: Vec<usize> = rings[0].iter().rev().copied().collect();
        k.face_with_net(&start_cap, &vec![EdgeGeom::Line; m], None);
        // End cap (CCW so outward normal points along +T_{n-1}).
        k.face_with_net(&rings[station_count - 1], &vec![EdgeGeom::Line; m], None);
    }

    let boundary = k.boundary().ok_or_else(|| {
        GuidedLoftError::InvalidInput("failed to build LeafBoundary for centerline loft".into())
    })?;
    Ok(LeafSolid::from_boundary(k.digest(), boundary))
}

// ============================================================================
// L3/L4: Banded Totally-Positive Collocation Solver (ported from construct/banded.rs)
// ============================================================================

/// No-pivot LU factorization of a banded totally-positive B-spline collocation
/// matrix (de Boor–Pinkus: growth factor 1 without pivoting; ported from
/// `construct/banded.rs`, Proposition 3.5).
#[derive(Clone, Debug)]
pub struct BandedFactor {
    order: usize,
    half_bandwidth: usize,
    stride: usize,
    band_lu: Vec<f64>,
    min_pivot_abs: f64,
}

impl BandedFactor {
    /// Factors a row-major square `n x n` totally-positive collocation matrix
    /// without pivoting. Refuses `SingularInterpolationSystem` on any pivot
    /// with `|pivot| <= 1e-14`.
    pub fn factor(matrix: &[f64], order: usize) -> Result<Self, GuidedLoftError> {
        if order == 0 || matrix.len() != order * order {
            return Err(GuidedLoftError::InvalidInput(
                "banded factor requires non-empty square matrix".into(),
            ));
        }
        let mut q = 0usize;
        for row in 0..order {
            for col in 0..order {
                if matrix[row * order + col] != 0.0 {
                    q = q.max(row.abs_diff(col));
                }
            }
        }
        let stride = 2 * q + 1;
        let mut band_lu = vec![0.0_f64; order * stride];
        for row in 0..order {
            let col_lo = row.saturating_sub(q);
            let col_hi = (row + q).min(order - 1);
            for col in col_lo..=col_hi {
                band_lu[row * stride + (col + q - row)] = matrix[row * order + col];
            }
        }

        let mut min_pivot_abs = f64::INFINITY;
        for k in 0..order {
            let pivot = band_lu[k * stride + q];
            if !pivot.is_finite() || pivot.abs() <= 1.0e-14 {
                return Err(GuidedLoftError::SingularInterpolationSystem { row: k });
            }
            min_pivot_abs = min_pivot_abs.min(pivot.abs());
            let i_hi = (k + q).min(order - 1);
            let j_hi = (k + q).min(order - 1);
            for i in (k + 1)..=i_hi {
                let mult = band_lu[i * stride + (q + k - i)] / pivot;
                band_lu[i * stride + (q + k - i)] = mult;
                for j in (k + 1)..=j_hi {
                    let a_ij = band_lu[i * stride + (q + j - i)];
                    let a_kj = band_lu[k * stride + (q + j - k)];
                    band_lu[i * stride + (q + j - i)] = a_ij - mult * a_kj;
                }
            }
        }
        Ok(Self {
            order,
            half_bandwidth: q,
            stride,
            band_lu,
            min_pivot_abs,
        })
    }

    #[inline]
    fn at(&self, row: usize, col: usize) -> f64 {
        self.band_lu[row * self.stride + (col + self.half_bandwidth - row)]
    }

    /// Smallest absolute pivot magnitude seen during factorization (conditioning indicator).
    #[inline]
    pub fn min_pivot_abs(&self) -> f64 {
        self.min_pivot_abs
    }

    /// Solves `A * X = rhs` across all 4 homogeneous channels reusing this cached factorization.
    pub fn solve_homogeneous(&self, rhs: &[[f64; 4]]) -> Result<Vec<[f64; 4]>, GuidedLoftError> {
        if rhs.len() != self.order {
            return Err(GuidedLoftError::InvalidInput(
                "RHS length does not match banded factor order".into(),
            ));
        }
        let mut out = vec![[0.0_f64; 4]; self.order];
        let mut y = vec![0.0_f64; self.order];
        for c in 0..4 {
            for i in 0..self.order {
                let mut acc = rhs[i][c];
                let k_lo = i.saturating_sub(self.half_bandwidth);
                for k in k_lo..i {
                    acc -= self.at(i, k) * y[k];
                }
                y[i] = acc;
            }
            for i in (0..self.order).rev() {
                let mut acc = y[i];
                let k_hi = (i + self.half_bandwidth).min(self.order - 1);
                for k in (i + 1)..=k_hi {
                    acc -= self.at(i, k) * out[k][c];
                }
                let pivot = self.at(i, i);
                if pivot.abs() <= 1.0e-15 {
                    return Err(GuidedLoftError::SingularInterpolationSystem { row: i });
                }
                out[i][c] = acc / pivot;
            }
        }
        Ok(out)
    }
}

/// Computes the Piegl & Tiller averaged clamped knot vector for strictly
/// increasing stations `stations` and degree `degree`.
pub fn averaged_knot_vector(stations: &[f64], degree: usize) -> Result<Vec<f64>, GuidedLoftError> {
    let n = stations.len();
    if n < degree + 1 || degree == 0 {
        return Err(GuidedLoftError::InvalidInput(
            "station count must be >= degree + 1".into(),
        ));
    }
    if stations.windows(2).any(|w| !(w[1] > w[0])) {
        return Err(GuidedLoftError::InvalidInput(
            "stations must be strictly increasing".into(),
        ));
    }
    let mut knots = Vec::with_capacity(n + degree + 1);
    for _ in 0..=degree {
        knots.push(stations[0]);
    }
    for j in 1..(n - degree) {
        let mut sum = 0.0;
        for i in j..(j + degree) {
            sum += stations[i];
        }
        knots.push(sum / (degree as f64));
    }
    for _ in 0..=degree {
        knots.push(stations[n - 1]);
    }
    Ok(knots)
}

/// Builds the Schoenberg–Whitney banded collocation matrix for `stations` over `knots`.
pub fn collocation_matrix(
    stations: &[f64],
    knots: &[f64],
    degree: usize,
) -> Result<Vec<f64>, GuidedLoftError> {
    let n = stations.len();
    if knots.len() != n + degree + 1 {
        return Err(GuidedLoftError::InvalidInput(
            "knot length does not match station count + degree + 1".into(),
        ));
    }
    let mut mat = vec![0.0_f64; n * n];
    for (row, &t) in stations.iter().enumerate() {
        let basis = bspline_basis_1d(knots, degree, n, t);
        mat[row * n..(row + 1) * n].copy_from_slice(&basis);
    }
    Ok(mat)
}

// ============================================================================
// L3/L4: Factorized Gordon Surface & Rational Compatibility (ported from gordon.rs)
// ============================================================================

/// Explicit crossing-reconciliation policy (Proposition 3.4: never silently average!).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CrossingPolicy {
    /// Refuse if any crossing `‖P_j(u_i) - G_i(v_j)‖ > tol`; use `P_j(u_i)` as `Q_{ij}`.
    Strict {
        /// Maximum allowed crossing gap.
        tol: f64,
    },
    /// Keep profiles authoritative (`Q_{ij} = P_j(u_i)`), refusing if discrepancy `> tol`.
    PreserveProfiles {
        /// Maximum allowed crossing discrepancy.
        tol: f64,
    },
    /// Keep guides authoritative (`Q_{ij} = G_i(v_j)`), refusing if discrepancy `> tol`.
    PreserveGuides {
        /// Maximum allowed crossing discrepancy.
        tol: f64,
    },
}

/// Diagnostic evidence returned alongside a constructed Gordon [`RationalNet`].
#[derive(Clone, Debug, PartialEq)]
pub struct GordonReport {
    /// Largest Euclidean crossing gap `max_{i,j} ‖P_j(u_i) - G_i(v_j)‖`.
    pub max_crossing_gap: f64,
    /// Maximum signed log-weight cycle residual around the crossing bipartite graph.
    pub max_log_cycle_residual: f64,
    /// Minimum extracted Bézier homogeneous weight across all spans of the Gordon net.
    pub min_bezier_weight: f64,
    /// True when every extracted Bézier weight across all spans is strictly positive
    /// (certifying global `W(u, v) > 0` by the Bernstein convex-hull property).
    pub denominator_certified_positive: bool,
    /// Smallest absolute pivots of the two cached 1-D banded factorizations `(u, v)`.
    pub min_pivots: (f64, f64),
}

/// Factorized Gordon transfinite surface `S = S_u + S_v - S_uv` (Theorems 3.3–3.5,
/// Prop 3.4, ported from `construct/gordon.rs` onto live `RationalNet`).
///
/// - `profiles`: `J` curves running in `u` (one per `stations_v[j]`).
/// - `guides`: `I` curves running in `v` (one per `stations_u[i]`).
/// - Enforces explicit crossing compatibility (`CrossingPolicy`, no silent averaging).
/// - Solves positive per-curve homogeneous rescaling `a_j w_j(u_i) = b_i z_i(v_j)`
///   and checks the signed log-weight sum around every cycle of the crossing
///   bipartite graph.
/// - Performs ONLY two 1-D banded LU factorizations (`factor_u` and `factor_v`).
/// - Audits strict denominator positivity over the full domain via M3's
///   `SeparableExtractor`, refusing `NonPositiveGordonDenominator` if `W <= 0`.
pub fn gordon_surface(
    profiles: &[HomCurve],
    guides: &[HomCurve],
    stations_u: &[f64],
    stations_v: &[f64],
    policy: CrossingPolicy,
) -> Result<(RationalNet, GordonReport), GuidedLoftError> {
    let n_u = guides.len();
    let n_v = profiles.len();
    if n_u < 2 || n_v < 2 || stations_u.len() != n_u || stations_v.len() != n_v {
        return Err(GuidedLoftError::InvalidInput(
            "Gordon network requires >= 2 profiles and >= 2 guides matching station counts".into(),
        ));
    }

    // 1. Make each family compatible independently.
    let mut profs = make_curves_compatible(profiles)?;
    let mut gds = make_curves_compatible(guides)?;
    // Remap profiles to [stations_u[0], stations_u[n_u-1]] and guides to [stations_v[0], stations_v[n_v-1]].
    for p in &mut profs {
        p.remap_domain(stations_u[0], stations_u[n_u - 1])?;
    }
    for g in &mut gds {
        g.remap_domain(stations_v[0], stations_v[n_v - 1])?;
    }

    // 2. Check crossing positions (Proposition 3.4: no silent averaging!).
    let (tol, auth_guides) = match policy {
        CrossingPolicy::Strict { tol } => (tol, false),
        CrossingPolicy::PreserveProfiles { tol } => (tol, false),
        CrossingPolicy::PreserveGuides { tol } => (tol, true),
    };
    let mut max_crossing_gap = 0.0_f64;
    let mut w_prof = vec![vec![0.0_f64; n_u]; n_v];
    let mut w_guide = vec![vec![0.0_f64; n_u]; n_v];
    for j in 0..n_v {
        for i in 0..n_u {
            let hp = profs[j].eval_hom(stations_u[i]);
            let hg = gds[i].eval_hom(stations_v[j]);
            if !(hp[3] > 0.0 && hp[3].is_finite() && hg[3] > 0.0 && hg[3].is_finite()) {
                return Err(GuidedLoftError::InvalidInput(
                    "crossing weights must be strictly positive and finite".into(),
                ));
            }
            w_prof[j][i] = hp[3];
            w_guide[j][i] = hg[3];
            let pp = [hp[0] / hp[3], hp[1] / hp[3], hp[2] / hp[3]];
            let pg = [hg[0] / hg[3], hg[1] / hg[3], hg[2] / hg[3]];
            let gap = norm(sub(pp, pg));
            max_crossing_gap = max_crossing_gap.max(gap);
            if gap > tol {
                return Err(GuidedLoftError::IncompatibleCrossingNetwork {
                    guide: i,
                    profile: j,
                    gap,
                    tol,
                });
            }
        }
    }

    // 3. Rational compatibility: check signed log-weight cycle sum over the
    //    complete crossing bipartite graph and solve positive rescalings a_j, b_i.
    //    We want ln(a_j) - ln(b_i) = ln(w_guide[j][i]) - ln(w_prof[j][i]).
    //    Fix ln(a_0) = 0 -> ln(b_i) = ln(w_prof[0][i]) - ln(w_guide[0][i]),
    //    then ln(a_j) = ln(b_0) + ln(w_guide[j][0]) - ln(w_prof[j][0]).
    let mut log_b = vec![0.0_f64; n_u];
    for i in 0..n_u {
        log_b[i] = w_prof[0][i].ln() - w_guide[0][i].ln();
    }
    let mut log_a = vec![0.0_f64; n_v];
    for j in 1..n_v {
        log_a[j] = log_b[0] + w_guide[j][0].ln() - w_prof[j][0].ln();
    }
    let mut max_log_cycle_residual = 0.0_f64;
    let log_tol = 1.0e-7;
    for j in 0..n_v {
        for i in 0..n_u {
            let lhs = log_a[j] - log_b[i];
            let rhs = w_guide[j][i].ln() - w_prof[j][i].ln();
            let res = (lhs - rhs).abs();
            max_log_cycle_residual = max_log_cycle_residual.max(res);
            if res > log_tol {
                return Err(GuidedLoftError::RationalWeightCycleMismatch {
                    max_log_residual: res,
                    tol: log_tol,
                });
            }
        }
    }
    for j in 0..n_v {
        profs[j].scale_homogeneous(log_a[j].exp());
    }
    for i in 0..n_u {
        gds[i].scale_homogeneous(log_b[i].exp());
    }

    // 4. Two 1-D banded totally-positive factorizations (Proposition 3.5).
    let interp_deg_u = (n_u - 1).min(3);
    let interp_deg_v = (n_v - 1).min(3);
    let interp_knots_u = averaged_knot_vector(stations_u, interp_deg_u)?;
    let interp_knots_v = averaged_knot_vector(stations_v, interp_deg_v)?;
    let mat_u = collocation_matrix(stations_u, &interp_knots_u, interp_deg_u)?;
    let mat_v = collocation_matrix(stations_v, &interp_knots_v, interp_deg_v)?;
    let factor_u = BandedFactor::factor(&mat_u, n_u)?;
    let factor_v = BandedFactor::factor(&mat_v, n_v)?;

    // 5. Build the three component homogeneous tensor-product surfaces:
    //    - S_u: loft profiles along v using factor_v (basis: prof_u x interp_v)
    //    - S_v: loft guides along u using factor_u (basis: interp_u x guide_v)
    //    - S_uv: interpolate crossing values Q_{ij} through factor_u then factor_v
    //      (basis: interp_u x interp_v)
    let su = loft_family_u(&profs, &factor_v, &interp_knots_v, interp_deg_v)?;
    let sv = loft_family_v(&gds, &factor_u, &interp_knots_u, interp_deg_u)?;

    // Crossing network rows (authoritative family per CrossingPolicy, never averaged).
    let mut corr_rows: Vec<HomCurve> = Vec::with_capacity(n_v);
    for j in 0..n_v {
        let mut rhs = Vec::with_capacity(n_u);
        for i in 0..n_u {
            let q = if auth_guides {
                gds[i].eval_hom(stations_v[j])
            } else {
                profs[j].eval_hom(stations_u[i])
            };
            rhs.push(q);
        }
        let solved = factor_u.solve_homogeneous(&rhs)?;
        corr_rows.push(HomCurve::new(interp_deg_u, interp_knots_u.clone(), solved)?);
    }
    let suv = loft_family_u(&corr_rows, &factor_v, &interp_knots_v, interp_deg_v)?;

    // 6. Refine S_u, S_v, S_uv onto one common compatible (u, v) basis pair.
    let (su_c, sv_c, suv_c) = make_three_surfaces_compatible(su, sv, suv)?;

    // 7. Combine control nets pointwise: S = (S_u + S_v) - S_uv in fixed u-major order.
    let cu = su_c.ctrl.len();
    let cv = su_c.ctrl[0].len();
    let mut points = Vec::with_capacity(cu * cv);
    let mut weights = Vec::with_capacity(cu * cv);
    // RationalNet stores control points in `i + cu * j` order.
    for j in 0..cv {
        for i in 0..cu {
            let a = su_c.ctrl[i][j];
            let b = sv_c.ctrl[i][j];
            let c = suv_c.ctrl[i][j];
            let h = [
                (a[0] + b[0]) - c[0],
                (a[1] + b[1]) - c[1],
                (a[2] + b[2]) - c[2],
                (a[3] + b[3]) - c[3],
            ];
            let w = h[3];
            if !w.is_finite() || w.abs() <= 1.0e-15 {
                return Err(GuidedLoftError::NonPositiveGordonDenominator { min_weight: w });
            }
            points.push([h[0] / w, h[1] / w, h[2] / w]);
            weights.push(w);
        }
    }

    // Normalize knot vectors into [0, 1]^2 for RationalNet.
    let ku = normalize_knots_unit(&su_c.knots_u, su_c.deg_u);
    let kv = normalize_knots_unit(&su_c.knots_v, su_c.deg_v);
    let net = RationalNet::from_parts(
        su_c.deg_u,
        su_c.deg_v,
        ku,
        kv,
        points,
        weights,
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    )
    .ok_or_else(|| GuidedLoftError::InvalidInput("Gordon RationalNet rejected".into()))?;

    // 8. Strict denominator positivity audit via M3 SeparableExtractor!
    let extractor = SeparableExtractor::from_net(&net).ok_or_else(|| {
        GuidedLoftError::InvalidInput("failed to build SeparableExtractor on Gordon net".into())
    })?;
    let (s_nu, s_nv) = extractor.span_counts();
    let mut min_bezier_weight = f64::INFINITY;
    for iu in 0..s_nu {
        for iv in 0..s_nv {
            let (grid, _) = extractor.extract_net_span_fp(&net, iu, iv).ok_or_else(|| {
                GuidedLoftError::InvalidInput("failed to extract Gordon span".into())
            })?;
            for row in &grid {
                for h in row {
                    min_bezier_weight = min_bezier_weight.min(h[3]);
                }
            }
        }
    }
    if !(min_bezier_weight > 0.0 && min_bezier_weight.is_finite()) {
        return Err(GuidedLoftError::NonPositiveGordonDenominator {
            min_weight: min_bezier_weight,
        });
    }

    Ok((
        net,
        GordonReport {
            max_crossing_gap,
            max_log_cycle_residual,
            min_bezier_weight,
            denominator_certified_positive: true,
            min_pivots: (factor_u.min_pivot_abs(), factor_v.min_pivot_abs()),
        },
    ))
}

/// Builds a closed `LeafSolid` whose side boundary is formed from `n_panels >= 3`
/// Gordon `RationalNet` panels meeting along the guide rails (e.g. a 4-sided
/// guide-rail lofted duct/hull), closed with planar end caps at `v = 0` and
/// `v = 1`. The resulting `LeafSolid` directly enters R2–R6 Boolean operations!
pub fn build_gordon_solid_leaf(panels: &[RationalNet]) -> Result<LeafSolid, GuidedLoftError> {
    let m = panels.len();
    if m < 3 {
        return Err(GuidedLoftError::InvalidInput(
            "Gordon solid requires >= 3 side panels forming a closed ring".into(),
        ));
    }
    let mut k = AuthoredK::default();
    let mut bot_ring = Vec::with_capacity(m);
    let mut top_ring = Vec::with_capacity(m);
    for (idx, net) in panels.iter().enumerate() {
        let p00 = net
            .eval_uv([0.0, 0.0])
            .ok_or_else(|| GuidedLoftError::InvalidInput(format!("panel {idx} corner (0,0)")))?;
        let p01 = net
            .eval_uv([0.0, 1.0])
            .ok_or_else(|| GuidedLoftError::InvalidInput(format!("panel {idx} corner (0,1)")))?;
        bot_ring.push(k.vertex(p00));
        top_ring.push(k.vertex(p01));
    }
    for i in 0..m {
        let j = (i + 1) % m;
        let v00 = bot_ring[i];
        let v10 = bot_ring[j];
        let v11 = top_ring[j];
        let v01 = top_ring[i];
        let is_line_u = |net: &RationalNet, v: f64| -> bool {
            let (Some(a), Some(mid), Some(b)) = (
                net.eval_uv([0.0, v]),
                net.eval_uv([0.5, v]),
                net.eval_uv([1.0, v]),
            ) else {
                return false;
            };
            let chord_mid = [
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ];
            norm(sub(mid, chord_mid)) <= 1.0e-9 * norm(sub(b, a)).max(1.0)
        };
        let bot_geom = if is_line_u(&panels[i], 0.0) {
            EdgeGeom::Line
        } else {
            EdgeGeom::Spline
        };
        let top_geom = if is_line_u(&panels[i], 1.0) {
            EdgeGeom::Line
        } else {
            EdgeGeom::Spline
        };
        k.face_with_net(
            &[v00, v10, v11, v01],
            &[bot_geom, EdgeGeom::Spline, top_geom, EdgeGeom::Spline],
            Some(panels[i].clone()),
        );
    }
    // Bottom cap (reversed so normal points -v) and top cap (+v).
    let bot_cap: Vec<usize> = bot_ring.iter().rev().copied().collect();
    k.face_with_net(&bot_cap, &vec![EdgeGeom::Line; m], None);
    k.face_with_net(&top_ring, &vec![EdgeGeom::Line; m], None);

    let boundary = k.boundary().ok_or_else(|| {
        GuidedLoftError::InvalidInput("failed to build LeafBoundary for Gordon solid".into())
    })?;
    Ok(LeafSolid::from_boundary(k.digest(), boundary))
}

// ============================================================================
// Internal tensor-product surface helpers
// ============================================================================

#[derive(Clone)]
struct HomSurface {
    deg_u: usize,
    deg_v: usize,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    /// Row-major `ctrl[i][j]` (`len == cu`, each row `len == cv`).
    ctrl: Vec<Vec<[f64; 4]>>,
}

fn loft_family_u(
    profiles: &[HomCurve],
    factor_v: &BandedFactor,
    knots_v: &[f64],
    deg_v: usize,
) -> Result<HomSurface, GuidedLoftError> {
    let cu = profiles[0].ctrl.len();
    let cv = profiles.len();
    let mut ctrl = vec![vec![[0.0_f64; 4]; cv]; cu];
    for i in 0..cu {
        let rhs: Vec<[f64; 4]> = profiles.iter().map(|p| p.ctrl[i]).collect();
        let solved = factor_v.solve_homogeneous(&rhs)?;
        ctrl[i] = solved;
    }
    Ok(HomSurface {
        deg_u: profiles[0].degree,
        deg_v,
        knots_u: profiles[0].knots.clone(),
        knots_v: knots_v.to_vec(),
        ctrl,
    })
}

fn loft_family_v(
    guides: &[HomCurve],
    factor_u: &BandedFactor,
    knots_u: &[f64],
    deg_u: usize,
) -> Result<HomSurface, GuidedLoftError> {
    let cu = guides.len();
    let cv = guides[0].ctrl.len();
    let mut ctrl = vec![vec![[0.0_f64; 4]; cv]; cu];
    for j in 0..cv {
        let rhs: Vec<[f64; 4]> = guides.iter().map(|g| g.ctrl[j]).collect();
        let solved = factor_u.solve_homogeneous(&rhs)?;
        for i in 0..cu {
            ctrl[i][j] = solved[i];
        }
    }
    Ok(HomSurface {
        deg_u,
        deg_v: guides[0].degree,
        knots_u: knots_u.to_vec(),
        knots_v: guides[0].knots.clone(),
        ctrl,
    })
}

fn make_three_surfaces_compatible(
    s1: HomSurface,
    s2: HomSurface,
    s3: HomSurface,
) -> Result<(HomSurface, HomSurface, HomSurface), GuidedLoftError> {
    // 1. Align u-direction across all three surfaces by treating columns as curves.
    let align_u = |surfs: [HomSurface; 3]| -> Result<[HomSurface; 3], GuidedLoftError> {
        let mut all_cols = Vec::new();
        let mut counts = [0usize; 3];
        for (idx, s) in surfs.iter().enumerate() {
            let cv = s.ctrl[0].len();
            counts[idx] = cv;
            for j in 0..cv {
                let col: Vec<[f64; 4]> = s.ctrl.iter().map(|row| row[j]).collect();
                all_cols.push(HomCurve::new(s.deg_u, s.knots_u.clone(), col)?);
            }
        }
        let compat = make_curves_compatible(&all_cols)?;
        let deg_u = compat[0].degree;
        let knots_u = compat[0].knots.clone();
        let cu = compat[0].ctrl.len();
        let mut offset = 0usize;
        let mut out = Vec::with_capacity(3);
        for (idx, s) in surfs.into_iter().enumerate() {
            let cv = counts[idx];
            let mut ctrl = vec![vec![[0.0_f64; 4]; cv]; cu];
            for j in 0..cv {
                let c = &compat[offset + j];
                for i in 0..cu {
                    ctrl[i][j] = c.ctrl[i];
                }
            }
            offset += cv;
            out.push(HomSurface {
                deg_u,
                deg_v: s.deg_v,
                knots_u: knots_u.clone(),
                knots_v: s.knots_v,
                ctrl,
            });
        }
        let mut it = out.into_iter();
        match (it.next(), it.next(), it.next()) {
            (Some(a), Some(b), Some(c)) => Ok([a, b, c]),
            _ => Err(GuidedLoftError::InvalidInput(
                "internal surface alignment".into(),
            )),
        }
    };

    // 2. Align v-direction across all three surfaces by treating rows as curves.
    let align_v = |surfs: [HomSurface; 3]| -> Result<[HomSurface; 3], GuidedLoftError> {
        let mut all_rows = Vec::new();
        let mut counts = [0usize; 3];
        for (idx, s) in surfs.iter().enumerate() {
            let cu = s.ctrl.len();
            counts[idx] = cu;
            for i in 0..cu {
                all_rows.push(HomCurve::new(
                    s.deg_v,
                    s.knots_v.clone(),
                    s.ctrl[i].clone(),
                )?);
            }
        }
        let compat = make_curves_compatible(&all_rows)?;
        let deg_v = compat[0].degree;
        let knots_v = compat[0].knots.clone();
        let mut offset = 0usize;
        let mut out = Vec::with_capacity(3);
        for (idx, s) in surfs.into_iter().enumerate() {
            let cu = counts[idx];
            let mut ctrl = Vec::with_capacity(cu);
            for i in 0..cu {
                ctrl.push(compat[offset + i].ctrl.clone());
            }
            offset += cu;
            out.push(HomSurface {
                deg_u: s.deg_u,
                deg_v,
                knots_u: s.knots_u,
                knots_v: knots_v.clone(),
                ctrl,
            });
        }
        let mut it = out.into_iter();
        match (it.next(), it.next(), it.next()) {
            (Some(a), Some(b), Some(c)) => Ok([a, b, c]),
            _ => Err(GuidedLoftError::InvalidInput(
                "internal surface alignment".into(),
            )),
        }
    };

    let aligned = align_v(align_u([s1, s2, s3])?)?;
    let [a, b, c] = aligned;
    Ok((a, b, c))
}

fn normalize_knots_unit(knots: &[f64], deg: usize) -> Vec<f64> {
    let t0 = knots[deg];
    let t1 = knots[knots.len() - deg - 1];
    let span = t1 - t0;
    if !(span > 0.0) {
        return knots.to_vec();
    }
    let mut out: Vec<f64> = knots
        .iter()
        .map(|&k| ((k - t0) / span).clamp(0.0, 1.0))
        .collect();
    for k in &mut out[..=deg] {
        *k = 0.0;
    }
    let tail = out.len() - deg - 1;
    for k in &mut out[tail..] {
        *k = 1.0;
    }
    out
}

fn unique_knots(knots: &[f64]) -> Vec<f64> {
    let mut out = Vec::new();
    for &k in knots {
        if out
            .last()
            .is_none_or(|&prev: &f64| (k - prev).abs() > 1.0e-14)
        {
            out.push(k);
        }
    }
    out
}

fn bspline_basis_1d(knots: &[f64], p: usize, count: usize, t: f64) -> Vec<f64> {
    let tc = t.clamp(knots[p], knots[count]);
    let mut span = p;
    while span + 1 < count && knots[span + 1] <= tc {
        span += 1;
    }
    let mut n = vec![0.0_f64; p + 1];
    n[0] = 1.0;
    let mut left = vec![0.0_f64; p + 1];
    let mut right = vec![0.0_f64; p + 1];
    for j in 1..=p {
        left[j] = tc - knots[span + 1 - j];
        right[j] = knots[span + j] - tc;
        let mut saved = 0.0;
        for r in 0..j {
            let denom = right[r + 1] + left[j - r];
            let temp = if denom != 0.0 { n[r] / denom } else { 0.0 };
            n[r] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        n[j] = saved;
    }
    let mut out = vec![0.0_f64; count];
    for (r, v) in n.into_iter().enumerate() {
        out[span - p + r] = v;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use truck_shapeops::boolean::boolfn::{BoolFn, Expr};
    use truck_shapeops::boolean::nary::realize_nary;

    trait TestExpect<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T;
    }

    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Some(v) => v,
                None => panic!("{msg}"),
            }
        }
    }

    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }
    fn make_box_leaf(cx: f64, cy: f64, cz: f64, hx: f64, hy: f64, hz: f64) -> LeafSolid {
        let rmf = compute_rmf(
            &[[cx, cy, cz - hz], [cx, cy, cz + hz]],
            &[[0.0, 0.0, 1.0], [0.0, 0.0, 1.0]],
            Some([1.0, 0.0, 0.0]),
            HolonomyPolicy::Open,
        )
        .must("box rmf");
        let prof = vec![[-hx, -hy], [hx, -hy], [hx, hy], [-hx, hy]];
        build_centerline_loft_leaf(&prof, &rmf, false).must("box leaf")
    }

    #[test]
    fn l1_correspondence_respects_anchors_margin_and_no_r2_bypass() {
        // Symmetric digon (r = 2): both shifts have identical cost -> MUST refuse ambiguous!
        let r0 = vec![[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]];
        let r1 = vec![[0.0, 1.0, 1.0], [0.0, -1.0, 1.0]];
        let err = resolve_correspondence(&r0, &[r1.clone()], None, 1.0e-6).unwrap_err();
        assert!(matches!(
            err,
            GuidedLoftError::AmbiguousCorrespondence { .. }
        ));

        // Explicit anchor overrides the symmetric tie (never second-guessed).
        let sol = resolve_correspondence(
            &r0,
            &[r1],
            Some(&[ExplicitAnchor {
                shift: 1,
                reversed: true,
            }]),
            1.0e-6,
        )
        .must("explicit anchor succeeds");
        assert_eq!(sol.sections, vec![(1, true)]);

        // Asymmetric square shifted by 2 resolves uniquely to shift 2.
        let sq0 = vec![
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let sq1 = vec![
            [2.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.0, 0.0, 1.0],
            [2.0, 0.0, 1.0],
        ];
        let sol2 = resolve_correspondence(&sq0, &[sq1], None, 1.0e-6).must("unique shift");
        assert_eq!(sol2.sections, vec![(2, false)]);
    }

    #[test]
    fn theorem_3_1_piecewise_affine_reparameterization_is_exact() {
        // Quadratic rational arc with interior knot at 0.5.
        let c = HomCurve::new(
            2,
            vec![0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0],
            vec![
                [0.0, 0.0, 0.0, 1.0],
                [1.0, 2.0, 0.0, 1.2],
                [3.0, 1.5, 0.5, 0.9],
                [4.0, 0.0, 1.0, 1.0],
            ],
        )
        .must("curve");
        let a = [0.0, 0.3, 0.75, 1.0];
        let b = [0.0, 0.5, 0.8, 1.0];
        let c_phi = reparameterize_piecewise_affine(&c, &a, &b).must("reparam");
        assert_eq!(c_phi.degree, c.degree);
        for (&ai, &bi) in a.iter().zip(b.iter()) {
            let p_orig = c.eval(ai).must("orig");
            let p_new = c_phi.eval(bi).must("new");
            assert!(norm(sub(p_orig, p_new)) < 1.0e-12);
        }
        // Check interior points along each affine segment.
        for seg in 0..3 {
            for k in 1..4 {
                let s = k as f64 / 4.0;
                let bt = b[seg] + s * (b[seg + 1] - b[seg]);
                let at = a[seg] + s * (a[seg + 1] - a[seg]);
                let p_orig = c.eval(at).must("orig");
                let p_new = c_phi.eval(bt).must("new");
                assert!(norm(sub(p_orig, p_new)) < 1.0e-12);
            }
        }
    }

    #[test]
    fn l2_double_reflection_rmf_and_closed_holonomy_and_boolean_cut() {
        // Helical open spine: verify orthonormal frames and zero-twist transport.
        let n = 17usize;
        let mut pts = Vec::with_capacity(n);
        let mut tans = Vec::with_capacity(n);
        for i in 0..n {
            let t = (i as f64) / ((n - 1) as f64) * std::f64::consts::PI;
            pts.push([3.0 * t.cos(), 3.0 * t.sin(), 1.5 * t]);
            tans.push([-3.0 * t.sin(), 3.0 * t.cos(), 1.5]);
        }
        let rmf = compute_rmf(&pts, &tans, None, HolonomyPolicy::Open).must("rmf");
        assert!(rmf.max_ortho_error < 1.0e-13);

        // Non-planar closed space curve with nonzero torsion/holonomy (trefoil-like loop).
        let n_cl = 33usize;
        let mut closed_pts = Vec::with_capacity(n_cl);
        let mut closed_tans = Vec::with_capacity(n_cl);
        for i in 0..n_cl {
            let t = (i as f64) / ((n_cl - 1) as f64) * std::f64::consts::TAU;
            // (2 + cos(3t)) cos(2t), (2 + cos(3t)) sin(2t), sin(3t)
            let r = 2.0 + (3.0 * t).cos();
            let dr = -3.0 * (3.0 * t).sin();
            let x = r * (2.0 * t).cos();
            let y = r * (2.0 * t).sin();
            let z = (3.0 * t).sin();
            let dx = dr * (2.0 * t).cos() - 2.0 * r * (2.0 * t).sin();
            let dy = dr * (2.0 * t).sin() + 2.0 * r * (2.0 * t).cos();
            let dz = 3.0 * (3.0 * t).cos();
            closed_pts.push([x, y, z]);
            closed_tans.push([dx, dy, dz]);
        }
        let refused = compute_rmf(
            &closed_pts,
            &closed_tans,
            None,
            HolonomyPolicy::RefuseNonZeroHolonomy { tol: 1.0e-4 },
        );
        assert!(matches!(
            refused,
            Err(GuidedLoftError::ClosedSpineHolonomy { .. })
        ));
        let distributed = compute_rmf(
            &closed_pts,
            &closed_tans,
            None,
            HolonomyPolicy::DistributeLinearTwist,
        )
        .must("distribute twist");
        let u_start = distributed.frames[0].u_axis;
        let u_end = distributed.frames[n_cl - 1].u_axis;
        assert!(norm(sub(u_start, u_end)) < 1.0e-12);

        // Build curved RMF centerline loft and subtract a box via R2-R6 Boolean!
        let profile = vec![[-0.4, -0.4], [0.4, -0.4], [0.4, 0.4], [-0.4, 0.4]];
        let leaf = build_centerline_loft_leaf(&profile, &rmf, false).must("rmf leaf");
        let cutter = make_box_leaf(0.0, 3.0, 2.35, 1.5, 1.5, 1.5);
        let diff = BoolFn::new(Expr::And(vec![
            Expr::Var(0),
            Expr::Not(Box::new(Expr::Var(1))),
        ]));
        let cut = realize_nary(&diff, &[leaf, cutter]);
        assert!(
            cut.is_ok(),
            "RMF centerline loft must survive Boolean cut: {cut:?}"
        );
    }

    #[test]
    fn l3_l4_gordon_exact_interpolation_rational_cycles_and_boolean_cut() {
        // Surface F(u, v) = (u, v, sin-like polynomial: u(1-u) + v(1-v) + 0.5 u v).
        // Exact profiles along u at v = 0, 0.5, 1 and guides along v at u = 0, 0.5, 1.
        let z_fn = |u: f64, v: f64| u * (1.0 - u) + v * (1.0 - v) + 0.5 * u * v;
        let stations_u = vec![0.0, 0.5, 1.0];
        let stations_v = vec![0.0, 0.5, 1.0];
        let qk = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];

        let profiles: Vec<HomCurve> = stations_v
            .iter()
            .map(|&v| {
                // Quadratic Bezier matching z(0,v), z(0.5,v), z(1,v).
                let z0 = z_fn(0.0, v);
                let zm = z_fn(0.5, v);
                let z1 = z_fn(1.0, v);
                let zc = 2.0 * zm - 0.5 * (z0 + z1);
                HomCurve::from_points(2, qk.clone(), &[[0.0, v, z0], [0.5, v, zc], [1.0, v, z1]])
                    .must("profile")
            })
            .collect();
        let guides: Vec<HomCurve> = stations_u
            .iter()
            .map(|&u| {
                let z0 = z_fn(u, 0.0);
                let zm = z_fn(u, 0.5);
                let z1 = z_fn(u, 1.0);
                let zc = 2.0 * zm - 0.5 * (z0 + z1);
                HomCurve::from_points(2, qk.clone(), &[[u, 0.0, z0], [u, 0.5, zc], [u, 1.0, z1]])
                    .must("guide")
            })
            .collect();

        let (net, report) = gordon_surface(
            &profiles,
            &guides,
            &stations_u,
            &stations_v,
            CrossingPolicy::Strict { tol: 1.0e-9 },
        )
        .must("gordon surface");
        assert!(report.denominator_certified_positive);
        assert!(report.max_crossing_gap < 1.0e-12);
        // Verify exact interpolation of every profile AND every guide!
        for &v in &stations_v {
            for k in 0..=8 {
                let u = k as f64 / 8.0;
                let p = net.eval_uv([u, v]).must("eval");
                assert!((p[2] - z_fn(u, v)).abs() < 1.0e-11);
            }
        }
        for &u in &stations_u {
            for k in 0..=8 {
                let v = k as f64 / 8.0;
                let p = net.eval_uv([u, v]).must("eval");
                assert!((p[2] - z_fn(u, v)).abs() < 1.0e-11);
            }
        }

        // Proposition 3.4: incompatible crossing refuses (no silent averaging!).
        let mut bad_guides = guides.clone();
        bad_guides[1].ctrl[1][2] += 0.1;
        let err = gordon_surface(
            &profiles,
            &bad_guides,
            &stations_u,
            &stations_v,
            CrossingPolicy::Strict { tol: 1.0e-4 },
        )
        .unwrap_err();
        assert!(matches!(
            err,
            GuidedLoftError::IncompatibleCrossingNetwork { .. }
        ));

        // Rational log-weight cycle mismatch MUST refuse!
        let mut bad_w_profs = profiles.clone();
        // Change weight of profile 1 at u=0.5 (changes w_prof[1][1] while w_prof[1][0]=1) -> breaks cycle!
        bad_w_profs[1].ctrl[1] = [
            bad_w_profs[1].ctrl[1][0] * 2.0,
            bad_w_profs[1].ctrl[1][1] * 2.0,
            bad_w_profs[1].ctrl[1][2] * 2.0,
            2.0,
        ];
        // Note: changing middle control point weight moves the 3D point slightly unless curves match;
        // set crossing policy tol generous so only the weight-cycle check triggers.
        let w_err = gordon_surface(
            &bad_w_profs,
            &guides,
            &stations_u,
            &stations_v,
            CrossingPolicy::Strict { tol: 1.0 },
        )
        .unwrap_err();
        assert!(matches!(
            w_err,
            GuidedLoftError::RationalWeightCycleMismatch { .. }
        ));

        // Metamorphic test: redundant knot insertion on a profile leaves the Gordon
        // surface pointwise identical!
        let mut knot_profs = profiles.clone();
        knot_profs[0].insert_knot(0.25).must("insert knot");
        knot_profs[2].insert_knot(0.75).must("insert knot");
        let (net_k, _) = gordon_surface(
            &knot_profs,
            &guides,
            &stations_u,
            &stations_v,
            CrossingPolicy::Strict { tol: 1.0e-9 },
        )
        .must("gordon with redundant knots");
        for iu in 0..=4 {
            for iv in 0..=4 {
                let uv = [iu as f64 / 4.0, iv as f64 / 4.0];
                let p0 = net.eval_uv(uv).must("p0");
                let p1 = net_k.eval_uv(uv).must("p1");
                assert!(norm(sub(p0, p1)) < 1.0e-11);
            }
        }

        // Build a 4-panel closed Gordon solid (bulging square duct) and cut it via R2-R6 Boolean!
        let corner_dirs = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        let mut panels = Vec::with_capacity(4);
        for side in 0..4 {
            let c0 = corner_dirs[side];
            let c1 = corner_dirs[(side + 1) % 4];
            let make_pt = |u: f64, v: f64| -> P3 {
                let scale = 1.0 + 0.35 * 4.0 * v * (1.0 - v);
                let x = (c0[0] + u * (c1[0] - c0[0])) * scale;
                let y = (c0[1] + u * (c1[1] - c0[1])) * scale;
                let z = 3.0 * v;
                [x, y, z]
            };
            let p_fam: Vec<HomCurve> = stations_v
                .iter()
                .map(|&v| {
                    let a = make_pt(0.0, v);
                    let m = make_pt(0.5, v);
                    let b = make_pt(1.0, v);
                    let c = [
                        2.0 * m[0] - 0.5 * (a[0] + b[0]),
                        2.0 * m[1] - 0.5 * (a[1] + b[1]),
                        2.0 * m[2] - 0.5 * (a[2] + b[2]),
                    ];
                    HomCurve::from_points(2, qk.clone(), &[a, c, b]).must("side prof")
                })
                .collect();
            let g_fam: Vec<HomCurve> = stations_u
                .iter()
                .map(|&u| {
                    let a = make_pt(u, 0.0);
                    let m = make_pt(u, 0.5);
                    let b = make_pt(u, 1.0);
                    let c = [
                        2.0 * m[0] - 0.5 * (a[0] + b[0]),
                        2.0 * m[1] - 0.5 * (a[1] + b[1]),
                        2.0 * m[2] - 0.5 * (a[2] + b[2]),
                    ];
                    HomCurve::from_points(2, qk.clone(), &[a, c, b]).must("side guide")
                })
                .collect();
            let (panel_net, rep) = gordon_surface(
                &p_fam,
                &g_fam,
                &stations_u,
                &stations_v,
                CrossingPolicy::Strict { tol: 1.0e-9 },
            )
            .must("panel");
            assert!(rep.denominator_certified_positive);
            panels.push(panel_net);
        }
        let gordon_leaf = build_gordon_solid_leaf(&panels).must("gordon solid");
        let cutter = make_box_leaf(0.0, 0.0, 1.5, 0.5, 2.0, 0.5);
        let diff = BoolFn::new(Expr::And(vec![
            Expr::Var(0),
            Expr::Not(Box::new(Expr::Var(1))),
        ]));
        let cut = realize_nary(&diff, &[gordon_leaf, cutter]);
        assert!(
            cut.is_ok(),
            "Gordon solid must survive Boolean cut: {cut:?}"
        );
    }
}
