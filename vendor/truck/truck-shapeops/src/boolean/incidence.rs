//! Curve-incidence primitives (docs/INCIDENCE_AUTHORITY_PLAN.md, P1).
//!
//! Three types, built once from R1's exact nets and read by everything that
//! asks "is this point on that edge / on that face":
//!
//! - [`EdgeCurve`], keyed by `(leaf, lo, hi)`: the exact restriction of a face
//!   surface to the edge's straight uv side, parameter `t` from 0 at `lo` to 1
//!   at `hi`. Every incident face's side is a straight uv segment carrying the
//!   SAME parameter (invariant E1, asserted at build: an edge whose faces
//!   disagree refuses here instead of being averaged).
//! - [`FaceRegion`], one per authored face: the exact surface, its trim as the
//!   loop of EdgeCurves, and a plane certificate when planar.
//! - [`SupportPoint`]: a point named by `(support, t)`. Only this module
//!   constructs one.
//!
//! Tolerances separate coordinate-magnitude floating-point roundoff
//! (`ArithmeticBound`, scaling with `|x| * ε`) from translation-invariant
//! geometric bands (`IdentityDisplacement`, `ExactBand`, `InputUncertainty`,
//! scaling with model extent / local feature span). Every decision carries a
//! `P2Grade`; nothing here is certified except identity by vertex index.

use std::collections::BTreeMap;

use truck_base::cgmath64::{InnerSpace, Point3, Vector3};
use truck_geometry::prelude::ParametricSurface;

use super::float_cover::{authored_loop_uv, face_surface};
use super::nary::{FaceRef, LeafSolid};

/// The rounding band shared with the identity policy (S9a), dimensionless
/// per unit of translation-invariant model span.
pub(super) const SAME_POINT: f64 = 1.0e-6;

/// Machine-precision arithmetic roundoff bound (`128 * ε * max|coord|`),
/// scaling strictly with world-coordinate magnitude where floating-point
/// coordinates are subtracted, dotted, or intersected (A6).
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(super) struct ArithmeticBound(pub(super) f64);

impl ArithmeticBound {
    const ULP_FACTOR: f64 = 128.0 * f64::EPSILON;

    #[inline]
    pub(super) fn of_magnitude(max_abs: f64) -> Self {
        let mag = if max_abs.is_finite() {
            max_abs.abs()
        } else {
            0.0
        };
        Self(Self::ULP_FACTOR * mag)
    }

    #[inline]
    pub(super) fn of_coords(points: &[[f64; 3]]) -> Self {
        let max_abs = points
            .iter()
            .flat_map(|p| p.iter())
            .filter(|x| x.is_finite())
            .fold(0.0f64, |m, x| m.max(x.abs()));
        Self::of_magnitude(max_abs)
    }

    #[inline]
    pub(super) fn of_leaves(leaves: &[LeafSolid]) -> Self {
        let max_abs = leaves
            .iter()
            .flat_map(|l| l.boundary().vertices().iter())
            .flat_map(|p| p.iter())
            .filter(|x| x.is_finite())
            .fold(0.0f64, |m, x| m.max(x.abs()));
        Self::of_magnitude(max_abs)
    }

    #[inline]
    pub(super) fn as_f64(self) -> f64 {
        self.0
    }
}

/// Authored input uncertainty (`tau_in` / policy tolerance), fixed by the
/// input contract or capped proportionally for sub-millimetre features, never
/// growing with world-origin distance (A6).
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(super) struct InputUncertainty(pub(super) f64);

impl InputUncertainty {
    #[inline]
    pub(super) fn from_tau_in(tau_in: f64) -> Self {
        Self(if tau_in.is_finite() {
            tau_in.max(0.0)
        } else {
            0.0
        })
    }

    #[inline]
    pub(super) fn default_construction() -> Self {
        Self::from_tau_in(truck_epistemics::Policy::default_construction().tau_in)
    }

    /// Returns `min(self, max_value)`, scaled down proportionally to
    /// `fraction_of_extent * extent` only when `extent < 1.0` so sub-millimetre
    /// micro-parts keep resolution while `>= 1.0` mm models keep exact contract
    /// tolerances, independent of world translation.
    #[inline]
    pub(super) fn capped_by_feature(self, max_value: f64, fraction_of_extent: f64) -> f64 {
        let base = self.0.min(max_value);
        match current_model_extent() {
            Some(ext) if ext.is_finite() && ext > 0.0 && ext < 1.0 => {
                (fraction_of_extent * ext).min(base)
            }
            _ => base,
        }
    }

    #[inline]
    pub(super) fn as_f64(self) -> f64 {
        self.0
    }
}

/// Translation-invariant geometric identity displacement band (`SAME_POINT * span`),
/// scaling strictly with model extent or local feature span, never world-origin
/// distance (A6).
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(super) struct IdentityDisplacement(pub(super) f64);

impl IdentityDisplacement {
    #[inline]
    pub(super) fn from_span(span: f64) -> Self {
        Self(SAME_POINT * span.max(1.0e-12)) // H-3: non-zero extent floor
    }

    #[inline]
    pub(super) fn with_arithmetic(self, arith: ArithmeticBound) -> f64 {
        self.0.max(arith.0)
    }
}

/// Translation-invariant exact-coincidence band (`1e-9 * span`), floored by the // H-3: doc note
/// coordinate arithmetic bound so IEEE-754 evaluation jitter at large coordinates
/// never splits an exact coincidence (A6).
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(super) struct ExactBand(pub(super) f64);

impl ExactBand {
    #[inline]
    pub(super) fn from_span(span: f64) -> Self {
        Self(1.0e-9 * span.max(1.0e-12)) // H-3: dimensionless exact-band ratio & floor
    }

    #[inline]
    pub(super) fn with_arithmetic(self, arith: ArithmeticBound) -> f64 {
        self.0.max(arith.0)
    }

    #[inline]
    pub(super) fn as_f64(self) -> f64 {
        self.0
    }
}

/// Conservative broad-phase search expansion pad: may only widen (A6).
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(super) struct BroadPhasePad(pub(super) f64);

impl BroadPhasePad {
    #[inline]
    pub(super) fn from_band_and_arith(band: f64, arith: ArithmeticBound) -> Self {
        Self(band.max(arith.0) + arith.0)
    }

    #[inline]
    pub(super) fn as_f64(self) -> f64 {
        self.0
    }
}

std::thread_local! {
    /// Active translation- and rotation-invariant model feature scale for
    /// the current Boolean pipeline scope.
    static MODEL_EXTENT: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

/// Returns the active scoped model feature scale, if any.
pub(crate) fn current_model_extent() -> Option<f64> {
    MODEL_EXTENT.with(|cell| cell.get())
}

/// Computes the translation- and rotation-invariant centroid diameter
/// (`2 * r_max / sqrt(3)`) across a point iterator, or `None` if no finite
/// points exist.
pub(super) fn centroid_diameter<'a>(
    points: impl Iterator<Item = &'a [f64; 3]> + Clone,
) -> Option<f64> {
    let mut count = 0usize;
    let mut sum = [0.0f64; 3];
    for &p in points.clone() {
        if p[0].is_finite() && p[1].is_finite() && p[2].is_finite() {
            sum[0] += p[0];
            sum[1] += p[1];
            sum[2] += p[2];
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    let inv = 1.0 / count as f64;
    let centroid = [sum[0] * inv, sum[1] * inv, sum[2] * inv];
    let mut r_max = 0.0f64;
    for &p in points {
        if p[0].is_finite() && p[1].is_finite() && p[2].is_finite() {
            let dx = p[0] - centroid[0];
            let dy = p[1] - centroid[1];
            let dz = p[2] - centroid[2];
            let r = (dx * dx + dy * dy + dz * dz).sqrt();
            if r.is_finite() {
                r_max = r_max.max(r);
            }
        }
    }
    let span = 2.0 * r_max / 3.0_f64.sqrt();
    span.is_finite().then_some(span)
}

/// Computes the translation- and rotation-invariant centroid diameter
/// (`2 * r_max / sqrt(3)`) across a set of leaves (`>= 10^-12`).
pub(crate) fn leaves_extent(leaves: &[LeafSolid]) -> f64 {
    centroid_diameter(leaves.iter().flat_map(|l| l.boundary().vertices().iter()))
        .map(|span| span.max(1.0e-12)) // H-3: non-zero extent floor
        .unwrap_or(1.0)
}

/// Runs `f` with the scoped translation- and rotation-invariant model feature
/// scale set to `extent` (preserving and restoring any outer scope even across panics).
pub(crate) fn with_optional_model_extent<R>(extent: Option<f64>, f: impl FnOnce() -> R) -> R {
    struct Guard(Option<f64>);
    impl Drop for Guard {
        fn drop(&mut self) {
            MODEL_EXTENT.with(|cell| cell.set(self.0));
        }
    }
    let filtered = extent.filter(|e| e.is_finite() && *e > 0.0);
    let prev = MODEL_EXTENT.with(|cell| cell.replace(filtered));
    let _guard = Guard(prev);
    f()
}

/// Computes a homogeneous, translation- and rotation-invariant feature scale
/// via each leaf's centroid bounding half-span (`r_max / sqrt(3)`), floored
/// at `10^-12`.
pub(crate) fn leaves_feature_scale(leaves: &[LeafSolid]) -> f64 {
    let max_half = leaves
        .iter()
        .filter_map(|leaf| centroid_diameter(leaf.boundary().vertices().iter()))
        .map(|d| 0.5 * d)
        .fold(0.0f64, f64::max);
    if max_half > 0.0 {
        max_half.max(1.0e-12) // H-3: non-zero extent floor
    } else {
        1.0
    }
}

/// Runs `f` with the scoped translation- and rotation-invariant model feature
/// scale derived from `leaves`.
pub(crate) fn with_leaves_extent<R>(leaves: &[LeafSolid], f: impl FnOnce() -> R) -> R {
    with_optional_model_extent(Some(leaves_feature_scale(leaves)), f)
}

/// How close (per unit of scale) an edge's curve must be to its chord, with
/// the chord's parameter, for the projection to use the chord: rounding.
const STRAIGHT_ROUNDING: f64 = 1.0e-12;

/// Samples of the coarse scan before refinement (curve projection).
const SCAN: usize = 64;

/// Translation- and rotation-invariant geometric scale for `points`: active
/// scoped feature scale when inside a pipeline scope, else `1 + max|x|` for
/// unscoped legacy unit-test callers.
fn scale_of(points: &[[f64; 3]]) -> f64 {
    if let Some(scale) = current_model_extent() {
        return scale.max(1.0e-12); // H-3: non-zero extent floor
    }
    1.0 + points
        .iter()
        .flat_map(|p| p.iter())
        .filter(|x| x.is_finite())
        .fold(0.0f64, |m, x| m.max(x.abs()))
}

/// Translation-invariant local span (`max_k (hi[k] - lo[k])`) of a point set,
/// floored at `1e-12`. // H-3: doc note
pub(super) fn local_span(points: &[[f64; 3]]) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &p in points {
        if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
            continue;
        }
        aabb_expand(&mut lo, &mut hi, p);
    }
    if lo[0].is_finite() {
        (hi[0] - lo[0])
            .max(hi[1] - lo[1])
            .max(hi[2] - lo[2])
            .max(1.0e-12) // H-3: non-zero extent floor
    } else {
        1.0
    }
}

const UV_POLY_EDGE_TOL: f64 = 1.0e-14; // H-3: exact UV polygon boundary threshold
const UV_SIDE_GAP_TOL: f64 = 1.0e-12; // H-3: UV boundary side gap threshold
const ZERO_AXIS_DIR_TOL: f64 = 1.0e-30; // H-3: zero axis direction guard
const CURVED_CHORD_SAG_RATIO: f64 = 0.05; // H-3: curved chord sag ratio

fn aabb_contains(p: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> bool {
    lo.iter()
        .zip(hi.iter())
        .zip(p.iter())
        .all(|((&l, &h), &c)| (l..=h).contains(&c))
}

fn aabb_overlaps(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3])) -> bool {
    a.0.iter()
        .zip(a.1.iter())
        .zip(b.0.iter().zip(b.1.iter()))
        .all(|((&alo, &ahi), (&blo, &bhi))| alo <= bhi && blo <= ahi)
}

fn aabb_expand(lo: &mut [f64; 3], hi: &mut [f64; 3], p: [f64; 3]) {
    for ((l, h), &c) in lo.iter_mut().zip(hi.iter_mut()).zip(p.iter()) {
        *l = l.min(c);
        *h = h.max(c);
    }
}

fn aabb_2d_expand(lo: &mut [f64; 2], hi: &mut [f64; 2], uv: [f64; 2]) {
    for ((l, h), &c) in lo.iter_mut().zip(hi.iter_mut()).zip(uv.iter()) {
        *l = l.min(c);
        *h = h.max(c);
    }
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The identity band at a point: translation-invariant [`IdentityDisplacement`]
/// floored by coordinate [`ArithmeticBound`] (invariant I-1 / A6).
pub(super) fn band_at(point: [f64; 3]) -> f64 {
    same_point(&[point])
}

/// The band for comparing two points: translation-invariant
/// [`IdentityDisplacement`] floored by [`ArithmeticBound`].
pub(super) fn band_between(a: [f64; 3], b: [f64; 3]) -> f64 {
    same_point(&[a, b])
}

/// "Same point" identity band: translation-invariant [`IdentityDisplacement`]
/// over the model scale, floored by coordinate [`ArithmeticBound`].
pub(super) fn same_point(points: &[[f64; 3]]) -> f64 {
    IdentityDisplacement::from_span(scale_of(points))
        .with_arithmetic(ArithmeticBound::of_coords(points))
}

/// The cell of a spatial hash whose neighbour test is [`same_point`]: no
/// smaller than the band at the largest coordinate of the set, so every pair
/// within the band lies in adjacent cells.
pub(super) fn same_point_cell<'a>(points: impl Iterator<Item = &'a [f64; 3]>) -> f64 {
    let max_coord = points
        .flat_map(|p| p.iter())
        .filter(|x| x.is_finite())
        .fold(0.0f64, |m, x| m.max(x.abs()));
    let arith = ArithmeticBound::of_magnitude(max_coord);
    if let Some(scale) = current_model_extent() {
        return IdentityDisplacement::from_span(scale)
            .with_arithmetic(arith)
            .max(1.0e-12); // H-3: non-zero spatial cell floor
    }
    (SAME_POINT * (1.0 + max_coord)).max(1.0e-9) // H-3: unscoped legacy fallback cell
}

/// Exactly coincident (Certified under the near-band policy):
/// within `1e-9` of the translation-invariant model scale, floored by // H-3: doc note
/// coordinate [`ArithmeticBound`] (A6). What is Snapped (within the identity
/// band but not exact) is preserved as real thin geometry.
pub(super) fn exact_at(points: &[[f64; 3]]) -> f64 {
    ExactBand::from_span(scale_of(points)).with_arithmetic(ArithmeticBound::of_coords(points))
}

/// Coplanar / exact-slab coincidence band (`2e-11 * span`, floored by
/// coordinate [`ArithmeticBound`]): keeps `2e-11` quantization-straddling planes
/// grouped while preserving nanometre-class physical slabs and remaining
/// invariant under `FAR_1E4` + Rodrigues rotation.
pub(super) fn coplanar_band_with_mag(span: f64, max_abs: f64) -> f64 {
    const COPLANAR_REL: f64 = 2.0e-11; // H-3: dimensionless coplanar exact-band ratio
    let s = if span.is_finite() {
        span.abs().max(1.0e-12) // H-3: non-zero extent floor
    } else {
        1.0
    };
    (COPLANAR_REL * s).max(ArithmeticBound::of_magnitude(max_abs).as_f64())
}

/// Maximum chord sagitta for discretizing curved trim boundaries in coplanar
/// overlay (sub-millimetre cap scaled proportionally on tiny features).
pub(super) fn coplanar_curve_tol(points: &[[f64; 3]]) -> f64 {
    const MAX_CURVE_SAG: f64 = 1.0e-3; // H-3: macro chord-sampling sagitta ceiling (scaled on sub-mm parts)
    InputUncertainty::from_tau_in(MAX_CURVE_SAG)
        .capped_by_feature(MAX_CURVE_SAG, MAX_CURVE_SAG)
        .max(ArithmeticBound::of_coords(points).as_f64())
}

/// Feature-scaled construction budget `tau_in` (`InputUncertainty`), scaling
/// proportionally below `1.0` mm so micro-parts never collapse under macro `0.1`.
pub(super) fn scaled_tau_in(tau_in: f64) -> f64 {
    InputUncertainty::from_tau_in(tau_in).capped_by_feature(tau_in, 0.1) // H-3: dimensionless 10% micro-feature cap
}

/// Default construction budget `tau_in` scaled by active model feature extent.
pub(super) fn default_scaled_tau_in() -> f64 {
    scaled_tau_in(truck_epistemics::Policy::default_construction().tau_in)
}

/// Translation- and scale-invariant 2D parameter-space exact coincidence band
/// (`EXACT_BAND * span`) for a UV axis of length `span`.
#[inline]
pub(super) fn exact_uv_for_span(span: f64) -> f64 {
    let s = if span.is_finite() { span.abs() } else { 1.0 };
    ExactBand::from_span(s).as_f64()
}

/// Scale- and magnitude-invariant 2D parameter-space exact coincidence band
/// over `[lo, hi]`, floored by coordinate roundoff (`ArithmeticBound`).
#[inline]
pub(super) fn exact_uv_for_range(lo: f64, hi: f64) -> f64 {
    let span = if lo.is_finite() && hi.is_finite() {
        (hi - lo).abs()
    } else {
        1.0
    };
    let mag = [lo, hi]
        .into_iter()
        .filter(|x| x.is_finite())
        .fold(0.0_f64, |m, x| m.max(x.abs()));
    ExactBand::from_span(span).with_arithmetic(ArithmeticBound::of_magnitude(mag))
}

/// Scale-invariant arc-point weld band (`min(SAME_POINT, SAME_POINT * extent)`
/// floored by `ArithmeticBound`), shared across cover weld and T-junction passes.
#[inline]
pub(super) fn arc_point_weld_gap(max_abs: f64) -> f64 {
    InputUncertainty::from_tau_in(SAME_POINT)
        .capped_by_feature(SAME_POINT, SAME_POINT)
        .max(ArithmeticBound::of_magnitude(max_abs).as_f64())
}

/// Whether a face's recorded net is a planar polygon net: degree (1, 1),
/// equal weights, its four controls on one plane. Its straight sides are
/// chords of a curved neighbour's edge, so its side is no exact restriction.
pub(super) fn is_chord_net(net: &super::nary::RationalNet) -> bool {
    if net.degrees() != (1, 1) {
        return false;
    }
    let (points, weights) = (net.points(), net.weights());
    let &[a, b, c, d] = points else {
        return false;
    };
    let Some(&w0) = weights.first() else {
        return false;
    };
    if weights.iter().any(|w| *w != w0) {
        return false;
    }
    let sub = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let (u, v, w) = (sub(b, a), sub(c, a), sub(d, a));
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if !len.gt(&0.0) {
        return false;
    }
    let off = (n[0] * w[0] + n[1] * w[1] + n[2] * w[2]).abs() / len;
    off <= exact_at(&[a, b, c, d])
}

/// Why a point is recorded ON an edge. Proximity is never evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Evidence {
    /// The point's constructor put it there: a seed on its own edge, an
    /// overlay node on its support side, a table sample, an arc end on the
    /// face side the cover placed it on.
    Construction,
    /// The certified predicate proved it within the edge's exact band.
    Certified,
}

impl Evidence {
    /// The record name of the evidence (decision log outcome).
    pub(super) fn name(self) -> &'static str {
        match self {
            Evidence::Construction => "construction",
            Evidence::Certified => "certified",
        }
    }
}

fn arr(p: Point3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

/// One undirected authored edge of one leaf (`lo < hi`, vertex indices).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct EdgeKey {
    pub(super) leaf: usize,
    pub(super) lo: usize,
    pub(super) hi: usize,
}

impl EdgeKey {
    pub(super) fn new(leaf: usize, a: usize, b: usize) -> Self {
        Self {
            leaf,
            lo: a.min(b),
            hi: a.max(b),
        }
    }
}

/// One face's view of an edge: the loop side index and the uv of the edge's
/// `lo` and `hi` ends on that face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Side {
    pub(super) face: u32,
    pub(super) index: usize,
    pub(super) uv_lo: [f64; 2],
    pub(super) uv_hi: [f64; 2],
    /// Whether the face carries a recorded net (otherwise its surface is the
    /// bilinear corner quad).
    pub(super) netted: bool,
}

impl Side {
    fn uv(&self, t: f64) -> [f64; 2] {
        [
            self.uv_lo[0] + t * (self.uv_hi[0] - self.uv_lo[0]),
            self.uv_lo[1] + t * (self.uv_hi[1] - self.uv_lo[1]),
        ]
    }
}

type FaceKeyTuple = (usize, u32);
type FaceKeySet = std::collections::BTreeSet<FaceKeyTuple>;
type OverlayNodeMap = BTreeMap<(usize, usize, usize), Vec<(u64, [f64; 3])>>;

/// Why an edge has no curve.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum EdgeRefusal {
    /// No incident face has an exact surface and an authored loop parameter.
    NoSide,
}

/// The exact curve of one authored edge.
#[derive(Clone, Debug)]
pub(super) struct EdgeCurve {
    key: EdgeKey,
    lo_point: [f64; 3],
    hi_point: [f64; 3],
    sides: Vec<Side>,
    /// The side the curve is evaluated on (netted first, lowest face index).
    primary: usize,
    surface: super::fast_surface::SharedSurface,
    straight: bool,
    /// The worst E1 gap between this edge's sides (0 with one side).
    agreement: f64,
    scale: f64,
    /// The Bernstein encloser of `surface`, built on first certified use.
    encloser: std::sync::OnceLock<Option<super::enclosure::FaceEncloser>>,
    /// [`EdgeCurve::certified_box`], built on first use.
    boxed: std::sync::OnceLock<Option<([f64; 3], [f64; 3])>>,
}

/// A point projected onto an edge curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CurveProjection {
    pub(super) t: f64,
    pub(super) point: [f64; 3],
    pub(super) gap: f64,
}

impl EdgeCurve {
    pub(super) fn key(&self) -> EdgeKey {
        self.key
    }

    pub(super) fn sides(&self) -> &[Side] {
        &self.sides
    }

    pub(super) fn is_straight(&self) -> bool {
        self.straight
    }

    pub(super) fn agreement(&self) -> f64 {
        self.agreement
    }

    /// The rounding band of this edge, in mm.
    pub(super) fn band(&self) -> f64 {
        IdentityDisplacement::from_span(self.scale)
            .with_arithmetic(ArithmeticBound::of_coords(&[self.lo_point, self.hi_point]))
    }

    /// The box every point within the band of this curve lies in: prefers the
    /// certified Bernstein / span enclosure when available, falling back to
    /// exact ends (for planar straight edges) or nine padded samples only when
    /// no certified enclosure exists.
    pub(super) fn bounds(&self) -> ([f64; 3], [f64; 3]) {
        if let Some(certified) = self.certified_box() {
            return certified;
        }
        let pad = 0.01 * dist(self.lo_point, self.hi_point) + self.band();
        if self.straight && self.surface.is_planar() {
            return (
                [
                    self.lo_point[0].min(self.hi_point[0]) - pad,
                    self.lo_point[1].min(self.hi_point[1]) - pad,
                    self.lo_point[2].min(self.hi_point[2]) - pad,
                ],
                [
                    self.lo_point[0].max(self.hi_point[0]) + pad,
                    self.lo_point[1].max(self.hi_point[1]) + pad,
                    self.lo_point[2].max(self.hi_point[2]) + pad,
                ],
            );
        }
        let samples: Vec<[f64; 3]> = (0..=8).map(|k| self.eval(k as f64 / 8.0)).collect();
        sample_box(&samples, pad)
    }

    /// A certified box of the whole edge (the Bernstein enclosure of its
    /// face's surface over the uv rectangle its side spans), padded by the
    /// band so the authored end vertices and evaluation rounding are inside.
    /// `None` when the surface has no encloser.
    pub(super) fn certified_box(&self) -> Option<([f64; 3], [f64; 3])> {
        *self.boxed.get_or_init(|| self.enclose_whole())
    }

    /// Whether `p` can lie within the band of this curve: false only when
    /// `p` is outside [`EdgeCurve::certified_box`], which holds every point
    /// within the band, so a projection could not find it within the band
    /// either.
    pub(super) fn may_reach(&self, p: [f64; 3]) -> bool {
        if self.straight && self.surface.is_planar() {
            let pad = self.band() + STRAIGHT_ROUNDING * self.scale;
            return self
                .lo_point
                .iter()
                .zip(self.hi_point.iter())
                .zip(p.iter())
                .all(|((&lo_pt, &hi_pt), &pk)| {
                    let lo = lo_pt.min(hi_pt) - pad;
                    let hi = lo_pt.max(hi_pt) + pad;
                    (lo..=hi).contains(&pk)
                });
        }
        // Fast O(1) convex-hull pre-check on the surface's precomputed control
        // box before lazily building a Bernstein `FaceEncloser`.
        let [s_lo, s_hi] = self.surface.bbox();
        if s_lo[0].is_finite() {
            let pad = self.band();
            let inside = s_lo
                .iter()
                .zip(s_hi.iter())
                .zip(self.lo_point.iter().zip(self.hi_point.iter()))
                .zip(p.iter())
                .all(|(((&sl, &sh), (&lp, &hp)), &pk)| {
                    let lo = sl.min(lp).min(hp) - pad;
                    let hi = sh.max(lp).max(hp) + pad;
                    (lo..=hi).contains(&pk)
                });
            if !inside {
                return false;
            }
        }
        self.certified_box()
            .is_none_or(|(lo, hi)| aabb_contains(p, lo, hi))
    }

    fn primary_side(&self) -> Option<Side> {
        self.sides.get(self.primary).copied()
    }

    fn enclose_whole(&self) -> Option<([f64; 3], [f64; 3])> {
        if self.straight && self.surface.is_planar() {
            let pad = self.band() + STRAIGHT_ROUNDING * self.scale;
            return Some((
                [
                    self.lo_point[0].min(self.hi_point[0]) - pad,
                    self.lo_point[1].min(self.hi_point[1]) - pad,
                    self.lo_point[2].min(self.hi_point[2]) - pad,
                ],
                [
                    self.lo_point[0].max(self.hi_point[0]) + pad,
                    self.lo_point[1].max(self.hi_point[1]) + pad,
                    self.lo_point[2].max(self.hi_point[2]) + pad,
                ],
            ));
        }
        use super::enclosure::{FaceEncloser, SideCurve};
        let side = self.primary_side()?;
        let (lo, hi) = if let Some(span_index) = self.surface.span_index() {
            let a = side.uv(0.0);
            let b = side.uv(1.0);
            span_index.enclose_subbox_fp((a[0], b[0]), (a[1], b[1]))?
        } else {
            let encloser = self
                .encloser
                .get_or_init(|| FaceEncloser::new(self.surface.nurbs()))
                .as_ref()?;
            let curve = SideCurve {
                encloser,
                surface: self.surface.nurbs(),
                a: side.uv(0.0),
                b: side.uv(1.0),
            };
            curve.enclose(0.0, 1.0)?
        };
        let pad = self.band();
        let mut out = ([0.0; 3], [0.0; 3]);
        for ((((&l, &h), (&lp, &hp)), out_lo), out_hi) in lo
            .iter()
            .zip(hi.iter())
            .zip(self.lo_point.iter().zip(self.hi_point.iter()))
            .zip(out.0.iter_mut())
            .zip(out.1.iter_mut())
        {
            *out_lo = l.min(lp).min(hp) - pad;
            *out_hi = h.max(lp).max(hp) + pad;
        }
        Some(out)
    }

    /// The curve point at `t`. The ends are the authored vertices exactly
    /// (identity by index, never by evaluation).
    pub(super) fn eval(&self, t: f64) -> [f64; 3] {
        if t <= 0.0 {
            return self.lo_point;
        }
        if t >= 1.0 {
            return self.hi_point;
        }
        let Some(side) = self.primary_side() else {
            return self.lo_point;
        };
        let uv = side.uv(t);
        arr(self.surface.subs(uv[0], uv[1]))
    }

    /// The uv of `t` on `face`'s side of this edge (exact: a side is a
    /// straight uv segment and E1 holds the parameter common).
    pub(super) fn uv_on(&self, face: u32, t: f64) -> Option<[f64; 2]> {
        self.sides
            .iter()
            .find(|side| side.face == face)
            .map(|side| side.uv(t.clamp(0.0, 1.0)))
    }

    /// The uv of `t` on a specific loop side `side_index` of `face`, preventing
    /// periodic seam faces that traverse the same edge twice from teleporting
    /// onto the wrong seam copy.
    pub(super) fn uv_on_side(&self, face: u32, side_index: usize, t: f64) -> Option<[f64; 2]> {
        self.sides
            .iter()
            .find(|side| side.face == face && side.index == side_index)
            .or_else(|| self.sides.iter().find(|side| side.face == face))
            .map(|side| side.uv(t.clamp(0.0, 1.0)))
    }

    /// The nearest curve point to `p`: a coarse scan, golden section around
    /// the best sample, then Newton on `(C(t) - p) . C'(t) = 0`, a step kept
    /// only when it does not increase the gap. One primitive for every
    /// point-to-edge question (it replaces `side_param`, `closest_on_edge`,
    /// chord ratios and 3D chord gates).
    pub(super) fn project(&self, p: [f64; 3]) -> CurveProjection {
        if self.straight {
            let (a, b) = (self.lo_point, self.hi_point);
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
            let t = if len2 > 0.0 {
                (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1] + (p[2] - a[2]) * ab[2]) / len2)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            let point = if self.surface.is_affine_planar() {
                [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]]
            } else {
                self.eval(t)
            };
            return CurveProjection {
                t,
                point,
                gap: dist(point, p),
            };
        }
        let Some(side) = self.primary_side() else {
            return CurveProjection {
                t: 0.0,
                point: self.lo_point,
                gap: dist(self.lo_point, p),
            };
        };
        project_on_side_fast(&self.surface, side.uv_lo, side.uv_hi, p)
    }

    /// Nearest curve point to `p`, warm-starting Newton from `hint_t` when
    /// supplied and falling back to [`EdgeCurve::project`] if Newton does not
    /// converge cleanly within `self.band()`.
    pub(super) fn project_hinted(&self, p: [f64; 3], hint_t: Option<f64>) -> CurveProjection {
        if self.straight {
            return self.project(p);
        }
        if let Some(t0) = hint_t {
            if let Some(side) = self.primary_side() {
                if let Some(proj) = project_on_side_hinted(
                    &self.surface,
                    side.uv_lo,
                    side.uv_hi,
                    p,
                    t0,
                    self.band(),
                ) {
                    return proj;
                }
            }
        }
        self.project(p)
    }

    /// The certified predicate "is `p` on this edge within `exact`" (the
    /// edge's exact curve on its primary side, Bernstein enclosures). The
    /// float projection seeds the upper bound: when it already lands within
    /// `exact`, the answer is `On` without subdividing.
    pub(super) fn certified_on(&self, p: [f64; 3], exact: f64) -> super::enclosure::Decision {
        use super::enclosure::{point_on_curve, Decision, SideCurve};
        let projected = self.project(p);
        if self.agreement > exact {
            // The edge's two incident sides disagree by more than `exact`, so
            // the primary side alone cannot certify coincidence within `exact`.
            if projected.gap <= self.agreement {
                super::witness::event("incidence", "edge_agreement_blocks_certified"); // @witness(incidence.edge_agreement_blocks_certified)
                return Decision::Unresolved {
                    lower: 0.0,
                    upper: projected.gap.max(self.agreement),
                };
            }
        }
        if projected.gap <= exact {
            return Decision::On { gap: projected.gap };
        }
        let Some(encloser) = self
            .encloser
            .get_or_init(|| super::enclosure::FaceEncloser::new(self.surface.nurbs()))
            .as_ref()
        else {
            return Decision::Unresolved {
                lower: 0.0,
                upper: projected.gap,
            };
        };
        let Some(side) = self.primary_side() else {
            return Decision::Unresolved {
                lower: 0.0,
                upper: projected.gap,
            };
        };
        point_on_curve(
            &SideCurve {
                encloser,
                surface: self.surface.nurbs(),
                a: side.uv_lo,
                b: side.uv_hi,
            },
            p,
            exact,
        )
    }

    /// The exact band of this edge: 1e-9 of its scale (Certified
    /// coincidence under the near-band policy), floored by coordinate
    /// [`ArithmeticBound`].
    pub(super) fn exact(&self) -> f64 {
        ExactBand::from_span(self.scale)
            .with_arithmetic(ArithmeticBound::of_coords(&[self.lo_point, self.hi_point]))
    }

    /// The support point at parameter `t`.
    pub(super) fn point_at(&self, t: f64) -> SupportPoint {
        let t = t.clamp(0.0, 1.0);
        SupportPoint {
            t,
            point: self.eval(t),
        }
    }

    /// The support point naming `p` on this edge, when `p` is within
    /// `band_mm` of the curve. Ends snap to the authored vertex when within
    /// the edge's own rounding band.
    pub(super) fn support_of(&self, p: [f64; 3], band_mm: f64) -> Option<SupportPoint> {
        let projection = self.project(p);
        if projection.gap > band_mm {
            return None;
        }
        let band = self.band();
        if dist(p, self.lo_point) <= band {
            return Some(self.point_at(0.0));
        }
        if dist(p, self.hi_point) <= band {
            return Some(self.point_at(1.0));
        }
        Some(SupportPoint {
            t: projection.t,
            point: projection.point,
        })
    }
}

/// Whether `curve(t)` is the chord `lo -> hi` at the chord's own parameter,
/// to rounding, at interior probes.
fn is_chord(curve: impl Fn(f64) -> [f64; 3], lo: [f64; 3], hi: [f64; 3], scale: f64) -> bool {
    [0.125, 0.25, 0.5, 0.75, 0.875].iter().all(|&t| {
        let chord = [
            lo[0] + t * (hi[0] - lo[0]),
            lo[1] + t * (hi[1] - lo[1]),
            lo[2] + t * (hi[2] - lo[2]),
        ];
        dist(curve(t), chord) <= STRAIGHT_ROUNDING * scale
    })
}

/// Nearest point of the surface restricted to the uv segment `uv_a -> uv_b`.
/// `eval(t)` must return the curve point (ends exact).
/// The first of the samples `k / samples` (k = 0..=samples) with the least
/// `gap` under `total_cmp`, each sample evaluated once: the sample
/// `min_by(|x, y| gap(x).total_cmp(&gap(y)))` picks, at half the evaluations.
/// `steps` golden-section steps on `[lo, hi]` toward the least `gap`
/// (`x1 = hi - phi (hi - lo)`, `x2 = lo + phi (hi - lo)`; keep `[lo, x2]`
/// when `gap(x1) <= gap(x2)`, else `[x1, hi]`). A probe equal bit for bit to
/// one of the previous step's two (about a third are) reuses its value: the
/// same interval as evaluating every probe, with fewer evaluations.
pub(super) fn golden_section(
    mut lo: f64,
    mut hi: f64,
    steps: usize,
    gap: &impl Fn(f64) -> f64,
) -> (f64, f64) {
    let phi = 0.5 * (5.0f64.sqrt() - 1.0);
    let mut known: [(u64, f64); 2] = [(f64::NAN.to_bits(), 0.0); 2];
    let probe = |x: f64, known: &[(u64, f64); 2]| {
        known
            .iter()
            .find(|(bits, _)| *bits == x.to_bits())
            .map_or_else(|| gap(x), |(_, value)| *value)
    };
    for _ in 0..steps {
        let (x1, x2) = (hi - phi * (hi - lo), lo + phi * (hi - lo));
        let (g1, g2) = (probe(x1, &known), probe(x2, &known));
        known = [(x1.to_bits(), g1), (x2.to_bits(), g2)];
        if g1 <= g2 {
            hi = x2;
        } else {
            lo = x1;
        }
    }
    (lo, hi)
}

pub(super) fn first_least_sample(samples: usize, gap: impl Fn(f64) -> f64) -> f64 {
    let step = 1.0 / samples as f64;
    let mut best = 0.0;
    let mut best_gap = f64::NAN;
    for k in 0..=samples {
        let x = k as f64 * step;
        let value = gap(x);
        if k == 0 || value.total_cmp(&best_gap).is_lt() {
            best = x;
            best_gap = value;
        }
    }
    best
}

/// Fast single-pass projection onto a side curve of a [`SharedSurface`].
/// Uses single-pass `eval_ders2` in Newton and a compact scan/golden bracket
/// for single-span low-degree patches.
fn project_on_side_fast(
    surface: &super::fast_surface::SharedSurface,
    uv_a: [f64; 2],
    uv_b: [f64; 2],
    p: [f64; 3],
) -> CurveProjection {
    let (du, dv) = (uv_b[0] - uv_a[0], uv_b[1] - uv_a[1]);
    let eval = |t: f64| -> [f64; 3] {
        let q = surface.subs(uv_a[0] + t * du, uv_a[1] + t * dv);
        [q.x, q.y, q.z]
    };
    let gap2 = |t: f64| {
        let q = eval(t);
        (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)
    };
    let (scan, golden_steps) = if surface.is_single_span_fast() {
        (16usize, 18usize)
    } else {
        (SCAN, 26usize)
    };
    let step = 1.0 / scan as f64;
    let best = first_least_sample(scan, gap2);
    let (mut lo, mut hi) = ((best - step).max(0.0), (best + step).min(1.0));
    (lo, hi) = golden_section(lo, hi, golden_steps, &gap2);
    let mut t = 0.5 * (lo + hi);
    let mut g = gap2(t);
    let residual = |t: f64| {
        let (u, v) = (uv_a[0] + t * du, uv_a[1] + t * dv);
        let (c, su, sv, suu, suv, svv) = surface.eval_ders2(u, v);
        let r = Vector3::new(c.x - p[0], c.y - p[1], c.z - p[2]);
        let d1 = su * du + sv * dv;
        let d2 = suu * (du * du) + suv * (2.0 * du * dv) + svv * (dv * dv);
        (r.dot(d1), d1.dot(d1) + r.dot(d2))
    };
    let (mut f, mut fp) = residual(t);
    for _ in 0..8 {
        if !fp.gt(&0.0) || !f.is_finite() || f == 0.0 {
            break;
        }
        let next = (t - f / fp).clamp(0.0, 1.0);
        if next == t {
            break;
        }
        let gn = gap2(next);
        let (fn_, fpn) = residual(next);
        const STEP_REL_GUARD: f64 = 1.0e-9; // H-3: dimensionless step decrease guard
        const STEP_ABS_FLOOR: f64 = 1.0e-30; // H-3: sub-ULP squared residual floor
        if !fn_.abs().lt(&f.abs()) || !gn.le(&(g * (1.0 + STEP_REL_GUARD) + STEP_ABS_FLOOR)) {
            break;
        }
        t = next;
        g = gn;
        f = fn_;
        fp = fpn;
    }
    CurveProjection {
        t,
        point: eval(t),
        gap: g.sqrt(),
    }
}

/// Warm-started Newton projection onto a side curve from `hint_t`. Returns
/// `Some` only when Newton settles cleanly to a stationary point (or domain
/// endpoint) within `band`, else `None` so the caller falls back to the full
/// global scan + golden section.
fn project_on_side_hinted(
    surface: &super::fast_surface::SharedSurface,
    uv_a: [f64; 2],
    uv_b: [f64; 2],
    p: [f64; 3],
    hint_t: f64,
    band: f64,
) -> Option<CurveProjection> {
    let (du, dv) = (uv_b[0] - uv_a[0], uv_b[1] - uv_a[1]);
    let mut t = hint_t.clamp(0.0, 1.0);
    let band2 = band * band;
    let mut last_g = f64::INFINITY;
    for _ in 0..8 {
        let (u, v) = (uv_a[0] + t * du, uv_a[1] + t * dv);
        let (c, su, sv, suu, suv, svv) = surface.eval_ders2(u, v);
        let rx = c.x - p[0];
        let ry = c.y - p[1];
        let rz = c.z - p[2];
        let g = rx * rx + ry * ry + rz * rz;
        let d1 = su * du + sv * dv;
        let d1_sq = d1.dot(d1);
        let f = rx * d1.x + ry * d1.y + rz * d1.z;
        last_g = g;
        let stationary =
            f.abs() <= 1.0e-11 * (d1_sq + 1.0) || (t == 0.0 && f >= 0.0) || (t == 1.0 && f <= 0.0);
        if stationary {
            return (g <= band2).then(|| CurveProjection {
                t,
                point: [c.x, c.y, c.z],
                gap: g.sqrt(),
            });
        }
        let d2 = suu * (du * du) + suv * (2.0 * du * dv) + svv * (dv * dv);
        let fp = d1_sq + rx * d2.x + ry * d2.y + rz * d2.z;
        if !fp.gt(&0.0) || !f.is_finite() {
            return None;
        }
        let step = f / fp;
        if step.abs() > 0.25 {
            return None;
        }
        let next = (t - step).clamp(0.0, 1.0);
        if (next - t).abs() <= 1.0e-14 {
            t = next;
            break;
        }
        t = next;
    }
    if last_g <= band2 {
        let (u, v) = (uv_a[0] + t * du, uv_a[1] + t * dv);
        let (c, su, sv) = surface.eval_ders1(u, v);
        let rx = c.x - p[0];
        let ry = c.y - p[1];
        let rz = c.z - p[2];
        let g = rx * rx + ry * ry + rz * rz;
        let d1 = su * du + sv * dv;
        let d1_sq = d1.dot(d1);
        let f = rx * d1.x + ry * d1.y + rz * d1.z;
        let stationary =
            f.abs() <= 1.0e-10 * (d1_sq + 1.0) || (t == 0.0 && f >= 0.0) || (t == 1.0 && f <= 0.0);
        if stationary && g <= band2 {
            return Some(CurveProjection {
                t,
                point: [c.x, c.y, c.z],
                gap: g.sqrt(),
            });
        }
    }
    None
}

#[cfg(test)]
pub(super) fn project_on_side<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    uv_a: [f64; 2],
    uv_b: [f64; 2],
    p: [f64; 3],
    eval: impl Fn(f64) -> [f64; 3],
) -> CurveProjection {
    let gap2 = |t: f64| {
        let q = eval(t);
        (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)
    };
    let step = 1.0 / SCAN as f64;
    let best = first_least_sample(SCAN, gap2);
    let (mut lo, mut hi) = ((best - step).max(0.0), (best + step).min(1.0));
    (lo, hi) = golden_section(lo, hi, 60, &gap2);
    let mut t = 0.5 * (lo + hi);
    let mut g = gap2(t);
    // Newton on f(t) = (C - p) . C', C' = Su du + Sv dv,
    // f' = C'.C' + (C - p) . (Suu du^2 + 2 Suv du dv + Svv dv^2).
    // A step is kept when it reduces |f| (the squared gap is flat to rounding
    // near the foot, so it cannot judge the last digits of t) and does not
    // raise the gap beyond rounding.
    let (du, dv) = (uv_b[0] - uv_a[0], uv_b[1] - uv_a[1]);
    let residual = |t: f64| {
        let (u, v) = (uv_a[0] + t * du, uv_a[1] + t * dv);
        let c = surface.subs(u, v);
        let r = Vector3::new(c.x - p[0], c.y - p[1], c.z - p[2]);
        let d1 = surface.uder(u, v) * du + surface.vder(u, v) * dv;
        let d2 = surface.uuder(u, v) * (du * du)
            + surface.uvder(u, v) * (2.0 * du * dv)
            + surface.vvder(u, v) * (dv * dv);
        (r.dot(d1), d1.dot(d1) + r.dot(d2))
    };
    let (mut f, mut fp) = residual(t);
    for _ in 0..8 {
        if !fp.gt(&0.0) || !f.is_finite() || f == 0.0 {
            break;
        }
        let next = (t - f / fp).clamp(0.0, 1.0);
        if next == t {
            break;
        }
        let gn = gap2(next);
        let (fn_, fpn) = residual(next);
        const STEP_REL_GUARD: f64 = 1.0e-9; // H-3: dimensionless step decrease guard
        const STEP_ABS_FLOOR: f64 = 1.0e-30; // H-3: sub-ULP squared residual floor
        if !fn_.abs().lt(&f.abs()) || !gn.le(&(g * (1.0 + STEP_REL_GUARD) + STEP_ABS_FLOOR)) {
            break;
        }
        t = next;
        g = gn;
        f = fn_;
        fp = fpn;
    }
    CurveProjection {
        t,
        point: eval(t),
        gap: g.sqrt(),
    }
}

/// A point named by its support and parameter. Fields are private: only the
/// authorities in this module mint one.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SupportPoint {
    t: f64,
    point: [f64; 3],
}

impl SupportPoint {
    pub(super) fn t(&self) -> f64 {
        self.t
    }
    pub(super) fn point(&self) -> [f64; 3] {
        self.point
    }
}

/// The ordered points of one support. Every face incident to the support
/// reads this one list (K6 by construction).
#[derive(Clone, Debug, Default)]
pub(super) struct SupportList {
    points: Vec<SupportPoint>,
}

impl SupportList {
    /// Inserts `point`, merging it into an existing entry within `band_mm`
    /// (model distance). Returns the index of the entry that names it.
    pub(super) fn insert(&mut self, point: SupportPoint, band_mm: f64) -> usize {
        if let Some(index) = self
            .points
            .iter()
            .position(|q| dist(q.point, point.point) <= band_mm)
        {
            return index;
        }
        let at = self.points.partition_point(|q| q.t < point.t);
        self.points.insert(at, point);
        at
    }

    pub(super) fn points(&self) -> &[SupportPoint] {
        &self.points
    }
}

/// A point projected onto a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FaceProjection {
    pub(super) uv: [f64; 2],
    pub(super) gap: f64,
    pub(super) in_trim: bool,
}

/// Cached 17 x 17 chart samples, maximum cell radius, and 4 x 4 sub-patch
/// 3D bounding boxes (each covering 5 x 5 chart samples, padded by cell sag).
#[derive(Clone, Debug)]
struct ChartCache {
    samples: Vec<([f64; 2], [f64; 3])>,
    max_radius: f64,
    sub_boxes: [([f64; 3], [f64; 3]); 16],
}

/// One authored face: exact surface and trim.
#[derive(Clone, Debug)]
pub(super) struct FaceRegion {
    face: (usize, u32),
    surface: super::fast_surface::SharedSurface,
    corners_uv: Vec<[f64; 2]>,
    /// The loop's edges in loop order, with whether the loop runs lo -> hi.
    edges: Vec<(EdgeKey, bool)>,
    plane: Option<([f64; 3], f64)>,
    /// The Bernstein encloser of `surface`, built on first certified use.
    encloser: std::sync::OnceLock<Option<super::enclosure::FaceEncloser>>,
    /// A 17 x 17 sample of the chart `(uv, point)`, maximum grid-edge step
    /// length, and 4 x 4 sub-patch boxes, built on first use.
    chart: std::sync::OnceLock<ChartCache>,
}

impl FaceRegion {
    fn chart_cache(&self) -> &ChartCache {
        self.chart.get_or_init(|| {
            const N: usize = 16;
            let stride = N + 1;
            let dom = self.surface.domain();
            let mut samples = Vec::with_capacity(stride * stride);
            for i in 0..=N {
                for j in 0..=N {
                    let uv = dom.eval_normalized(i as f64 / N as f64, j as f64 / N as f64);
                    samples.push((uv, arr(self.surface.subs(uv[0], uv[1]))));
                }
            }
            let mut max_radius = 0.0f64;
            let mut sub_sag = [0.0f64; 16];
            let mut sub_half_diag = [0.0f64; 16];
            for i in 0..N {
                for j in 0..N {
                    let (Some(&(_, p00)), Some(&(_, p01)), Some(&(_, p10)), Some(&(_, p11))) = (
                        samples.get(i * stride + j),
                        samples.get(i * stride + j + 1),
                        samples.get((i + 1) * stride + j),
                        samples.get((i + 1) * stride + j + 1),
                    ) else {
                        continue;
                    };
                    let mean = [
                        0.25 * (p00[0] + p01[0] + p10[0] + p11[0]),
                        0.25 * (p00[1] + p01[1] + p10[1] + p11[1]),
                        0.25 * (p00[2] + p01[2] + p10[2] + p11[2]),
                    ];
                    let mid_uv = dom
                        .eval_normalized((i as f64 + 0.5) / N as f64, (j as f64 + 0.5) / N as f64);
                    let c = arr(self.surface.subs(mid_uv[0], mid_uv[1]));
                    let sag = dist(c, mean);
                    let half_diag = 0.5 * dist(p00, p11).max(dist(p01, p10));
                    max_radius = max_radius.max(half_diag + 2.0 * sag);
                    let bi = i / 4;
                    let bj = j / 4;
                    let idx = bi * 4 + bj;
                    if let Some(slot) = sub_sag.get_mut(idx) {
                        *slot = slot.max(sag);
                    }
                    if let Some(slot) = sub_half_diag.get_mut(idx) {
                        *slot = slot.max(half_diag);
                    }
                }
            }
            const CHART_BOX_PAD: f64 = 1.0e-5; // H-3: chart sub-box safety margin
            let single_span = self.surface.is_single_span_fast();
            let mut sub_boxes = [([0.0; 3], [0.0; 3]); 16];
            for ((idx, box_slot), (&sag, &half_diag)) in sub_boxes
                .iter_mut()
                .enumerate()
                .zip(sub_sag.iter().zip(sub_half_diag.iter()))
            {
                let bi = idx / 4;
                let bj = idx % 4;
                let mut lo = [f64::INFINITY; 3];
                let mut hi = [f64::NEG_INFINITY; 3];
                for i in (bi * 4)..=(bi * 4 + 4) {
                    for j in (bj * 4)..=(bj * 4 + 4) {
                        if let Some(&(_, q)) = samples.get(i * stride + j) {
                            aabb_expand(&mut lo, &mut hi, q);
                        }
                    }
                }
                let pad = if single_span {
                    4.0 * sag + CHART_BOX_PAD
                } else {
                    4.0 * sag + 0.5 * half_diag + CHART_BOX_PAD
                };
                *box_slot = (
                    [lo[0] - pad, lo[1] - pad, lo[2] - pad],
                    [hi[0] + pad, hi[1] + pad, hi[2] + pad],
                );
            }
            ChartCache {
                samples,
                max_radius,
                sub_boxes,
            }
        })
    }

    /// The certified predicate "is `p` on this face's surface within
    /// `exact`" over the trim's uv bounding box, and whether the best uv
    /// found lies in the trim (the trim test is the polygon's, exact up to
    /// rounding). `None` when the surface has no encloser.
    pub(super) fn certified_on_surface(
        &self,
        p: [f64; 3],
        exact: f64,
    ) -> Option<(super::enclosure::Decision, bool)> {
        let encloser = self
            .encloser
            .get_or_init(|| super::enclosure::FaceEncloser::new(self.surface.nurbs()))
            .as_ref()?;
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for &c in &self.corners_uv {
            aabb_2d_expand(&mut lo, &mut hi, c);
        }
        let (decision, uv) = super::enclosure::point_on_surface(
            encloser,
            self.surface.nurbs(),
            ((lo[0], hi[0]), (lo[1], hi[1])),
            p,
            exact,
        );
        Some((decision, self.uv_in_trim(uv)))
    }

    pub(super) fn face(&self) -> (usize, u32) {
        self.face
    }
    pub(super) fn surface(&self) -> &super::fast_surface::SharedSurface {
        &self.surface
    }
    pub(super) fn corners_uv(&self) -> &[[f64; 2]] {
        &self.corners_uv
    }
    pub(super) fn edges(&self) -> &[(EdgeKey, bool)] {
        &self.edges
    }
    /// The plane `(unit normal, offset)` when the face's SURFACE is planar.
    pub(super) fn plane(&self) -> Option<([f64; 3], f64)> {
        self.plane
    }

    /// Whether `uv` is inside the trim (the corner polygon: every side is a
    /// straight uv segment, so this is exact up to rounding). Points on the
    /// polygon's boundary count as inside.
    pub(super) fn uv_in_trim(&self, uv: [f64; 2]) -> bool {
        uv_in_polygon(&self.corners_uv, uv)
    }

    /// Projects `p` onto the face surface (the robust inverter of
    /// surface_measure, hinted by `hint`).
    pub(super) fn project(&self, p: [f64; 3], hint: Option<[f64; 2]>) -> FaceProjection {
        let ((u, v), _verified) =
            super::surface_measure::invert(&self.surface, p, hint.map(|h| (h[0], h[1])));
        let q = arr(self.surface.subs(u, v));
        FaceProjection {
            uv: [u, v],
            gap: dist(q, p),
            in_trim: self.uv_in_trim([u, v]),
        }
    }
}

/// Crossing-number containment with a boundary-inclusive test.
pub(super) fn uv_in_polygon(polygon: &[[f64; 2]], uv: [f64; 2]) -> bool {
    let n = polygon.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    for (a, b) in polygon
        .iter()
        .copied()
        .zip(polygon.iter().copied().cycle().skip(1))
    {
        if super::float_cover::point_segment_gap_uv(uv, a, b) <= UV_POLY_EDGE_TOL {
            return true;
        }
        if (a[1] > uv[1]) != (b[1] > uv[1]) {
            let x = a[0] + (uv[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if uv[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// The P1 authority: every edge curve and face region of the leaves.
#[derive(Debug, Default)]
pub(super) struct Incidence {
    edges: rustc_hash::FxHashMap<EdgeKey, usize>,
    curves: Vec<EdgeCurve>,
    refused: BTreeMap<EdgeKey, EdgeRefusal>,
    regions: BTreeMap<(usize, u32), FaceRegion>,
    /// Faces with no exact surface or no authored loop parameters.
    unregioned: Vec<(usize, u32)>,
    grid: std::sync::OnceLock<CurveGrid>,
}

impl Incidence {
    /// Builds every curve and region once.
    pub(super) fn build(leaves: &[LeafSolid]) -> Self {
        if current_model_extent().is_some() {
            Self::build_inner(leaves)
        } else {
            with_leaves_extent(leaves, || Self::build_inner(leaves))
        }
    }

    fn build_inner(leaves: &[LeafSolid]) -> Self {
        let mut out = Incidence::default();
        let geom_extent = leaves_extent(leaves);
        let arith_extent = ArithmeticBound::of_leaves(leaves).as_f64() / 1.0e-9; // H-3: dimensionless extent ratio
        let extent = geom_extent.max(arith_extent);
        for (leaf_index, leaf) in leaves.iter().enumerate() {
            let boundary = leaf.boundary();
            let vertices = boundary.vertices();
            let mut sides: BTreeMap<EdgeKey, Vec<(Side, super::fast_surface::SharedSurface)>> =
                BTreeMap::new();
            let mut all_keys: Vec<EdgeKey> = Vec::new();
            for (face_index, face) in boundary.faces().iter().enumerate() {
                let reference = FaceRef::new(leaf_index, face_index as u32);
                let loop_ = face.loop_();
                let count = loop_.len();
                let edges: Vec<(EdgeKey, bool)> = loop_
                    .iter()
                    .copied()
                    .zip(loop_.iter().copied().cycle().skip(1))
                    .map(|(a, b)| (EdgeKey::new(leaf_index, a, b), a < b))
                    .collect();
                all_keys.extend(edges.iter().map(|(key, _)| *key));
                let (Ok(surface), Some(corners)) = (
                    face_surface(leaf, reference).map(|s| s.surface),
                    authored_loop_uv(leaf, reference),
                ) else {
                    out.unregioned.push((leaf_index, face_index as u32));
                    continue;
                };
                if corners.len() != count {
                    out.unregioned.push((leaf_index, face_index as u32));
                    continue;
                }
                let netted = face.net().is_some_and(|net| !is_chord_net(net));
                for (i, (key, forward)) in edges.iter().enumerate() {
                    let (Some(&start), Some(&end)) = (corners.get(i), corners.get((i + 1) % count))
                    else {
                        continue;
                    };
                    let (uv_lo, uv_hi) = if *forward { (start, end) } else { (end, start) };
                    sides.entry(*key).or_default().push((
                        Side {
                            face: face_index as u32,
                            index: i,
                            uv_lo,
                            uv_hi,
                            netted,
                        },
                        surface.clone(),
                    ));
                }
                let plane = super::support_audit::face_plane(
                    leaves,
                    (leaf_index, face_index as u32),
                    extent,
                );
                out.regions.insert(
                    (leaf_index, face_index as u32),
                    FaceRegion {
                        face: (leaf_index, face_index as u32),
                        surface,
                        corners_uv: corners,
                        edges,
                        plane,
                        encloser: std::sync::OnceLock::new(),
                        chart: std::sync::OnceLock::new(),
                    },
                );
            }
            all_keys.sort();
            all_keys.dedup();
            for key in all_keys {
                let (Some(&lo_point), Some(&hi_point)) =
                    (vertices.get(key.lo), vertices.get(key.hi))
                else {
                    out.refused.insert(key, EdgeRefusal::NoSide);
                    continue;
                };
                let Some(mut users) = sides.remove(&key) else {
                    out.refused.insert(key, EdgeRefusal::NoSide);
                    continue;
                };
                // netted first, then lowest face index: deterministic
                users.sort_by_key(|(side, _)| (!side.netted, side.face));
                let Some((primary_side, primary_surface)) = users.first() else {
                    out.refused.insert(key, EdgeRefusal::NoSide);
                    continue;
                };
                let scale = scale_of(&[lo_point, hi_point]);
                let at = |side: &Side, surface: &super::fast_surface::SharedSurface, t: f64| {
                    let uv = side.uv(t);
                    arr(surface.subs(uv[0], uv[1]))
                };
                let probes = [0.125, 0.25, 0.5, 0.75, 0.875];
                let mut agreement = 0.0f64;
                for (side, surface) in users.iter().skip(1) {
                    // a bilinear quad side is a chord: it is only compared when
                    // both sides are exact nets (E1 is about the two nets)
                    if !(side.netted && primary_side.netted) {
                        continue;
                    }
                    for t in probes {
                        agreement = agreement.max(dist(
                            at(side, surface, t),
                            at(primary_side, primary_surface, t),
                        ));
                    }
                }
                // Two exact nets that disagree along the edge by more than the
                // band still bound ONE edge: refusing it left the edge with no
                // list, so each face cut it on its own (the pre-table rule,
                // and the unpaired cells of the remaining refusals). The curve
                // is the primary side's (netted first, then lowest face); the
                // gap is kept on the curve (`agreement`) and counted, so its
                // points are graded FloatDecided, never certified.
                if agreement > same_point(&[lo_point, hi_point]) {
                    super::witness::event("incidence", "edge_nets_disagree_kept");
                    // @witness(incidence.edge_nets_disagree_kept)
                }
                let (primary_side, surface) = (*primary_side, primary_surface.clone());
                // Straight means the curve IS the chord with the chord's own
                // parameter, to rounding (1e-12 of scale): the projection's
                // fast path evaluates the chord ratio. The identity band
                // (1e-6 of scale, ~2e-3 mm at hypercar scale) admits curved
                // and non-uniform edges (measured 2026-11-22: on-curve gaps
                // to 7.6e-4 mm on suspension_rear with the band here).
                let straight = is_chord(
                    |t| at(&primary_side, &surface, t),
                    lo_point,
                    hi_point,
                    scale,
                );
                let curve_index = out.curves.len();
                out.curves.push(EdgeCurve {
                    key,
                    lo_point,
                    hi_point,
                    sides: users.iter().map(|(side, _)| *side).collect(),
                    primary: 0,
                    surface,
                    straight,
                    agreement,
                    scale,
                    encloser: std::sync::OnceLock::new(),
                    boxed: std::sync::OnceLock::new(),
                });
                out.edges.insert(key, curve_index);
            }
        }
        out
    }

    /// Thread-local memoized [`Incidence::build`] keyed by leaf-set content
    /// and active ROI mask id, avoiding rebuilding the exact same incidence
    /// table across `vertices_on_other_leaves` and `IdentityTable::build`.
    pub(super) fn cached(leaves: &[LeafSolid]) -> std::sync::Arc<Self> {
        type IncidenceMemoEntry = ((u64, u64), std::sync::Arc<Incidence>);
        thread_local! {
            static MEMO: std::cell::RefCell<Option<IncidenceMemoEntry>> =
                const { std::cell::RefCell::new(None) };
        }
        let key = (
            super::membership::leaf_set_key(leaves),
            super::roi::current_id(),
        );
        if let Some(hit) = MEMO.with(|m| {
            m.borrow()
                .as_ref()
                .filter(|(k, _)| *k == key)
                .map(|(_, v)| v.clone())
        }) {
            return hit;
        }
        let built = std::sync::Arc::new(Self::build(leaves));
        MEMO.with(|m| *m.borrow_mut() = Some((key, built.clone())));
        built
    }

    pub(super) fn edge(&self, key: EdgeKey) -> Option<&EdgeCurve> {
        self.edges
            .get(&key)
            .and_then(|&index| self.curves.get(index))
    }

    /// Every built (non-refused) edge curve, in key order.
    pub(super) fn edge_curves(&self) -> impl Iterator<Item = &EdgeCurve> {
        self.curves.iter()
    }

    /// The lazily constructed spatial index over this incidence table's edge
    /// curves, built once per evaluation and shared across promotion, edge
    /// lists, and foreign-run collection.
    pub(super) fn curve_grid(&self, leaves: &[LeafSolid]) -> &CurveGrid {
        self.grid
            .get_or_init(|| CurveGrid::new(&self.curves, leaves))
    }

    pub(super) fn region(&self, face: (usize, u32)) -> Option<&FaceRegion> {
        self.regions.get(&face)
    }

    /// (invariant I-2, one place): the uv on `face` of a point whose model
    /// position a pass has just moved to `point`, from its old uv `uv`.
    ///
    /// - A uv on a side of the face (an arc end on the boundary) stays on
    ///   that side: the uv of the edge's exact parameter of `point` on this
    ///   face's side (E1: every side carries the same parameter), when the
    ///   point lies within the edge's band.
    /// - Otherwise the face's exact surface is inverted at `point`, hinted
    ///   by the old uv, and the result is kept when it lands within the band.
    ///
    /// `None` keeps the old uv (no face region, or the point is not on the
    /// face within the band: counted, not forced).
    pub(super) fn place_uv(
        &self,
        face: (usize, u32),
        uv: [f64; 2],
        point: [f64; 3],
    ) -> Option<[f64; 2]> {
        let region = self.regions.get(&face)?;
        let corners = &region.corners_uv;
        let band = band_at(point);
        for (i, (&a, &b)) in corners
            .iter()
            .zip(corners.iter().cycle().skip(1))
            .enumerate()
        {
            if super::float_cover::point_segment_gap_uv(uv, a, b) > UV_SIDE_GAP_TOL {
                continue;
            }
            let Some(&(key, _)) = region.edges.get(i) else {
                continue;
            };
            let Some(curve) = self.edge(key) else {
                continue;
            };
            let projection = curve.project(point);
            if projection.gap > band {
                super::witness::event("incidence", "w3_side_point_off_edge"); // @witness(incidence.w3_side_point_off_edge)
                                                                              // Continue scanning: at a corner shared by two sides, `uv` lies
                                                                              // on both sides while `point` may belong to the adjacent side.
                continue;
            }
            // An authored vertex is its corner uv exactly; only snap within the
            // exact band so distinct points inside `band` stay at their true t.
            let exact = curve.exact();
            let at = if projection.t <= 0.0 || dist(point, curve.lo_point) <= exact {
                curve.uv_on_side(face.1, i, 0.0)
            } else if projection.t >= 1.0 || dist(point, curve.hi_point) <= exact {
                curve.uv_on_side(face.1, i, 1.0)
            } else {
                curve.uv_on_side(face.1, i, projection.t)
            };
            super::witness::event_if("incidence", "w3_side_placed", at.is_some()); // @witness(incidence.w3_side_placed)
            return at;
        }
        let projection = region.project(point, Some(uv));
        if projection.gap > band {
            super::witness::event("incidence", "w3_point_off_face"); // @witness(incidence.w3_point_off_face)
            return None;
        }
        super::witness::event("incidence", "w3_placed"); // @witness(incidence.w3_placed)
        Some(projection.uv)
    }

    /// Fact I2: whether the uv polyline `points` on `face` runs along edge
    /// `key` of that face: every point, evaluated on the face's exact surface,
    /// within the edge's band of its curve, the parameter monotone, and at
    /// least one point interior to the edge (two vertices alone are not a
    /// run). Proximity of a whole monotone run, not of one point.
    pub(super) fn run_along(&self, face: (usize, u32), key: EdgeKey, points: &[[f64; 2]]) -> bool {
        if points.len() < 2 {
            return false;
        }
        let (Some(region), Some(curve)) = (self.regions.get(&face), self.edge(key)) else {
            return false;
        };
        if !region.edges.iter().any(|(k, _)| *k == key) {
            return false;
        }
        let band = curve.band();
        let mut ts = Vec::with_capacity(points.len());
        for uv in points {
            let p = arr(region.surface.subs(uv[0], uv[1]));
            let projection = curve.project(p);
            if projection.gap > band {
                return false;
            }
            ts.push(projection.t);
        }
        let up = ts.iter().zip(ts.iter().skip(1)).all(|(a, b)| b > a);
        let down = ts.iter().zip(ts.iter().skip(1)).all(|(a, b)| b < a);
        (up || down) && ts.iter().any(|t| *t > 0.0 && *t < 1.0)
    }

    /// Fact I2 for a chord whose ends lie on edge `key` of `face`: whether
    /// it CUTS the face, i.e. some point is off the edge's exact curve by
    /// more than a tight band (the trace's accuracy, not the identity band:
    /// at 1e-5 mm a real feature sits inside the identity band) and lies
    /// inside the face's trim. A chord that only bulges outward is not on
    /// this face; one that stays on the curve is the edge itself.
    pub(super) fn chord_cuts(&self, face: (usize, u32), key: EdgeKey, points: &[[f64; 2]]) -> bool {
        let (Some(region), Some(curve)) = (self.regions.get(&face), self.edge(key)) else {
            return false;
        };
        let band = curve.band() * 1.0e-3;
        // per point: 0 on the edge, 1 off and inside the trim, 2 off and outside
        let classify_uv = |uv: [f64; 2]| -> u8 {
            let p = arr(region.surface.subs(uv[0], uv[1]));
            if curve.project(p).gap <= band {
                0
            } else if region.uv_in_trim(uv) {
                1
            } else {
                2
            }
        };
        let mut states: Vec<u8> = points.iter().copied().map(classify_uv).collect();
        for (&a, &b) in points.iter().zip(points.iter().skip(1)) {
            states.push(classify_uv([0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]));
        }
        if super::diag::on("LOOK_BORDER_CHORD_TRACE") {
            let count = |k: u8| states.iter().filter(|s| **s == k).count();
            let changes = states
                .iter()
                .zip(states.iter().skip(1))
                .filter(|(a, b)| a != b)
                .count();
            let worst = points
                .iter()
                .map(|uv| curve.project(arr(region.surface.subs(uv[0], uv[1]))).gap)
                .fold(0.0f64, f64::max);
            let other_faces: Vec<u32> = curve.sides().iter().map(|s| s.face).collect();
            eprintln!(
                "CHORDCUTS face={face:?} edge={key:?} faces_of_edge={other_faces:?} straight={} on={} in={} out={} changes={changes} worst_gap_mm={worst:.3e} plane={:?} corners={:?} uv0={:?} uvmid={:?} uvlast={:?} pmid={:?}",
                curve.is_straight(),
                count(0),
                count(1),
                count(2),
                region.plane(),
                region.corners_uv(),
                points.first(),
                points.get(points.len() / 2),
                points.last(),
                points
                    .get(points.len() / 2)
                    .map(|uv| arr(region.surface.subs(uv[0], uv[1])))
            );
            let corner3: Vec<[f64; 3]> = region
                .corners_uv()
                .iter()
                .map(|uv| arr(region.surface.subs(uv[0], uv[1])))
                .collect();
            // winding of the chord midpoint against the face's TRUE boundary
            // (its edge curves, sampled), in the (y, z) plane
            if let Some(pm) = points
                .get(points.len() / 2)
                .map(|uv| arr(region.surface.subs(uv[0], uv[1])))
            {
                let mut ring: Vec<[f64; 2]> = Vec::new();
                for (k, forward) in region.edges() {
                    if let Some(c) = self.edge(*k) {
                        for j in 0..64 {
                            let t = j as f64 / 64.0;
                            let q = c.eval(if *forward { t } else { 1.0 - t });
                            ring.push([q[1], q[2]]);
                        }
                    }
                }
                let inside = uv_in_polygon(&ring, [pm[1], pm[2]]);
                let rim: Vec<[f64; 2]> = ring.iter().step_by(16).copied().collect();
                eprintln!(
                    "CHORDWIND face={face:?} pmid_inside_true_boundary={inside} ring_samples={rim:?}"
                );
            }
            let mid_uv = [0.5, 0.25];
            eprintln!(
                "CHORDFACE face={face:?} edges={:?} corner3={corner3:?} chart_mid={:?}",
                region.edges(),
                arr(region.surface.subs(mid_uv[0], mid_uv[1]))
            );
        }
        states.contains(&1)
    }
}

/// Shadow census (LOOK_INCIDENCE_SHADOW): builds the authority beside the
/// existing code and compares its projection with `side_param` and
/// `closest_on_edge` on on-curve and offset probes, and the face projection
/// round trip. Decides nothing. Returns one report line.
pub(super) fn shadow_census(leaves: &[LeafSolid]) -> String {
    let incidence = Incidence::build(leaves);
    let mut straight = 0usize;
    let mut probes = 0usize;
    // worst |gap_new - gap_old| over probes, and how often old was worse
    let (mut worst_side, mut worst_closest) = (0.0f64, 0.0f64);
    let (mut new_better, mut old_better) = (0usize, 0usize);
    let mut worst_on_curve = 0.0f64;
    let mut examples: Vec<String> = Vec::new();
    for curve in incidence.edge_curves() {
        if curve.straight {
            straight += 1;
        }
        let Some(side) = curve.primary_side() else {
            continue;
        };
        let span = dist(curve.lo_point, curve.hi_point).max(1.0e-3);
        for (k, t) in [0.1, 0.37, 0.5, 0.81].into_iter().enumerate() {
            let on = curve.eval(t);
            // deterministic offsets off the curve: 1e-3 and 1e-2 of the span
            for (j, offset) in [0.0, 1.0e-3, 1.0e-2].into_iter().enumerate() {
                let dir = [
                    ((k + j) % 3 == 0) as u8 as f64,
                    ((k + j) % 3 == 1) as u8 as f64,
                    ((k + j) % 3 == 2) as u8 as f64,
                ];
                let p = [
                    on[0] + offset * span * dir[0],
                    on[1] + offset * span * dir[1],
                    on[2] + offset * span * dir[2],
                ];
                probes += 1;
                let new = curve.project(p);
                if offset == 0.0 {
                    worst_on_curve = worst_on_curve.max(new.gap);
                }
                let (_, old_gap) =
                    super::float_cover::side_param(&curve.surface, side.uv_lo, side.uv_hi, p);
                let closest = super::float_trace::closest_on_edge(
                    &curve.surface,
                    side.uv_lo,
                    side.uv_hi,
                    Point3::new(p[0], p[1], p[2]),
                )
                .map(|(_, _, d)| d);
                let d_side = (new.gap - old_gap).abs();
                worst_side = worst_side.max(d_side);
                if let Some(c) = closest {
                    worst_closest = worst_closest.max((new.gap - c).abs());
                }
                if new.gap + 1.0e-9 < old_gap {
                    new_better += 1;
                }
                if old_gap + 1.0e-9 < new.gap {
                    old_better += 1;
                    if examples.len() < 4 {
                        examples.push(format!(
                            "{:?} t={t} off={offset} new={:.3e} old={:.3e}",
                            curve.key, new.gap, old_gap
                        ));
                    }
                }
            }
        }
    }
    // face round trip: interior uv points must invert to themselves, in trim
    let (mut face_probes, mut face_miss, mut trim_miss) = (0usize, 0usize, 0usize);
    let mut worst_face = 0.0f64;
    let mut planes = 0usize;
    for region in incidence.regions.values() {
        if region.plane.is_some() {
            planes += 1;
        }
        let n = region.corners_uv.len() as f64;
        let centroid = region.corners_uv.iter().fold([0.0, 0.0], |acc, uv| {
            [acc[0] + uv[0] / n, acc[1] + uv[1] / n]
        });
        for corner in &region.corners_uv {
            for w in [0.25, 0.75] {
                let uv = [
                    centroid[0] + w * (corner[0] - centroid[0]),
                    centroid[1] + w * (corner[1] - centroid[1]),
                ];
                let p = arr(region.surface.subs(uv[0], uv[1]));
                face_probes += 1;
                let projection = region.project(p, None);
                worst_face = worst_face.max(projection.gap);
                if projection.gap > band_at(p) {
                    face_miss += 1;
                }
                // a convex combination of the corners is inside a convex trim;
                // only count misses where the source uv itself is in trim
                if region.uv_in_trim(uv) && !projection.in_trim {
                    trim_miss += 1;
                }
            }
        }
    }
    let disagree = 0usize;
    format!(
        "INCIDENCE P1 edges={} straight={straight} refused_noside={} refused_e1={disagree} regions={} planes={planes} unregioned={} probes={probes} on_curve_worst={worst_on_curve:.3e} vs_side_param_worst={worst_side:.3e} vs_closest_worst={worst_closest:.3e} new_better={new_better} old_better={old_better} face_probes={face_probes} face_worst={worst_face:.3e} face_miss={face_miss} trim_miss={trim_miss} examples={examples:?}",
        incidence.curves.len(),
        incidence.refused.len() - disagree,
        incidence.regions.len(),
        incidence.unregioned.len(),
    )
}

/// The K6 uv rule (`subdivision_census`): a uv point is on the side when its
/// foot parameter is interior by 1e-9 and the foot is within 1e-9 in uv.
fn uv_rule_on_side(uv: [f64; 2], lo: [f64; 2], hi: [f64; 2]) -> bool {
    let d = [hi[0] - lo[0], hi[1] - lo[1]];
    let len2 = d[0] * d[0] + d[1] * d[1];
    if !len2.gt(&0.0) {
        return false;
    }
    let t = ((uv[0] - lo[0]) * d[0] + (uv[1] - lo[1]) * d[1]) / len2;
    if !(t > 1.0e-9 && t < 1.0 - 1.0e-9) {
        return false;
    }
    let foot = [lo[0] + t * d[0], lo[1] + t * d[1]];
    (foot[0] - uv[0]).abs() <= 1.0e-9 && (foot[1] - uv[1]).abs() <= 1.0e-9
}

/// P2 shadow, fact I6 (LOOK_INCIDENCE_SHADOW): the split list of every
/// authored edge as the authority would decide it ONCE, from the arcs as
/// built (before any cover pass): every arc point within the edge's rounding
/// band of its exact curve, interior to it, merged by model distance. It is
/// compared with what the passes left on each face of the edge (`fin`), and
/// the K6 uv rule is compared with the 3D test on the final points. Decides
/// nothing. Returns one report line.
pub(super) fn split_census(
    leaves: &[LeafSolid],
    built: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    fin: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> String {
    let incidence = Incidence::build(leaves);
    let mut misaligned = 0usize;
    // along-edge runs: [as built, final]
    let mut runs = [0usize; 2];
    type SupportListKey = (EdgeKey, Option<FaceKeyTuple>);
    let mut lists = |arcs_by_face: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
                     per_face: bool|
     -> BTreeMap<SupportListKey, SupportList> {
        let mut out: BTreeMap<SupportListKey, SupportList> = BTreeMap::new();
        for (face, arcs) in arcs_by_face {
            let Some(region) = incidence.region(*face) else {
                continue;
            };
            for (key, _) in region.edges() {
                let Some(curve) = incidence.edge(*key) else {
                    continue;
                };
                let band = curve.band();
                for arc in arcs {
                    if arc.canonical.len() != arc.points.len() {
                        misaligned += 1;
                        continue;
                    }
                    // A run of consecutive points on the edge is the arc
                    // running ALONG it (fact I2): only the run's ends split
                    // the edge; its interior points are the edge itself.
                    let on: Vec<Option<SupportPoint>> = arc
                        .canonical
                        .iter()
                        .map(|p| curve.support_of(*p, band))
                        .collect();
                    let n = on.len();
                    let mut i = 0;
                    while i < n {
                        if on.get(i).is_none_or(Option::is_none) {
                            i += 1;
                            continue;
                        }
                        let start = i;
                        while i + 1 < n && on.get(i + 1).is_some_and(Option::is_some) {
                            i += 1;
                        }
                        if i > start {
                            if let Some(slot) = runs.get_mut(usize::from(per_face)) {
                                *slot += 1;
                            }
                        }
                        let mut ends = vec![start];
                        if i > start {
                            ends.push(i);
                        }
                        for end in ends {
                            if let Some(Some(sp)) = on.get(end).cloned() {
                                if sp.t() > 0.0 && sp.t() < 1.0 {
                                    out.entry((*key, per_face.then_some(*face)))
                                        .or_default()
                                        .insert(sp, band);
                                }
                            }
                        }
                        i += 1;
                    }
                }
            }
        }
        out
    };
    let table = lists(built, false);
    let after = lists(fin, true);
    let near = |list: &SupportList, p: [f64; 3], band: f64| {
        list.points().iter().any(|q| dist(q.point(), p) <= band)
    };
    let (mut table_points, mut table_edges) = (0usize, 0usize);
    let (mut missing, mut extra_moved, mut extra_new) = (0usize, 0usize, 0usize);
    // misses on a face the passes left with no arcs (an uncut face)
    let mut missing_on_whole = 0usize;
    let mut sides_differ = 0usize;
    let mut examples: Vec<String> = Vec::new();
    let mut edges: Vec<EdgeKey> = table.keys().map(|(key, _)| *key).collect();
    edges.extend(after.keys().map(|(key, _)| *key));
    edges.sort();
    edges.dedup();
    let empty = SupportList::default();
    for key in edges {
        let Some(curve) = incidence.edge(key) else {
            continue;
        };
        let band = curve.band();
        let authority = table.get(&(key, None)).unwrap_or(&empty);
        if !authority.points().is_empty() {
            table_edges += 1;
            table_points += authority.points().len();
        }
        let mut counts = Vec::new();
        for side in curve.sides() {
            let face = (key.leaf, side.face);
            let have = after.get(&(key, Some(face))).unwrap_or(&empty);
            counts.push(have.points().len());
            for q in authority.points() {
                if !near(have, q.point(), band) {
                    missing += 1;
                    let arcs = fin.get(&face).map_or(0, Vec::len);
                    if arcs == 0 {
                        missing_on_whole += 1;
                    }
                    if examples.len() < 6 {
                        examples.push(format!(
                            "missing {key:?} on {face:?} t={:.6} face_arcs={arcs}",
                            q.t()
                        ));
                    }
                }
            }
            for q in have.points() {
                if near(authority, q.point(), band) {
                    continue;
                }
                if near(authority, q.point(), 1.0e3 * band) {
                    extra_moved += 1;
                } else {
                    extra_new += 1;
                    if examples.len() < 6 {
                        examples.push(format!("extra {key:?} on {face:?} t={:.6}", q.t()));
                    }
                }
            }
        }
        if counts
            .iter()
            .zip(counts.iter().skip(1))
            .any(|(a, b)| a != b)
        {
            sides_differ += 1;
        }
    }
    // the K6 uv rule against the 3D test, on the final points
    let (mut uv_only, mut d3_only, mut both) = (0usize, 0usize, 0usize);
    // d3_only points by their uv distance to the side: <=1e-8, <=1e-6,
    // <=1e-4, <=1e-2, more
    let mut d3_only_uv_gap = [0usize; 5];
    for (face, arcs) in fin {
        let Some(region) = incidence.region(*face) else {
            continue;
        };
        for (key, _) in region.edges() {
            let Some(curve) = incidence.edge(*key) else {
                continue;
            };
            let Some(side) = curve.sides().iter().find(|s| s.face == face.1) else {
                continue;
            };
            let band = curve.band();
            for arc in arcs {
                if arc.canonical.len() != arc.points.len() {
                    continue;
                }
                for (uv, p) in arc.points.iter().zip(&arc.canonical) {
                    let uv_on = uv_rule_on_side(*uv, side.uv_lo, side.uv_hi);
                    let d3_on = curve
                        .support_of(*p, band)
                        .is_some_and(|sp| sp.t() > 0.0 && sp.t() < 1.0);
                    match (uv_on, d3_on) {
                        (true, true) => both += 1,
                        (true, false) => uv_only += 1,
                        (false, true) => {
                            d3_only += 1;
                            let gap = super::float_cover::point_segment_gap_uv(
                                *uv, side.uv_lo, side.uv_hi,
                            );
                            let bucket = [1.0e-8, 1.0e-6, 1.0e-4, 1.0e-2]
                                .iter()
                                .position(|limit| gap <= *limit)
                                .unwrap_or(4);
                            if let Some(slot) = d3_only_uv_gap.get_mut(bucket) {
                                *slot += 1;
                            }
                        }
                        (false, false) => {}
                    }
                }
            }
        }
    }
    format!(
        "INCIDENCE P2-I6 table_edges={table_edges} table_points={table_points} missing={missing} missing_on_whole={missing_on_whole} extra_moved={extra_moved} extra_new={extra_new} sides_differ={sides_differ} final_on_both={both} uv_only={uv_only} d3_only={d3_only} d3_only_uvgap={} misaligned={misaligned} runs_built={} runs_final={} examples={examples:?}",
        d3_only_uv_gap
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("/"),
        runs[0],
        runs[1],
    )
}

/// The producer of one arc copy, from its origin ordinal (for attribution).
fn producer_of(arc: &super::float_cover::FaceArc) -> usize {
    match arc.origin.map(|(ordinal, _)| ordinal as u64) {
        None => 5,
        Some(o) if o < 0x00c0_0000 => 0, // trace arc / edge chord
        Some(o) if o < 0x00c8_0000 => 1, // coplanar imprint
        Some(o) if o < 0x00d0_0000 => 2, // imprint bow
        Some(o) if o < 0x00f0_0000 => 3, // spikes, point splits
        Some(_) => 4,                    // other serial producers
    }
}

/// Producer names, aligned with [`producer_of`].
const PRODUCER_NAMES: [&str; 6] = ["trace", "imprint", "bow", "spike", "other", "unowned"];

/// P2 shadow, fact I6 over EVERY copy of an authored edge (LOOK_INCIDENCE_SHADOW):
/// [`split_census`] reads E's own faces only; a stretch of E also lies on
/// another leaf's face wherever the leaves touch along it (an imprint chord,
/// an edge chord, a coincident rim), and that copy must carry the same split
/// points. One list per E: every arc point on E, on any face (runs along E
/// and single crossings). A copy is E's own face (span 0..1) or a run of
/// consecutive arc points on E on any face (its t span). A list point inside
/// a copy's span that the copy does not carry is a missing split: the R6
/// shape of gridshell capcut_bare and hypercar brakes (2026-11-23). Decides
/// nothing.
pub(super) fn edge_copy_census(
    incidence: &Incidence,
    leaves: &[LeafSolid],
    fin: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> String {
    let found = EdgeCopies::collect(incidence, leaves, fin);
    let mut edges_with_foreign = 0usize;
    let (mut foreign_copies, mut own_copies) = (0usize, 0usize);
    let (mut missing_foreign, mut missing_own) = (0usize, 0usize);
    let mut missing_by_producer = [0usize; 7];
    let mut conflicts = 0usize;
    let mut missing_kind = [0usize; 5];
    let mut examples: Vec<String> = Vec::new();
    for (index, list) in &found.copies {
        if !list.iter().any(|c| c.producer != OWN) {
            // only E's own faces carry it: split_census covers that
            continue;
        }
        edges_with_foreign += 1;
        let Some(&curve) = found.curves.get(*index) else {
            continue;
        };
        let (merged, conflicted) = found.merged(*index);
        conflicts += conflicted;
        for copy in list {
            if copy.producer == OWN {
                own_copies += 1;
            } else {
                foreign_copies += 1;
            }
            for (t, _, id) in found.missing(curve, &merged, copy) {
                if copy.producer == OWN {
                    missing_own += 1;
                } else {
                    missing_foreign += 1;
                }
                if let Some(slot) = missing_by_producer.get_mut(copy.producer) {
                    *slot += 1;
                }
                if let Some(slot) = missing_kind.get_mut(super::identity_census::id_kind(id)) {
                    *slot += 1;
                }
                if examples.len() < 8 {
                    examples.push(format!(
                        "{:?} on {:?} by {} t={t:.6} id={id:#x} span=[{:.4},{:.4}]",
                        curve.key,
                        copy.face,
                        if copy.producer == OWN {
                            "own"
                        } else {
                            PRODUCER_NAMES
                                .get(copy.producer)
                                .copied()
                                .unwrap_or("other")
                        },
                        copy.span.0,
                        copy.span.1
                    ));
                }
            }
        }
    }
    format!(
        "INCIDENCE P2-COPIES edges_with_foreign_copies={edges_with_foreign} foreign_copies={foreign_copies} own_copies={own_copies} missing_foreign={missing_foreign} missing_own={missing_own} conflicts={conflicts} missing_kind[seed,arc,spike,triple,other]={missing_kind:?} missing_by[trace,imprint,bow,spike,other,unowned,own]={missing_by_producer:?} examples={examples:?}"
    )
}

/// The merged point an edge-list point resolves against, from the merged
/// points within its band (`candidates`, in merge order). The same name
/// anywhere in the band is the point itself; otherwise the first candidate
/// the exact test merges with; otherwise the first candidate, which the
/// caller keeps as a second point of the edge.
fn band_match(
    merged: &[EdgePoint],
    candidates: &[usize],
    point: EdgePoint,
    merges: &impl Fn(f64) -> bool,
) -> Option<EdgePoint> {
    if candidates
        .iter()
        .any(|&i| merged.get(i).is_some_and(|m| m.id == point.id))
    {
        return Some(point);
    }
    candidates
        .iter()
        .filter_map(|&i| merged.get(i).copied())
        .find(|q| merges(dist(q.point, point.point)))
        .or_else(|| candidates.first().and_then(|&i| merged.get(i).copied()))
}

/// The box of a curve's ordered samples, padded by `pad` plus the largest
/// step between consecutive samples.
fn sample_box(samples: &[[f64; 3]], pad: f64) -> ([f64; 3], [f64; 3]) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for &p in samples {
        aabb_expand(&mut lo, &mut hi, p);
    }
    let step = samples
        .iter()
        .copied()
        .zip(samples.iter().copied().skip(1))
        .map(|(a, b)| dist(a, b))
        .fold(0.0_f64, f64::max);
    let pad = pad + step;
    (
        [lo[0] - pad, lo[1] - pad, lo[2] - pad],
        [hi[0] + pad, hi[1] + pad, hi[2] + pad],
    )
}

/// A spatial index of every built edge curve: cells of 1/64 of the model
/// extent, each edge in every cell its padded sample box touches. Indices
/// refer directly into `Incidence::curves`.
#[derive(Debug)]
pub(super) struct CurveGrid {
    cell: f64,
    cells: rustc_hash::FxHashMap<[i64; 3], Vec<usize>>,
    boxes: Vec<([f64; 3], [f64; 3])>,
    lo: [f64; 3],
    hi: [f64; 3],
    /// Curves whose box spans too many cells (or is not finite): tested on
    /// every query, so no curve is missing from any candidate list.
    always: Vec<usize>,
}

impl CurveGrid {
    fn new(curves: &[EdgeCurve], leaves: &[LeafSolid]) -> Self {
        let extent = super::support_audit::model_extent(leaves);
        let cell = (extent / 64.0).max(1.0e-3);
        let n = curves.len();
        let mut grid = CurveGrid {
            cell,
            cells: rustc_hash::FxHashMap::with_capacity_and_hasher(n * 2, Default::default()),
            boxes: Vec::with_capacity(n),
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
            always: Vec::new(),
        };
        for (index, curve) in curves.iter().enumerate() {
            let bounds = curve.bounds();
            grid.boxes.push(bounds);
            for ((glo, ghi), (&blo, &bhi)) in grid
                .lo
                .iter_mut()
                .zip(grid.hi.iter_mut())
                .zip(bounds.0.iter().zip(bounds.1.iter()))
            {
                *glo = glo.min(blo);
                *ghi = ghi.max(bhi);
            }
            let finite = bounds
                .0
                .iter()
                .zip(bounds.1.iter())
                .all(|(&lo, &hi)| lo.is_finite() && hi.is_finite() && lo <= hi);
            let (Some(a), Some(b)) = (grid.key(bounds.0), grid.key(bounds.1)) else {
                grid.always.push(index);
                continue;
            };
            let count = (b[0].saturating_sub(a[0]).saturating_add(1))
                .saturating_mul(b[1].saturating_sub(a[1]).saturating_add(1))
                .saturating_mul(b[2].saturating_sub(a[2]).saturating_add(1));
            if !finite
                || a.iter().zip(b.iter()).any(|(&ak, &bk)| ak > bk)
                || !(1..=4096).contains(&count)
            {
                grid.always.push(index);
                continue;
            }
            for x in a[0]..=b[0] {
                for y in a[1]..=b[1] {
                    for z in a[2]..=b[2] {
                        grid.cells.entry([x, y, z]).or_default().push(index);
                    }
                }
            }
        }
        grid
    }

    #[inline]
    fn overlaps(&self, lo: [f64; 3], hi: [f64; 3]) -> bool {
        aabb_overlaps((lo, hi), (self.lo, self.hi))
    }

    /// Every curve that may pass near `p`: those binned in `p`'s cell and
    /// those too large to bin.
    fn candidates(&self, p: [f64; 3]) -> impl Iterator<Item = usize> + '_ {
        self.key(p)
            .and_then(|key| self.cells.get(&key))
            .into_iter()
            .flatten()
            .chain(self.always.iter())
            .copied()
    }

    fn key(&self, p: [f64; 3]) -> Option<[i64; 3]> {
        const MAX_GRID_COORD: f64 = 4.5e18;
        let bin = |v: f64| -> Option<i64> {
            let scaled = (v / self.cell).floor();
            (scaled.is_finite() && scaled.abs() <= MAX_GRID_COORD).then_some(scaled as i64)
        };
        Some([bin(p[0])?, bin(p[1])?, bin(p[2])?])
    }

    /// Every edge `p` lies on (within the edge's band), with its parameter.
    pub(super) fn on_edges(&self, curves: &[EdgeCurve], p: [f64; 3]) -> Vec<(usize, f64)> {
        self.on_edges_hinted(curves, p, &[])
    }

    /// Like [`Self::on_edges`], warm-starting Newton on any curve whose index
    /// appears in `hints` (e.g. hits from the preceding point of an arc).
    pub(super) fn on_edges_hinted(
        &self,
        curves: &[EdgeCurve],
        p: [f64; 3],
        hints: &[(usize, f64)],
    ) -> Vec<(usize, f64)> {
        let mut found = Vec::new();
        for index in self.candidates(p) {
            let Some(&(lo, hi)) = self.boxes.get(index) else {
                continue;
            };
            if !aabb_contains(p, lo, hi) {
                continue;
            }
            let Some(curve) = curves.get(index) else {
                continue;
            };
            let hint_t = hints.iter().find(|&&(i, _)| i == index).map(|&(_, t)| t);
            let projection = curve.project_hinted(p, hint_t);
            if projection.gap <= curve.band() {
                found.push((index, projection.t));
            }
        }
        found
    }

    /// Whether `p` lies strictly inside any interacting foreign leaf's edge
    /// (within the edge's exact band and farther than `band` from both ends),
    /// without allocating a hit vector or projecting onto non-interacting/own
    /// edges.
    pub(super) fn on_foreign_edge_interior(
        &self,
        curves: &[EdgeCurve],
        p: [f64; 3],
        own_leaf: usize,
    ) -> bool {
        for index in self.candidates(p) {
            let Some(curve) = curves.get(index) else {
                continue;
            };
            if curve.key.leaf == own_leaf
                || !super::interact::leaves_interact(curve.key.leaf, own_leaf)
            {
                continue;
            }
            let Some(&(lo, hi)) = self.boxes.get(index) else {
                continue;
            };
            if !aabb_contains(p, lo, hi) {
                continue;
            }
            let band = curve.band();
            if dist(p, curve.lo_point) <= band || dist(p, curve.hi_point) <= band {
                continue;
            }
            if curve.project(p).gap <= curve.exact() {
                return true;
            }
        }
        false
    }
}

/// The authored vertices that lie on ANOTHER leaf's boundary: strictly
/// inside one of its edges (within the edge's exact band, farther than `band`
/// from both of its ends: the rule [`EdgeLists::build`] names a foreign
/// vertex by), or on one of its faces (membership's true surface and trim,
/// within the exact band: a trace seed there is this vertex). Such a
/// vertex is a two-leaf incidence, so its class id must be shared
/// (`identity_table::authored_vertex_classes` promotes it); a singleton id
/// `(leaf << 32) | v` is admitted on its own leaf's faces only (R3 I-ID).
pub(super) fn vertices_on_other_leaves(
    leaves: &[LeafSolid],
) -> std::collections::BTreeSet<(usize, usize)> {
    super::witness::event("ran", "vertices_on_other_leaves"); // @witness(ran.vertices_on_other_leaves)
    let clock = std::time::Instant::now();
    let timing = super::diag::on("LOOK_TABLE_TIMING");
    let lap = |what: &str| {
        if timing {
            eprintln!(
                "PROMOTETIME {what} {:.1} ms",
                clock.elapsed().as_secs_f64() * 1e3
            );
        }
    };
    let incidence = Incidence::cached(leaves);
    lap("incidence");
    let grid = incidence.curve_grid(leaves);
    lap("grid");
    let surfaces = super::membership::surface_index(leaves);
    lap("surface_index");
    let roi_mask = super::roi::current();
    let mut found = std::collections::BTreeSet::new();
    for (leaf, solid) in leaves.iter().enumerate() {
        if leaf % 16 == 0 {
            lap(&format!("leaf {leaf}"));
        }
        for (vertex, &point) in solid.boundary().vertices().iter().enumerate() {
            let band = band_at(point);
            if roi_mask.as_ref().is_some_and(|m| {
                m.point_outside_kept(
                    point,
                    band + InputUncertainty::from_tau_in(1.0e-4).capped_by_feature(1.0e-4, 1.0e-4), // H-3: feature-capped ROI pad
                )
            }) {
                continue;
            }
            let inside_foreign = grid.on_foreign_edge_interior(&incidence.curves, point, leaf);
            if inside_foreign || surfaces.on_other_surface(point, leaf, exact_at(&[point])) {
                found.insert((leaf, vertex));
            }
        }
    }
    found
}

/// The largest distance (mm) between a curved edge and the chord between two
/// consecutive table samples. The tracer's own steps allow ~0.03 mm (0.5 mm
/// steps, 0.5 rad turns); the table is finer and, unlike the trace, the same
/// on every copy of the edge.
pub(super) const SAMPLE_SAG: f64 = 1.0e-3;

/// Cost counters of the edge-sample phase (diagnostic only; printed under
/// `LOOK_TABLE_TIMING`): nanoseconds per sub-phase and inversion counts.
pub(super) mod sample_cost {
    use std::sync::atomic::{AtomicU64, Ordering};
    pub(crate) static CHART_NS: AtomicU64 = AtomicU64::new(0);
    /// Points projected by `run_hints` on edges that passed the probe test.
    pub(crate) static HINT_PROJECTIONS: AtomicU64 = AtomicU64::new(0);
    pub(crate) static HINTED_RUNS_NS: AtomicU64 = AtomicU64::new(0);
    pub(crate) static SCANNED_RUNS_NS: AtomicU64 = AtomicU64::new(0);
    pub(crate) static SPLIT_NS: AtomicU64 = AtomicU64::new(0);
    pub(crate) static HOSTS: AtomicU64 = AtomicU64::new(0);
    pub(crate) static HOSTS_SKIPPED: AtomicU64 = AtomicU64::new(0);
    pub(crate) static SCANNED_HOSTS: AtomicU64 = AtomicU64::new(0);
    pub(crate) static UV_CALLS: AtomicU64 = AtomicU64::new(0);
    pub(crate) static UV_CACHED: AtomicU64 = AtomicU64::new(0);
    pub(crate) static UV_BOXED_OUT: AtomicU64 = AtomicU64::new(0);
    pub(crate) static UV_HINT_OK: AtomicU64 = AtomicU64::new(0);
    pub(crate) static UV_FALLBACK: AtomicU64 = AtomicU64::new(0);
    pub(crate) static UV_NONE: AtomicU64 = AtomicU64::new(0);
    pub(crate) fn add(counter: &AtomicU64, n: u64) {
        counter.fetch_add(n, Ordering::Relaxed);
    }
    pub(crate) fn take(counter: &AtomicU64) -> u64 {
        counter.swap(0, Ordering::Relaxed)
    }
}

/// The first arc ordinal of table samples: `shared_arc_identity(base +
/// edge ordinal, k)`. Below the spike ordinals (0x00d0_0000), above the bow
/// points (0x00c8_0000), so id kind reads "arc".
pub(super) const SAMPLE_ORDINAL_BASE: u64 = 0x00cc_0000;

/// The sample parameters of an edge, strictly inside (0, 1), by bisection
/// until, on every interval, (1) the edge is within [`SAMPLE_SAG`] of its
/// chord (midpoint and quarter points: an S has a straight midpoint) and
/// (2) on every host face the edge's run lies on, the host chart's image of
/// the uv midpoint is within [`SAMPLE_SAG`] of the edge (a straight edge on a
/// curved-sided cap chart bows: gridshell capcut_flat_bare 0.125 mm). One
/// set per edge, the union over its hosts: every copy reads the same points.
fn edge_samples(
    curve: &EdgeCurve,
    hosts: &[&FaceRegion],
    hints: &[&[(f64, [f64; 2])]],
) -> Vec<f64> {
    struct Ctx<'c> {
        curve: &'c EdgeCurve,
        hosts: &'c [&'c FaceRegion],
        uv: std::collections::HashMap<(usize, u64), Option<[f64; 2]>>,
        /// per host, the parameter runs `[c, d]` where the edge lies on it
        runs: Vec<Vec<(f64, f64)>>,
        /// per host, its control-point box padded by the band: a point
        /// outside it is off the host without an inversion (an off-host
        /// inversion never verifies and runs every fallback of `invert`)
        boxes: Vec<([f64; 3], [f64; 3])>,
        /// per host, the trace's (edge parameter, host uv) along the run
        hints: Vec<Vec<(f64, [f64; 2])>>,
    }
    impl Ctx<'_> {
        /// The host uv of the trace point nearest `t` along the edge.
        fn nearest_hint(&self, host: usize, t: f64) -> Option<[f64; 2]> {
            let h = self.hints.get(host)?;
            if h.is_empty() {
                return None;
            }
            let i = h.partition_point(|(s, _)| *s < t);
            let pick = match (i.checked_sub(1).and_then(|idx| h.get(idx)), h.get(i)) {
                (Some(a), Some(b)) => {
                    if (t - a.0).abs() <= (b.0 - t).abs() {
                        *a
                    } else {
                        *b
                    }
                }
                (Some(a), None) => *a,
                (None, Some(b)) => *b,
                (None, None) => return None,
            };
            Some(pick.1)
        }
        /// The runs the trace already established: its points' parameter
        /// coverage, split where consecutive points are farther apart than
        /// the scan grid, each end confirmed by one hinted inversion. None
        /// without hints (a coplanar guest edge: the scan decides).
        fn hinted_runs(&mut self, host: usize) -> Option<Vec<(f64, f64)>> {
            let h = self.hints.get(host)?;
            if h.len() < 2 {
                return None;
            }
            let ts: Vec<f64> = h.iter().map(|(t, _)| *t).collect();
            let mut runs = Vec::new();
            let mut start = *ts.first()?;
            for (&t0, &t1) in ts.iter().zip(ts.iter().skip(1)) {
                if t1 - t0 > 1.0 / 64.0 {
                    runs.push((start, t0));
                    start = t1;
                }
            }
            runs.push((start, *ts.last()?));
            let runs: Vec<(f64, f64)> = runs
                .into_iter()
                .filter(|&(c, d)| {
                    dist(self.curve.eval(c), self.curve.eval(d)) > self.curve.band()
                        && self.host_uv(host, c).is_some()
                        && self.host_uv(host, d).is_some()
                })
                .collect();
            Some(runs)
        }
        fn host_uv(&mut self, host: usize, t: f64) -> Option<[f64; 2]> {
            let hint = self.nearest_hint(host, t);
            self.host_uv_from(host, t, hint)
        }
        /// `host_uv` with a starting guess (a neighbouring parameter's uv).
        fn host_uv_from(
            &mut self,
            host: usize,
            t: f64,
            hint: Option<[f64; 2]>,
        ) -> Option<[f64; 2]> {
            let key = (host, t.to_bits());
            sample_cost::add(&sample_cost::UV_CALLS, 1);
            if let Some(uv) = self.uv.get(&key) {
                sample_cost::add(&sample_cost::UV_CACHED, 1);
                return *uv;
            }
            let p = self.curve.eval(t);
            let &(lo, hi) = self.boxes.get(host)?;
            if !aabb_contains(p, lo, hi) {
                sample_cost::add(&sample_cost::UV_BOXED_OUT, 1);
                self.uv.insert(key, None);
                return None;
            }
            use truck_geometry::prelude::SearchNearestParameter;
            let host_region = self.hosts.get(host)?;
            let surface = host_region.surface();
            let band = self.curve.band();
            // O(1) plane-distance rejection for any planar host face before
            // attempting Newton or building a 17x17 chart.
            if let Some((orig, norm, _)) = surface.plane() {
                let d = (p[0] - orig[0]) * norm[0]
                    + (p[1] - orig[1]) * norm[1]
                    + (p[2] - orig[2]) * norm[2];
                if d.abs() > band {
                    sample_cost::add(&sample_cost::UV_BOXED_OUT, 1);
                    self.uv.insert(key, None);
                    return None;
                }
            }
            let target = Point3::new(p[0], p[1], p[2]);
            let accept = |uv: Option<(f64, f64)>| {
                uv.filter(|&(u, v)| {
                    (-1.0e-9..=1.0 + 1.0e-9).contains(&u)
                        && (-1.0e-9..=1.0 + 1.0e-9).contains(&v)
                        && dist(arr(surface.subs(u, v)), p) <= band
                })
                .map(|(u, v)| [u, v])
            };
            // Closed-form exact O(1) projection for affine-planar hosts: never
            // build or scan a 17x17 fallback chart.
            if surface.is_planar_fast() {
                let uv = accept(surface.search_nearest_parameter(target, None, 1));
                if uv.is_some() {
                    sample_cost::add(&sample_cost::UV_HINT_OK, 1);
                } else {
                    sample_cost::add(&sample_cost::UV_NONE, 1);
                }
                self.uv.insert(key, uv);
                return uv;
            }
            let hinted = hint.and_then(|h| {
                accept(surface.search_nearest_parameter(target, Some((h[0], h[1])), 30))
            });
            let uv = if hinted.is_some() {
                sample_cost::add(&sample_cost::UV_HINT_OK, 1);
                hinted
            } else {
                sample_cost::add(&sample_cost::UV_FALLBACK, 1);
                let cache = host_region.chart_cache();
                let single_span = surface.is_single_span_fast();
                let mut best_uv = None;
                let mut best_d2 = f64::INFINITY;
                let mut hit_mask: u16 = 0;
                for (idx, &(slo, shi)) in cache.sub_boxes.iter().enumerate() {
                    if (slo[0] - band..=shi[0] + band).contains(&p[0])
                        && (slo[1] - band..=shi[1] + band).contains(&p[1])
                        && (slo[2] - band..=shi[2] + band).contains(&p[2])
                    {
                        hit_mask |= 1u16 << idx;
                    }
                }
                if hit_mask == 0 {
                    sample_cost::add(&sample_cost::UV_NONE, 1);
                    self.uv.insert(key, None);
                    return None;
                }
                const STRIDE: usize = 17;
                for bi in 0..4 {
                    for bj in 0..4 {
                        if (hit_mask & (1u16 << (bi * 4 + bj))) == 0 {
                            continue;
                        }
                        for i in (bi * 4)..=(bi * 4 + 4) {
                            let row = i * STRIDE;
                            for j in (bj * 4)..=(bj * 4 + 4) {
                                let Some(&(uv_sample, q)) = cache.samples.get(row + j) else {
                                    continue;
                                };
                                let dx = q[0] - p[0];
                                let dy = q[1] - p[1];
                                let dz = q[2] - p[2];
                                let d2 = dx * dx + dy * dy + dz * dz;
                                if d2 < best_d2 {
                                    best_d2 = d2;
                                    best_uv = Some(uv_sample);
                                }
                            }
                        }
                    }
                }
                let cutoff = 1.5 * cache.max_radius + band + 1.0e-6;
                if single_span && best_d2 > cutoff * cutoff {
                    None
                } else {
                    best_uv.and_then(|h| {
                        accept(surface.search_nearest_parameter(target, Some((h[0], h[1])), 30))
                    })
                }
            };
            if uv.is_none() {
                sample_cost::add(&sample_cost::UV_NONE, 1);
            }
            self.uv.insert(key, uv);
            uv
        }
        /// Where the edge lies on `host`, found once: on/off at 65 grid
        /// points, each change of state bisected to the boundary (a host can
        /// cover a small part of a long edge: gridshell capcut_bare 1:6/1:8).
        fn find_runs(&mut self, host: usize) -> Vec<(f64, f64)> {
            let Some(host_region) = self.hosts.get(host) else {
                return Vec::new();
            };
            // Fast path for a straight edge against a planar host: intersect
            // the linear signed plane distance against [-band, +band] in O(1).
            if self.curve.is_straight() {
                let surface = host_region.surface();
                if let Some((orig, norm, _)) = surface.plane() {
                    let band = self.curve.band();
                    let a = self.curve.lo_point;
                    let b = self.curve.hi_point;
                    let da = (a[0] - orig[0]) * norm[0]
                        + (a[1] - orig[1]) * norm[1]
                        + (a[2] - orig[2]) * norm[2];
                    let db = (b[0] - orig[0]) * norm[0]
                        + (b[1] - orig[1]) * norm[1]
                        + (b[2] - orig[2]) * norm[2];
                    let dd = db - da;
                    let (mut t_lo, mut t_hi) = (0.0f64, 1.0f64);
                    if dd.abs() <= 1.0e-30 {
                        if da.abs() > band {
                            return Vec::new();
                        }
                    } else {
                        let s0 = (-band - da) / dd;
                        let s1 = (band - da) / dd;
                        t_lo = t_lo.max(s0.min(s1));
                        t_hi = t_hi.min(s0.max(s1));
                        if t_lo > t_hi {
                            return Vec::new();
                        }
                    }
                    if dist(self.curve.eval(t_lo), self.curve.eval(t_hi)) <= band {
                        return Vec::new();
                    }
                    // On an affine-planar host, u(t) and v(t) are linear in t:
                    // clip [t_lo, t_hi] against the padded UV box [0, 1]^2 in
                    // O(1) via Liang-Barsky.
                    if surface.is_planar_fast() {
                        use truck_geometry::prelude::SearchNearestParameter;
                        let pa = self.curve.eval(t_lo);
                        let pb = self.curve.eval(t_hi);
                        if let (Some((u0, v0)), Some((u1, v1))) = (
                            surface.search_nearest_parameter(
                                Point3::new(pa[0], pa[1], pa[2]),
                                None,
                                1,
                            ),
                            surface.search_nearest_parameter(
                                Point3::new(pb[0], pb[1], pb[2]),
                                None,
                                1,
                            ),
                        ) {
                            let clip1d =
                                |x0: f64, x1: f64, lo_b: f64, hi_b: f64, s_lo: f64, s_hi: f64| {
                                    let dx = x1 - x0;
                                    if dx.abs() <= 1.0e-30 {
                                        if x0 < lo_b || x0 > hi_b {
                                            return None;
                                        }
                                        return Some((s_lo, s_hi));
                                    }
                                    let a = (lo_b - x0) / dx;
                                    let b = (hi_b - x0) / dx;
                                    let n_lo = s_lo.max(a.min(b));
                                    let n_hi = s_hi.min(a.max(b));
                                    (n_lo <= n_hi).then_some((n_lo, n_hi))
                                };
                            let eps = 1.0e-9;
                            let clipped = clip1d(u0, u1, -eps, 1.0 + eps, 0.0, 1.0)
                                .and_then(|(s0, s1)| clip1d(v0, v1, -eps, 1.0 + eps, s0, s1));
                            let Some((s0, s1)) = clipped else {
                                return Vec::new();
                            };
                            let c = t_lo + s0 * (t_hi - t_lo);
                            let d = t_lo + s1 * (t_hi - t_lo);
                            if dist(self.curve.eval(c), self.curve.eval(d)) <= band {
                                return Vec::new();
                            }
                            if self.host_uv_from(host, c, None).is_some()
                                && self.host_uv_from(host, d, None).is_some()
                            {
                                return vec![(c, d)];
                            }
                        }
                    }
                }
            }
            const GRID: usize = 64;
            // For a straight edge against a non-planar single-span host, clip
            // [0, 1] against the 4x4 sub-patch 3D AABBs (Kay-Kajiya slab test):
            // if the segment misses every sub-box, there is no run; otherwise
            // only grid points within the clipped [t_lo, t_hi] need evaluation.
            let mut clip_range: Option<(f64, f64)> = None;
            if self.curve.is_straight() {
                let Some(host_region) = self.hosts.get(host) else {
                    return Vec::new();
                };
                let surface = host_region.surface();
                if surface.plane().is_none() {
                    let cache = host_region.chart_cache();
                    let band = self.curve.band();
                    let a = self.curve.lo_point;
                    let b = self.curve.hi_point;
                    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let mut min_t = f64::INFINITY;
                    let mut max_t = f64::NEG_INFINITY;
                    for &(slo, shi) in &cache.sub_boxes {
                        let mut t0 = 0.0f64;
                        let mut t1 = 1.0f64;
                        let mut hit = true;
                        for (((&sl, &sh), &dk), &ak) in
                            slo.iter().zip(shi.iter()).zip(d.iter()).zip(a.iter())
                        {
                            let lo = sl - band;
                            let hi = sh + band;
                            if dk.abs() <= ZERO_AXIS_DIR_TOL {
                                if ak < lo || ak > hi {
                                    hit = false;
                                    break;
                                }
                            } else {
                                let inv = 1.0 / dk;
                                let s0 = (lo - ak) * inv;
                                let s1 = (hi - ak) * inv;
                                t0 = t0.max(s0.min(s1));
                                t1 = t1.min(s0.max(s1));
                                if t0 > t1 {
                                    hit = false;
                                    break;
                                }
                            }
                        }
                        if hit {
                            min_t = min_t.min(t0);
                            max_t = max_t.max(t1);
                        }
                    }
                    if min_t > max_t {
                        return Vec::new();
                    }
                    clip_range = Some((min_t - 1.0e-12, max_t + 1.0e-12));
                }
            }
            let mut hint = None;
            let on: Vec<bool> = (0..=GRID)
                .map(|k| {
                    let tk = k as f64 / GRID as f64;
                    if let Some((clo, chi)) = clip_range {
                        if tk < clo || tk > chi {
                            return false;
                        }
                    }
                    let uv = self.host_uv_from(host, tk, hint);
                    if uv.is_some() {
                        hint = uv;
                    }
                    uv.is_some()
                })
                .collect();
            let boundary = |this: &mut Self, mut inside: f64, mut outside: f64| {
                for _ in 0..20 {
                    let m = 0.5 * (inside + outside);
                    let near = this.uv.get(&(host, inside.to_bits())).copied().flatten();
                    if this.host_uv_from(host, m, near).is_some() {
                        inside = m;
                    } else {
                        outside = m;
                    }
                }
                inside
            };
            let mut runs = Vec::new();
            let mut k = 0;
            while k <= GRID {
                if !on.get(k).copied().unwrap_or(false) {
                    k += 1;
                    continue;
                }
                let start = k;
                while k < GRID && on.get(k + 1).copied().unwrap_or(false) {
                    k += 1;
                }
                let t = |i: usize| i as f64 / GRID as f64;
                let c = if start == 0 {
                    0.0
                } else {
                    boundary(self, t(start), t(start - 1))
                };
                let d = if k == GRID {
                    1.0
                } else {
                    boundary(self, t(k), t(k + 1))
                };
                // a run no longer than the band is a contact point (an edge
                // end touching the host), not a run: there is no chord to bow
                // (drivetrain m010: edge 0:0-3 touches 1:40 at its chart pole)
                if dist(self.curve.eval(c), self.curve.eval(d)) > self.curve.band() {
                    runs.push((c, d));
                }
                k += 1;
            }
            runs
        }
        fn bad(&mut self, a: f64, b: f64) -> bool {
            let sag_tol = SAMPLE_SAG.max(2.0 * self.curve.band());
            if !self.curve.is_straight() {
                let (pa, pb) = (self.curve.eval(a), self.curve.eval(b));
                let lerp = |f: f64| {
                    [
                        pa[0] + f * (pb[0] - pa[0]),
                        pa[1] + f * (pb[1] - pa[1]),
                        pa[2] + f * (pb[2] - pa[2]),
                    ]
                };
                let m = 0.5 * (a + b);
                let sag = dist(self.curve.eval(m), lerp(0.5))
                    .max(dist(self.curve.eval(0.5 * (a + m)), lerp(0.25)))
                    .max(dist(self.curve.eval(0.5 * (m + b)), lerp(0.75)));
                if sag > sag_tol {
                    return true;
                }
            }
            // each host's chart along the part of [a, b] that lies on it
            for host in 0..self.hosts.len() {
                let (Some(host_runs), Some(host_region)) =
                    (self.runs.get(host), self.hosts.get(host))
                else {
                    continue;
                };
                let overlaps: Vec<(f64, f64)> = host_runs
                    .iter()
                    .map(|&(c, d)| (c.max(a), d.min(b)))
                    .filter(|(c, d)| d > c)
                    .collect();
                for (c, d) in overlaps {
                    let (Some(uc), Some(ud)) = (self.host_uv(host, c), self.host_uv(host, d))
                    else {
                        continue;
                    };
                    // both ends at one chart point (a degenerate side or pole
                    // of the chart): the host's copy of this piece is a point
                    if (uc[0] - ud[0]).abs() <= 1.0e-12 && (uc[1] - ud[1]).abs() <= 1.0e-12 {
                        continue;
                    }
                    let image = arr(host_region
                        .surface()
                        .subs(0.5 * (uc[0] + ud[0]), 0.5 * (uc[1] + ud[1])));
                    if dist(image, self.curve.eval(0.5 * (c + d))) > sag_tol {
                        if d - c < 1.0e-4 && super::diag::on("LOOK_SAMPLE_TRACE") {
                            eprintln!(
                                "SAMPLECAP edge={:?} host={:?} c={c:.6} d={d:.6} uc={uc:?} ud={ud:?} miss={:.3e} runs={:?}",
                                self.curve.key,
                                host_region.face(),
                                dist(image, self.curve.eval(0.5 * (c + d))),
                                self.runs.get(host).map(Vec::as_slice).unwrap_or(&[])
                            );
                        }
                        return true;
                    }
                }
            }
            false
        }
        fn split(&mut self, a: f64, b: f64, depth: u32, out: &mut Vec<f64>) {
            if !self.bad(a, b) {
                return;
            }
            if depth == 0 {
                // still bad at the cap: an edge whose test never passes
                super::witness::event_by("incidence", "sample_cap", 1); // @witness(incidence.sample_cap)
                return;
            }
            let m = 0.5 * (a + b);
            self.split(a, m, depth - 1, out);
            out.push(m);
            self.split(m, b, depth - 1, out);
        }
    }
    let chart_clock = std::time::Instant::now();
    let pad = curve.band();
    let mut ctx = Ctx {
        curve,
        hosts,
        uv: std::collections::HashMap::new(),
        runs: Vec::new(),
        boxes: hosts
            .iter()
            .map(|region| {
                let [lo, hi] = region.surface().bbox();
                (
                    [lo[0] - pad, lo[1] - pad, lo[2] - pad],
                    [hi[0] + pad, hi[1] + pad, hi[2] + pad],
                )
            })
            .collect(),
        hints: (0..hosts.len())
            .map(|host| hints.get(host).map_or(Vec::new(), |h| h.to_vec()))
            .collect(),
    };
    sample_cost::add(
        &sample_cost::CHART_NS,
        chart_clock.elapsed().as_nanos() as u64,
    );
    sample_cost::add(&sample_cost::HOSTS, hosts.len() as u64);
    // A host whose padded control box misses the edge's certified box rejects
    // every sample by that same box (no run, no bisection work): its run list
    // is empty without scanning.
    let edge_box = curve.certified_box();
    let reachable: Vec<bool> = (0..hosts.len())
        .map(|host| {
            let Some((elo, ehi)) = edge_box else {
                return true;
            };
            let (Some(&(hlo, hhi)), Some(host_region)) = (ctx.boxes.get(host), hosts.get(host))
            else {
                return false;
            };
            if !aabb_overlaps((elo, ehi), (hlo, hhi)) {
                return false;
            }
            if curve.is_straight() {
                let surface = host_region.surface();
                if let Some((orig, norm, _)) = surface.plane() {
                    let m = pad + STRAIGHT_ROUNDING * curve.scale;
                    let da = (curve.lo_point[0] - orig[0]) * norm[0]
                        + (curve.lo_point[1] - orig[1]) * norm[1]
                        + (curve.lo_point[2] - orig[2]) * norm[2];
                    let db = (curve.hi_point[0] - orig[0]) * norm[0]
                        + (curve.hi_point[1] - orig[1]) * norm[1]
                        + (curve.hi_point[2] - orig[2]) * norm[2];
                    if (da > m && db > m) || (da < -m && db < -m) {
                        return false;
                    }
                    // An affine-planar host has zero UV chart bow: bisecting
                    // `[a, b]` cannot reduce the perpendicular distance of a
                    // straight edge to the plane, so this host never causes
                    // chart-to-edge sag in `bad()`.
                    if surface.is_planar_fast() {
                        return false;
                    }
                }
            }
            true
        })
        .collect();
    sample_cost::add(
        &sample_cost::HOSTS_SKIPPED,
        reachable.iter().filter(|r| !**r).count() as u64,
    );
    ctx.runs = reachable
        .iter()
        .enumerate()
        .map(|(host, &is_reach)| {
            if !is_reach {
                return Vec::new();
            }
            let hinted = {
                let clock = std::time::Instant::now();
                let hinted = ctx.hinted_runs(host);
                sample_cost::add(
                    &sample_cost::HINTED_RUNS_NS,
                    clock.elapsed().as_nanos() as u64,
                );
                hinted
            };
            match hinted {
                Some(runs) => {
                    super::witness::event("incidence", "sample_runs_from_trace"); // @witness(incidence.sample_runs_from_trace)
                    runs
                }
                None => {
                    let clock = std::time::Instant::now();
                    let runs = ctx.find_runs(host);
                    sample_cost::add(
                        &sample_cost::SCANNED_RUNS_NS,
                        clock.elapsed().as_nanos() as u64,
                    );
                    sample_cost::add(&sample_cost::SCANNED_HOSTS, 1);
                    runs
                }
            }
        })
        .collect();
    let mut out = Vec::new();
    let split_clock = std::time::Instant::now();
    ctx.split(0.0, 1.0, 16, &mut out);
    sample_cost::add(
        &sample_cost::SPLIT_NS,
        split_clock.elapsed().as_nanos() as u64,
    );
    super::witness::event_by("incidence", "edge_samples", out.len() as u64); // @witness(incidence.edge_samples)
    super::witness::event_by("incidence", "edge_sampled", 1); // @witness(incidence.edge_sampled)
    out
}

/// Per (authored edge, host face): (edge parameter, host uv) of every point
/// of a traced arc that runs along the edge, sorted by parameter. The trace
/// solved these host uvs exactly; the table's sampler starts from them instead
/// of re-inverting the edge.
pub(super) type EdgeHints = BTreeMap<(EdgeKey, (usize, u32)), Vec<(f64, [f64; 2])>>;

/// Fused single-pass computation of edge runs and `EdgeHints`,
/// avoiding redundant surface evaluations and probe projections, and
/// warm-starting sequential curve projections along each arc.
pub(super) fn runs_and_hints(
    incidence: &Incidence,
    arcs: &[super::float_trace::TraceArc],
) -> (BTreeMap<EdgeKey, FaceKeySet>, EdgeHints) {
    super::witness::event("ran", "run_hints"); // @witness(ran.run_hints)
    let mut runs: BTreeMap<EdgeKey, FaceKeySet> = BTreeMap::new();
    let mut hints: EdgeHints = BTreeMap::new();
    for arc in arcs {
        for (face, points, host, host_points) in [
            (arc.pair.0, &arc.left_points, arc.pair.1, &arc.right_points),
            (arc.pair.1, &arc.right_points, arc.pair.0, &arc.left_points),
        ] {
            if points.len() < 2 {
                continue;
            }
            let Some(region) = incidence.region(face) else {
                continue;
            };
            let at = |uv: &[f64; 2]| arr(region.surface().subs(uv[0], uv[1]));
            let (Some(p0), Some(pmid), Some(plast)) =
                (points.first(), points.get(points.len() / 2), points.last())
            else {
                continue;
            };
            let probe = [at(p0), at(pmid), at(plast)];
            let has_host_points = host_points.len() == points.len();
            let model: std::cell::OnceCell<Vec<[f64; 3]>> = std::cell::OnceCell::new();
            for (key, _) in region.edges() {
                let Some(curve) = incidence.edge(*key) else {
                    continue;
                };
                if !probe
                    .iter()
                    .all(|p| curve.may_reach(*p) && curve.project(*p).gap <= curve.band())
                {
                    continue;
                }
                runs.entry(*key).or_default().insert(host);
                if !has_host_points {
                    continue;
                }
                let model = model.get_or_init(|| points.iter().map(at).collect());
                sample_cost::HINT_PROJECTIONS
                    .fetch_add(model.len() as u64, std::sync::atomic::Ordering::Relaxed);
                let band = curve.band();
                let list = hints.entry((*key, host)).or_default();
                let mut prev_t: Option<f64> = None;
                for (p, uv) in model.iter().zip(host_points.iter()) {
                    let projection = curve.project_hinted(*p, prev_t);
                    if projection.gap <= band {
                        prev_t = Some(projection.t);
                        list.push((projection.t, *uv));
                    } else {
                        prev_t = None;
                    }
                }
            }
        }
    }
    for list in hints.values_mut() {
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    if super::diag::on("LOOK_TABLE_TIMING") {
        eprintln!(
            "HINTCOST arcs={} runs={} projections={}",
            arcs.len(),
            hints.len(),
            sample_cost::HINT_PROJECTIONS.swap(0, std::sync::atomic::Ordering::Relaxed)
        );
    }
    (runs, hints)
}

/// One named point on an authored edge (I6): its parameter, identity and
/// model point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct EdgePoint {
    pub(super) t: f64,
    pub(super) id: u64,
    pub(super) point: [f64; 3],
}

/// The frozen split lists (P2, fact I6): per authored edge, every named
/// point strictly inside it, ordered by `t`, one name per point. Built once
/// per evaluation from the trace seeds and the authored-vertex classes,
/// before any cover pass; every copy of the edge reads it.
#[derive(Clone, Debug, Default)]
pub(super) struct EdgeLists {
    lists: BTreeMap<EdgeKey, Vec<EdgePoint>>,
    /// Points within one edge's band carrying two different names (an
    /// identity the classes left split).
    pub(super) conflicts: usize,
    /// One name per point: each losing name of such a pair, mapped to the
    /// kept (higher-priority) name and its point.
    renames: BTreeMap<u64, (u64, [f64; 3])>,
    /// Each renamed name's own point: a rename resolves only to a winner
    /// within the band of it (renamed()).
    origins: BTreeMap<u64, [f64; 3]>,
    /// Each losing point as it stood on its list before the collision
    /// dropped it, so a refused rename can put it back
    /// ([`EdgeLists::restore_refused`]).
    dropped: Vec<(EdgeKey, EdgePoint)>,
    /// The incidence record's evidence for every (edge, name) listed.
    evidence: BTreeMap<(EdgeKey, u64), Evidence>,
    /// Candidates the certified predicate could not decide (I-6): never
    /// listed, counted.
    pub(super) unresolved: usize,
}

/// Bundled seed, vertex, and hint inputs for [`EdgeLists::build`].
pub(super) struct EdgeListsBuildInput<'a> {
    pub(super) seeds: &'a [super::float_trace::EdgeFaceSeed],
    pub(super) seed_ids: &'a BTreeMap<super::float_trace::SeedId, u64>,
    pub(super) seed_models: &'a BTreeMap<super::float_trace::SeedId, [f64; 3]>,
    pub(super) vertex_ids: &'a BTreeMap<(usize, usize), u64>,
    pub(super) vertex_points: &'a BTreeMap<(usize, usize), [f64; 3]>,
    pub(super) sampled: &'a BTreeMap<EdgeKey, FaceKeySet>,
    pub(super) overlay_nodes: Option<&'a OverlayNodeMap>,
    pub(super) hints: Option<&'a EdgeHints>,
    pub(super) at_vertex: Option<&'a BTreeMap<u64, u64>>,
}

impl EdgeLists {
    /// Builds the lists. `seeds` with their class ids and positions; the
    /// authored-vertex classes with their positions.
    pub(super) fn build(
        incidence: &Incidence,
        leaves: &[LeafSolid],
        input: &EdgeListsBuildInput<'_>,
    ) -> Self {
        let EdgeListsBuildInput {
            seeds,
            seed_ids,
            seed_models,
            vertex_ids,
            vertex_points,
            sampled,
            overlay_nodes,
            hints,
            at_vertex,
        } = *input;
        // Name priority at one point (lower first): the overlay's support
        // node (its consumers look points up by that name), an authored-vertex
        // class, a trace seed class, a curve sample (shape, never identity).
        const RANK_OVERLAY: u8 = 0;
        const RANK_VERTEX: u8 = 1;
        const RANK_SEED: u8 = 2;
        const RANK_SAMPLE: u8 = 3;
        let clock = std::time::Instant::now();
        let timing = super::diag::on("LOOK_TABLE_TIMING");
        let previous = std::cell::Cell::new(clock);
        let lap = |what: &str| {
            if timing {
                eprintln!(
                    "LISTTIME {what} {:.1} ms",
                    clock.elapsed().as_secs_f64() * 1e3
                );
            }
            // the decision log takes each phase's own duration
            let what = what.to_string();
            super::dlog::timed("time", "edge_lists", previous.get())
                .text(|| what)
                .emit();
            previous.set(std::time::Instant::now());
        };
        let grid = incidence.curve_grid(leaves);
        let curves = &incidence.curves;
        let mut raw: BTreeMap<EdgeKey, Vec<(u8, EdgePoint)>> = BTreeMap::new();
        // The record's evidence per (edge, name), and the candidates the
        // certified predicate left undecided (I-6).
        let mut ev: BTreeMap<(EdgeKey, u64), Evidence> = BTreeMap::new();
        let mut unresolved = 0usize;
        lap("grid");
        if let Some(nodes) = overlay_nodes {
            for (&(leaf, lo, hi), list) in nodes {
                let key = EdgeKey::new(leaf, lo, hi);
                let Some(curve) = incidence.edge(key) else {
                    continue;
                };
                let band = curve.band();
                for &(id, point) in list {
                    // Never allow a seed-named overlay support node to outrank an
                    // immutable authored vertex (`0x76...`) on another leaf's face.
                    let overlay_rank = if (super::nassemble::SHARED_ID_BASE
                        ..super::nassemble::SHARED_ARC_BASE)
                        .contains(&id)
                    {
                        RANK_SEED
                    } else {
                        RANK_OVERLAY
                    };
                    // An overlay node is a named point of its support side by construction,
                    // and of every OTHER edge it lies on by the certified predicate, so a
                    // trace arc ending at the node finds it listed on every edge there.
                    for (index, t) in grid.on_edges(curves, point) {
                        let Some(other) = curves.get(index) else {
                            continue;
                        };
                        let other_end_guard = if other.is_straight() {
                            other.exact()
                        } else {
                            other.band()
                        };
                        if other.key == key
                            || dist(point, other.lo_point) <= other_end_guard
                            || dist(point, other.hi_point) <= other_end_guard
                        {
                            continue;
                        }
                        match incident_elsewhere(other, point) {
                            Ok(evidence) => {
                                super::dlog::record("lists", "overlay_node_other_edge")
                                    .outcome(evidence.name())
                                    .id(id)
                                    .edge(other.key.leaf, other.key.lo, other.key.hi)
                                    .gap(other.project(point).gap, "exact", other.exact())
                                    .point(point)
                                    .emit();
                                ev.entry((other.key, id)).or_insert(evidence);
                            }
                            Err(undecided) => {
                                unresolved += usize::from(undecided);
                                continue;
                            }
                        }
                        super::witness::event("incidence", "overlay_node_listed_on_other_edge"); // @witness(incidence.overlay_node_listed_on_other_edge)
                        raw.entry(other.key)
                            .or_default()
                            .push((overlay_rank, EdgePoint { t, id, point }));
                    }
                    let projection = curve.project(point);
                    let end_guard = if curve.is_straight() {
                        curve.exact()
                    } else {
                        band
                    };
                    if projection.gap > band
                        || dist(point, curve.lo_point) <= end_guard
                        || dist(point, curve.hi_point) <= end_guard
                    {
                        continue;
                    }
                    // The overlay admits a support point within the band, and
                    // a trace seed keeps its own root there: a root of another
                    // edge near this one is not a point of it. Off the exact
                    // curve, the certified predicate decides, as for every
                    // other point recorded on a foreign edge.
                    let evidence = if projection.gap <= curve.exact() {
                        Evidence::Construction
                    } else {
                        match incident_elsewhere(curve, point) {
                            Ok(evidence) => evidence,
                            Err(undecided) => {
                                unresolved += usize::from(undecided);
                                super::witness::event("incidence", "overlay_support_off_edge"); // @witness(incidence.overlay_support_off_edge)
                                super::dlog::record("lists", "overlay_support")
                                    .outcome("refused_not_certified")
                                    .id(id)
                                    .edge(key.leaf, key.lo, key.hi)
                                    .gap(projection.gap, "exact", curve.exact())
                                    .point(point)
                                    .emit();
                                continue;
                            }
                        }
                    };
                    super::dlog::record("lists", "overlay_support")
                        .outcome(evidence.name())
                        .id(id)
                        .edge(key.leaf, key.lo, key.hi)
                        .gap(projection.gap, "exact", curve.exact())
                        .point(point)
                        .text(|| format!("t {:.9}", projection.t))
                        .emit();
                    ev.insert((key, id), evidence);
                    raw.entry(key).or_default().push((
                        overlay_rank,
                        EdgePoint {
                            t: projection.t,
                            id,
                            point,
                        },
                    ));
                }
            }
        }
        // A point within the band of an edge END is that vertex (dropped from
        // the list) only when it IS the vertex: exactly, or for a seed class
        // the identity table resolves to that vertex (`at_vertex`). Any other
        // point there is a second point of the edge and stays listed; dropping
        // it would leave its name on no list while its arcs still carry it.
        let is_end = |curve: &EdgeCurve, id: u64, point: [f64; 3]| {
            let band = curve.band();
            let exact = curve.exact();
            [
                (curve.lo_point, curve.key.lo),
                (curve.hi_point, curve.key.hi),
            ]
            .iter()
            .any(|&(end, vertex)| {
                let gap = dist(point, end);
                if gap > band {
                    return false;
                }
                if gap <= exact {
                    return true;
                }
                match (at_vertex, vertex_ids.get(&(curve.key.leaf, vertex))) {
                    (Some(map), Some(class)) => map.get(&id) == Some(class),
                    (None, _) => true,
                    _ => false,
                }
            })
        };
        let mut add = |curves: &[EdgeCurve],
                       index: usize,
                       t: f64,
                       id: u64,
                       point: [f64; 3],
                       rank: u8,
                       evidence: Evidence| {
            let Some(curve) = curves.get(index) else {
                return;
            };
            if is_end(curve, id, point) {
                return;
            }
            if super::provenance::on() && !ev.contains_key(&(curve.key, id)) {
                let gap = curve.project(point).gap;
                super::dlog::record("lists", "listed")
                    .outcome(evidence.name())
                    .id(id)
                    .edge(curve.key.leaf, curve.key.lo, curve.key.hi)
                    .gap(gap, "exact", curve.exact())
                    .point(point)
                    .text(|| format!("t {t:.9} rank {rank}"))
                    .emit();
            }
            ev.entry((curve.key, id)).or_insert(evidence);
            raw.entry(curve.key)
                .or_default()
                .push((rank, EdgePoint { t, id, point }));
        };
        lap("overlay_nodes");
        let traced = split_trace_id();
        for seed in seeds {
            let Some(&id) = seed_ids.get(&seed.id) else {
                continue;
            };
            let point = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
            if traced == Some(id) {
                eprintln!(
                    "SPLITTRACE seed {:?} model={point:?} on_edges={:?}",
                    seed.id,
                    grid.on_edges(curves, point)
                        .iter()
                        .filter_map(|&(i, t)| curves.get(i).map(|c| (c.key, t)))
                        .collect::<Vec<_>>()
                );
                for curve in curves.iter() {
                    let (a, b) = (curve.lo_point, curve.hi_point);
                    if dist(a, point).min(dist(b, point)) > 0.05 {
                        continue;
                    }
                    let projection = curve.project(point);
                    eprintln!(
                        "SPLITTRACE   near {:?} straight={} gap={:.3e} t={:.6} band={:.3e} d_lo={:.3e} d_hi={:.3e}",
                        curve.key,
                        curve.is_straight(),
                        projection.gap,
                        projection.t,
                        curve.band(),
                        dist(a, point),
                        dist(b, point)
                    );
                }
            }
            // Incidence by provenance: a seed is a root of ITS OWN edge, at its own
            // parameter; it is a point of another edge only where the certified
            // predicate puts it on that edge. Near is not incident: a root near the
            // common vertex of a fan of edges lies within the band of all of them.
            let own = EdgeKey::new(seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi);
            let promoted = at_vertex.is_some_and(|map| map.contains_key(&id));
            for (index, t) in grid.on_edges(curves, point) {
                let Some(curve) = curves.get(index) else {
                    continue;
                };
                // Construction provenance holds when the identity table promoted
                // this seed class to a shared vertex (`par_int_tan_seam` border
                // split propagation) or when `point` actually lies on `own`.
                let on_own = curve.key == own
                    && (promoted
                        || (!curve.is_straight() && dist(point, seed.model) <= curve.exact())
                        || curve.project(point).gap <= curve.exact().max(curve.agreement()));
                let evidence = if on_own {
                    Evidence::Construction
                } else {
                    match incident_elsewhere(curve, point) {
                        Ok(evidence) => evidence,
                        // a computed root is on another edge also when its
                        // own edge crosses that edge there
                        // two edges of one leaf that share a vertex meet AT
                        // it: whether the seed is that vertex is the seed's
                        // vertex decision, not a crossing of the edges
                        Err(_)
                            if !(own.leaf == curve.key.leaf
                                && [own.lo, own.hi]
                                    .iter()
                                    .any(|v| *v == curve.key.lo || *v == curve.key.hi))
                                && incidence.edge(own).is_some_and(|own_curve| {
                                    edges_cross_near(own_curve, curve, point)
                                }) =>
                        {
                            super::dlog::record("lists", "seed_by_edge_crossing")
                                .outcome("certified")
                                .id(id)
                                .edge(curve.key.leaf, curve.key.lo, curve.key.hi)
                                .point(point)
                                .text(|| format!("own edge {}:{}-{}", own.leaf, own.lo, own.hi))
                                .emit();
                            super::witness::event("incidence", "seed_listed_by_edge_crossing"); // @witness(incidence.seed_listed_by_edge_crossing)
                            Evidence::Certified
                        }
                        Err(undecided) => {
                            unresolved += usize::from(undecided);
                            super::witness::event("incidence", "seed_near_foreign_edge_not_listed"); // @witness(incidence.seed_near_foreign_edge_not_listed)
                            continue;
                        }
                    }
                };
                add(curves, index, t, id, point, RANK_SEED, evidence);
            }
        }
        lap("seeds");
        let roi_mask = super::roi::current();
        for (&(leaf, vertex), &id) in vertex_ids {
            let Some(&point) = vertex_points.get(&(leaf, vertex)) else {
                continue;
            };
            if let Some(mask) = roi_mask.as_ref() {
                let pad = band_at(point)
                    + InputUncertainty::from_tau_in(1.0e-4).capped_by_feature(1.0e-4, 1.0e-4); // H-3: feature-capped ROI pad
                if mask.point_outside_kept(point, pad) {
                    continue;
                }
            }
            for (index, t) in grid.on_edges(curves, point) {
                let Some(curve) = curves.get(index) else {
                    continue;
                };
                // a vertex is an end of its own leaf's edges, never interior
                if curve.key.leaf == leaf {
                    continue;
                }
                // A vertex of another leaf is a point of this edge only by
                // the certified predicate (a T-junction), never because it
                // lies within the band (a near miss stays two features).
                let evidence = match incident_elsewhere(curve, point) {
                    Ok(evidence) => evidence,
                    Err(undecided) => {
                        unresolved += usize::from(undecided);
                        super::witness::event("incidence", "vertex_near_foreign_edge_not_listed"); // @witness(incidence.vertex_near_foreign_edge_not_listed)
                        continue;
                    }
                };
                add(curves, index, t, id, point, RANK_VERTEX, evidence);
            }
        }
        lap("vertices");
        type SlowestEdgeEntry = (f64, EdgeKey, usize, usize, bool);
        let mut slowest: Vec<SlowestEdgeEntry> = Vec::new();
        // Curve samples of every edge a traced arc runs along (its copies on
        // other faces need interior points; one set for all of them).
        // Every edge's samples are independent: computed on worker threads,
        // consumed below in edge order (the lists are as a serial loop makes).
        type SampledEdgeWork<'a> = (usize, &'a EdgeKey, &'a FaceKeySet);
        let work: Vec<SampledEdgeWork<'_>> = sampled
            .iter()
            .enumerate()
            .map(|(ordinal, (key, host_faces))| (ordinal, key, host_faces))
            .collect();
        let computed = super::contact::par_map(&work, |&(_, key, host_faces)| {
            let curve = incidence.edge(*key)?;
            if let Some(mask) = roi_mask.as_ref() {
                let own_all_pruned = curve.sides().iter().all(|s| mask.pruned(key.leaf, s.face));
                let hosts_all_pruned = host_faces.iter().all(|&(l, f)| mask.pruned(l, f));
                if own_all_pruned && hosts_all_pruned {
                    return Some((Vec::new(), 0, 0.0));
                }
            }
            type HostHintsPair<'a> = (Vec<&'a FaceRegion>, Vec<&'a [(f64, [f64; 2])]>);
            let empty_hints: &[(f64, [f64; 2])] = &[];
            let (hosts, host_hints): HostHintsPair<'_> = host_faces
                .iter()
                .filter_map(|face| {
                    let region = incidence.region(*face)?;
                    let h = hints
                        .and_then(|h| h.get(&(*key, *face)))
                        .map_or(empty_hints, Vec::as_slice);
                    Some((region, h))
                })
                .unzip();
            let edge_clock = std::time::Instant::now();
            let samples = edge_samples(curve, &hosts, &host_hints);
            Some((
                samples,
                hosts.len(),
                edge_clock.elapsed().as_secs_f64() * 1e3,
            ))
        });
        for (&(ordinal, key, host_faces), result) in work.iter().zip(computed) {
            let (Some(curve), Some((samples, host_count, ms))) = (incidence.edge(*key), result)
            else {
                continue;
            };
            if timing {
                slowest.push((
                    ms / 1e3,
                    *key,
                    host_count,
                    samples.len(),
                    curve.is_straight(),
                ));
            }
            let mut record = super::dlog::record("time", "edge_samples")
                .edge(key.leaf, key.lo, key.hi)
                .text(|| {
                    format!(
                        "hosts {host_count} samples {} straight {} ms {ms:.3}",
                        samples.len(),
                        curve.is_straight()
                    )
                });
            record = record.ms(ms);
            record.emit();
            // LOOK_EDGE_LIST_TRACE (debug only): which edge each sample ordinal is
            if crate::boolean::diag::on("LOOK_EDGE_LIST_TRACE") {
                eprintln!(
                    "EDGELIST ordinal={:#x} key={key:?} straight={} samples={} own_faces={:?} hosts={host_faces:?}",
                    SAMPLE_ORDINAL_BASE + ordinal as u64,
                    curve.is_straight(),
                    samples.len(),
                    curve
                        .sides()
                        .iter()
                        .map(|side| side.face)
                        .collect::<Vec<_>>()
                );
            }
            let band = curve.band();
            for (k, t) in samples.into_iter().enumerate() {
                // Like every named point, a sample never stands within the band of the
                // edge's own ends: there it is the vertex, and a second point beside it
                // would split one face's edge at the sample and its neighbour's at the
                // vertex.
                let at = curve.eval(t);
                if dist(at, curve.lo_point) <= band || dist(at, curve.hi_point) <= band {
                    continue;
                }
                let sample_id = super::nassemble::shared_arc_identity(
                    SAMPLE_ORDINAL_BASE + ordinal as u64,
                    k as u64 + 1,
                );
                ev.insert((*key, sample_id), Evidence::Construction);
                raw.entry(*key).or_default().push((
                    RANK_SAMPLE,
                    EdgePoint {
                        t,
                        id: sample_id,
                        point: at,
                    },
                ));
            }
        }
        lap("samples");
        if timing {
            use sample_cost::*;
            let ms = |c: &std::sync::atomic::AtomicU64| take(c) as f64 * 1e-6;
            eprintln!(
                "SAMPLECOST edges={} hosts={} skipped_by_box={} scanned_hosts={} chart_ms={:.1} hinted_runs_ms={:.1} scanned_runs_ms={:.1} split_ms={:.1} uv_calls={} cached={} boxed_out={} hint_ok={} fallback={} none={}",
                slowest.len(),
                take(&HOSTS),
                take(&HOSTS_SKIPPED),
                take(&SCANNED_HOSTS),
                ms(&CHART_NS),
                ms(&HINTED_RUNS_NS),
                ms(&SCANNED_RUNS_NS),
                ms(&SPLIT_NS),
                take(&UV_CALLS),
                take(&UV_CACHED),
                take(&UV_BOXED_OUT),
                take(&UV_HINT_OK),
                take(&UV_FALLBACK),
                take(&UV_NONE)
            );
            slowest.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (seconds, key, hosts, samples, straight) in slowest.iter().take(5) {
                eprintln!(
                    "SAMPLECOST slow edge {}:{}-{} {:.1} ms hosts={hosts} samples={samples} straight={straight}",
                    key.leaf,
                    key.lo,
                    key.hi,
                    seconds * 1e3
                );
            }
        }
        let mut lists = EdgeLists::default();
        for (key, mut points) in raw {
            let band = incidence.edge(key).map_or(0.0, EdgeCurve::band);
            // the better name first at every point; a sample never names
            // The winner of a collision is global (rank, then the lowest id),
            // never this edge's parameter order: one point pair on two
            // edges of opposite direction otherwise renames a->b on one and
            // b->a on the other, and the chain swaps the names instead of
            // merging them (hypercar suspension_front 0x6c / 0x1e3).
            points.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then(a.1.id.cmp(&b.1.id))
                    .then(a.1.t.total_cmp(&b.1.t))
            });
            // Two NAMED points within the band of each other are one point
            // only when they coincide within ExactBand (edge scale with
            // ArithmeticBound floor); otherwise both stay, two points of the
            // edge at their own parameters (the near-band policy: Snapped
            // geometry is kept). A sample is shape, not identity: within the
            // band of a named point it is dropped.
            let exact = incidence.edge(key).map_or(0.0, EdgeCurve::exact);
            let merges = |gap: f64| gap <= exact;
            let mut merged: Vec<EdgePoint> = Vec::new();
            // Every merged point within the band, found through a grid of
            // band-sized cells when the list is large (and directly by linear
            // scan when small, avoiding HashMap allocations on short lists),
            // in merge order.
            let use_grid = points.len() > 32 && band > 0.0 && band.is_finite();
            let cell = if use_grid { band } else { f64::INFINITY };
            let cell_of = |p: [f64; 3]| p.map(|x| (x / cell).floor() as i64);
            let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> = if use_grid {
                std::collections::HashMap::with_capacity(points.len())
            } else {
                std::collections::HashMap::new()
            };
            let mut candidates: Vec<usize> = Vec::new();
            let mut seen_ids: rustc_hash::FxHashSet<u64> = if points.len() > 16 {
                rustc_hash::FxHashSet::with_capacity_and_hasher(points.len(), Default::default())
            } else {
                rustc_hash::FxHashSet::default()
            };
            for (rank, point) in points {
                let already_seen = if use_grid || !seen_ids.is_empty() {
                    seen_ids.contains(&point.id)
                } else {
                    merged.iter().any(|q| q.id == point.id)
                };
                if already_seen {
                    continue;
                }
                candidates.clear();
                if use_grid {
                    let home = cell_of(point.point);
                    for dx in -1..=1 {
                        for dy in -1..=1 {
                            for dz in -1..=1 {
                                for &i in grid
                                    .get(&[home[0] + dx, home[1] + dy, home[2] + dz])
                                    .into_iter()
                                    .flatten()
                                {
                                    if merged
                                        .get(i)
                                        .is_some_and(|m| dist(m.point, point.point) <= band)
                                    {
                                        candidates.push(i);
                                    }
                                }
                            }
                        }
                    }
                    candidates.sort_unstable();
                } else {
                    candidates.extend(
                        merged
                            .iter()
                            .enumerate()
                            .filter(|(_, m)| dist(m.point, point.point) <= band)
                            .map(|(i, _)| i),
                    );
                }
                let near = band_match(&merged, &candidates, point, &merges);
                let mut push = |merged: &mut Vec<EdgePoint>,
                                grid: &mut std::collections::HashMap<[i64; 3], Vec<usize>>,
                                point: EdgePoint| {
                    if use_grid {
                        if !seen_ids.insert(point.id) {
                            return;
                        }
                        grid.entry(cell_of(point.point))
                            .or_default()
                            .push(merged.len());
                    } else if merged.iter().any(|q| q.id == point.id) {
                        return;
                    }
                    merged.push(point);
                };
                match near {
                    Some(q) if q.id == point.id => {}
                    Some(_) if rank == RANK_SAMPLE => {}
                    Some(q) if !merges(dist(q.point, point.point)) => {
                        super::witness::event("incidence", "list_snapped_pair_kept"); // @witness(incidence.list_snapped_pair_kept)
                        push(&mut merged, &mut grid, point);
                    }
                    Some(q) => {
                        lists.conflicts += 1;
                        lists.renames.entry(point.id).or_insert((q.id, q.point));
                        lists.origins.entry(point.id).or_insert(point.point);
                        lists.dropped.push((key, point));
                        let (loser, winner, gap) = (point.id, q.id, dist(q.point, point.point));
                        super::provenance::note(loser, || {
                            format!(
                                "edge list {key:?}: renamed to {winner:#x} at {gap:.3e} (band {band:.3e}, rank {rank})"
                            )
                        });
                    }
                    None => push(&mut merged, &mut grid, point),
                }
            }
            merged.sort_by(|a, b| a.t.total_cmp(&b.t));
            for point in &merged {
                if let Some(&evidence) = ev.get(&(key, point.id)) {
                    lists.evidence.insert((key, point.id), evidence);
                }
            }
            lists.lists.insert(key, merged);
        }
        lists.unresolved = unresolved;
        super::witness::event_by("incidence", "record_unresolved", unresolved as u64); // @witness(incidence.record_unresolved)
        lists
    }

    /// One name, one decision: a losing name whose rename chain is refused
    /// (its final winner beyond the band of its own point) keeps its own name
    /// on the arcs, so it must also keep its own point on every list the
    /// collision dropped it from; otherwise the edge's own faces split at the
    /// winner while the arcs carry the loser, and the copies never pair. Call
    /// after every rename is known (after `add_renames`).
    /// Returns the points restored.
    pub(super) fn restore_refused(&mut self) -> usize {
        let dropped = std::mem::take(&mut self.dropped);
        let mut restored = 0usize;
        for (key, point) in &dropped {
            if !self.renames.contains_key(&point.id) || self.renamed(point.id).is_some() {
                continue;
            }
            let list = self.lists.entry(*key).or_default();
            if list.iter().any(|q| q.id == point.id) {
                continue;
            }
            list.push(*point);
            list.sort_by(|a, b| a.t.total_cmp(&b.t));
            restored += 1;
            super::witness::event("incidence", "refused_rename_restored"); // @witness(incidence.refused_rename_restored)
        }
        self.dropped = dropped;
        restored
    }

    /// The kept name and point of `id` (following renames; a name that
    /// was never renamed maps to nothing).
    pub(super) fn renamed(&self, id: u64) -> Option<(u64, [f64; 3])> {
        let resolved = self.renamed_unbounded(id)?;
        // A rename means "the same point": the final winner must lie within the
        // band of this name's own point. Renames are transitive, so pairwise
        // collisions can chain far beyond the band. LOOK_RENAME_CHAIN=1: no
        // bound.
        if !crate::boolean::diag::on("LOOK_RENAME_CHAIN") {
            if let Some(origin) = self.origins.get(&id) {
                if dist(*origin, resolved.1) > band_between(*origin, resolved.1) {
                    super::witness::event("incidence", "rename_chain_refused"); // @witness(incidence.rename_chain_refused)
                    return None;
                }
            }
        }
        Some(resolved)
    }

    fn renamed_unbounded(&self, id: u64) -> Option<(u64, [f64; 3])> {
        let mut current = *self.renames.get(&id)?;
        let mut seen = vec![id, current.0];
        while let Some(next) = self.renames.get(&current.0) {
            if seen.contains(&next.0) {
                // a cycle (renames decided outside the lists can still close
                // one): every name on it is one point, named by its lowest id
                let lowest = *seen.iter().min().unwrap_or(&current.0);
                if lowest == id {
                    return None;
                }
                let point = self
                    .renames
                    .values()
                    .find(|winner| winner.0 == lowest)
                    .map_or(current.1, |winner| winner.1);
                return Some((lowest, point));
            }
            current = *next;
            seen.push(current.0);
        }
        Some(current)
    }

    /// Adds external renames while recording each loser's origin coordinates so
    /// the transitive chain drift bound in [`Self::renamed`] is enforced.
    pub(super) fn add_renames_with_origins(
        &mut self,
        extra: impl IntoIterator<Item = (u64, (u64, [f64; 3]))>,
        origins: &BTreeMap<u64, [f64; 3]>,
    ) {
        for (loser, winner) in extra {
            if loser != winner.0 {
                self.renames.entry(loser).or_insert(winner);
                if let Some(&origin) = origins.get(&loser) {
                    self.origins.entry(loser).or_insert(origin);
                }
            }
        }
    }

    /// Rewrites every listed [`EdgePoint`] through the finalized rename table so
    /// the edge lists carry the exact same canonical names and coordinates that
    /// [`Self::apply_renames`] applies to trace arcs. Any point renamed to one
    /// of its own edge's end vertices is dropped, and duplicate canonical names
    /// on an edge list collapse to the first occurrence.
    pub(super) fn sync_lists_with_renames(
        &mut self,
        vertex_ids: &BTreeMap<(usize, usize), u64>,
    ) -> usize {
        let has_dup_ids = |list: &Vec<EdgePoint>| -> bool {
            if list.len() < 2 {
                return false;
            }
            if list.len() <= 16 {
                let mut rest = list.as_slice();
                while let Some((first, tail)) = rest.split_first() {
                    if tail.iter().any(|other| other.id == first.id) {
                        return true;
                    }
                    rest = tail;
                }
                return false;
            }
            let mut seen =
                rustc_hash::FxHashSet::with_capacity_and_hasher(list.len(), Default::default());
            list.iter().any(|p| !seen.insert(p.id))
        };
        if self.renames.is_empty() && !self.lists.values().any(has_dup_ids) {
            return 0;
        }
        let keys: Vec<EdgeKey> = self.lists.keys().copied().collect();
        let mut updated = 0usize;
        for key in keys {
            let lo_id = vertex_ids.get(&(key.leaf, key.lo)).copied();
            let hi_id = vertex_ids.get(&(key.leaf, key.hi)).copied();
            let Some(old_list) = self.lists.get(&key) else {
                continue;
            };
            if !old_list.iter().any(|p| self.renamed(p.id).is_some()) && !has_dup_ids(old_list) {
                continue;
            }
            let mut new_list: Vec<EdgePoint> = Vec::with_capacity(old_list.len());
            let mut slot_by_id: rustc_hash::FxHashMap<u64, (usize, bool)> =
                rustc_hash::FxHashMap::with_capacity_and_hasher(old_list.len(), Default::default());
            let mut evidence_moves: Vec<(u64, u64)> = Vec::new();
            for &(mut pt) in old_list {
                let orig_id = pt.id;
                let native = if let Some((winner_id, winner_pt)) = self.renamed(orig_id) {
                    updated += 1;
                    if lo_id == Some(winner_id) || hi_id == Some(winner_id) {
                        continue;
                    }
                    pt.id = winner_id;
                    pt.point = winner_pt;
                    evidence_moves.push((orig_id, winner_id));
                    false
                } else {
                    true
                };
                match slot_by_id.get_mut(&pt.id) {
                    Some((slot, was_native)) => {
                        if native && !*was_native {
                            if let Some(existing) = new_list.get_mut(*slot) {
                                *existing = pt;
                            }
                            *was_native = true;
                        }
                    }
                    None => {
                        let idx = new_list.len();
                        new_list.push(pt);
                        slot_by_id.insert(pt.id, (idx, native));
                    }
                }
            }
            new_list.sort_by(|a, b| a.t.total_cmp(&b.t));
            for (from_id, to_id) in evidence_moves {
                if let Some(ev) = self.evidence.get(&(key, from_id)).copied() {
                    self.evidence.entry((key, to_id)).or_insert(ev);
                }
            }
            self.lists.insert(key, new_list);
        }
        updated
    }

    /// Applies the renames to every arc: one name, one point (P2 table mode).
    /// Returns the number of placements renamed.
    pub(super) fn apply_renames(
        &self,
        incidence: &Incidence,
        out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    ) -> usize {
        super::witness::event("ran", "apply_renames"); // @witness(ran.apply_renames)
        if self.renames.is_empty() {
            return 0;
        }
        let mut count = 0usize;
        for (face, arcs) in out.iter_mut() {
            for arc in arcs.iter_mut() {
                for k in 0..arc.ids.len() {
                    let Some(&old_id) = arc.ids.get(k) else {
                        continue;
                    };
                    if let Some((id, point)) = self.renamed(old_id) {
                        if let Some(slot) = arc.ids.get_mut(k) {
                            *slot = id;
                        }
                        if let Some(c) = arc.canonical.get_mut(k) {
                            *c = point;
                        }
                        // The uv follows the point (one name, one place).
                        if let Some(slot) = arc.points.get_mut(k) {
                            if let Some(uv) = incidence.place_uv(*face, *slot, point) {
                                *slot = uv;
                            }
                        }
                        count += 1;
                    }
                }
                // a rename can make two neighbours one point
                let mut k = 1;
                while k < arc.ids.len() {
                    if arc.ids.len() > 2 && arc.ids.get(k) == arc.ids.get(k - 1) {
                        arc.ids.remove(k);
                        if k < arc.points.len() {
                            arc.points.remove(k);
                        }
                        if k < arc.canonical.len() {
                            arc.canonical.remove(k);
                        }
                    } else {
                        k += 1;
                    }
                }
            }
        }
        count
    }

    /// Adds a named point to one edge's list (kept sorted by `t`) with its
    /// evidence, unless the list already carries that name or a point that
    /// coincides with it exactly (1e-9 of scale: `band * 1e-3`). A different
    /// name within the band but not exact is a second point of the edge
    /// (near-band policy). Returns whether added.
    pub(super) fn add_point(
        &mut self,
        key: EdgeKey,
        point: EdgePoint,
        band: f64,
        evidence: Evidence,
    ) -> bool {
        let mut point = point;
        if let Some((winner_id, winner_pt)) = self.renamed(point.id) {
            point.id = winner_id;
            point.point = winner_pt;
        }
        let same = band * 1.0e-3;
        let list = self.lists.entry(key).or_default();
        if list
            .iter()
            .any(|q| q.id == point.id || dist(q.point, point.point) <= same)
        {
            return false;
        }
        let at = list.partition_point(|q| q.t < point.t);
        list.insert(at, point);
        super::dlog::record("lists", "add_point")
            .outcome(evidence.name())
            .id(point.id)
            .edge(key.leaf, key.lo, key.hi)
            .point(point.point)
            .text(|| format!("t {:.9}", point.t))
            .emit();
        self.evidence.insert((key, point.id), evidence);
        true
    }

    /// The record's evidence that `id` is on edge `key` (`None`: not listed).
    #[cfg(test)]
    pub(super) fn evidence(&self, key: EdgeKey, id: u64) -> Option<Evidence> {
        self.evidence.get(&(key, id)).copied()
    }

    /// The named points strictly inside one edge, ordered by `t`.
    pub(super) fn points(&self, key: EdgeKey) -> &[EdgePoint] {
        self.lists.get(&key).map_or(&[], Vec::as_slice)
    }

    /// Every edge with a nonempty list.
    pub(super) fn edges(&self) -> impl Iterator<Item = (&EdgeKey, &Vec<EdgePoint>)> {
        self.lists.iter()
    }
}

/// Step-1 check of the frozen lists (LOOK_INCIDENCE_SHADOW): the points the
/// final arcs put strictly inside each authored edge, against the table.
/// `table_missing`: final points no table entry names (a source the table
/// lacks), by id kind; `table_unused`: table points no face carries;
/// `renamed`: a final point at a table point under another id.
pub(super) fn edge_list_census(
    lists: &EdgeLists,
    incidence: &Incidence,
    leaves: &[LeafSolid],
    fin: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> String {
    let found = EdgeCopies::collect(incidence, leaves, fin);
    let mut missing_kind = [0usize; 5];
    let (mut renamed, mut unused, mut table_points, mut final_points) =
        (0usize, 0usize, 0usize, 0usize);
    let mut examples: Vec<String> = Vec::new();
    let mut seen: std::collections::BTreeSet<EdgeKey> = std::collections::BTreeSet::new();
    for (index, raw) in &found.lists {
        let Some(&curve) = found.curves.get(*index) else {
            continue;
        };
        let band = curve.band();
        seen.insert(curve.key);
        let table = lists.points(curve.key);
        let mut merged: Vec<(f64, [f64; 3], u64)> = Vec::new();
        for &(t, p, id) in raw {
            if dist(p, curve.lo_point) <= band || dist(p, curve.hi_point) <= band {
                continue;
            }
            if !merged.iter().any(|q| dist(q.1, p) <= band) {
                merged.push((t, p, id));
            }
        }
        final_points += merged.len();
        for (t, p, id) in &merged {
            match table.iter().find(|q| dist(q.point, *p) <= band) {
                Some(q) if q.id == *id => {}
                Some(_) => renamed += 1,
                None => {
                    let kind = super::identity_census::id_kind(*id);
                    if let Some(slot) = missing_kind.get_mut(kind) {
                        *slot += 1;
                    }
                    if examples.len() < 8 && kind != 1 {
                        examples.push(format!("missing {:?} t={t:.6} id={id:#x}", curve.key));
                    }
                }
            }
        }
        for q in table {
            table_points += 1;
            if !merged.iter().any(|m| dist(m.1, q.point) <= band) {
                unused += 1;
            }
        }
    }
    for (key, points) in lists.edges() {
        if !seen.contains(key) {
            table_points += points.len();
            unused += points.len();
        }
    }
    format!(
        "INCIDENCE P2-TABLE table_points={table_points} final_points={final_points} table_missing_kind[seed,arc,spike,triple,other]={missing_kind:?} renamed={renamed} table_unused={unused} conflicts={} examples={examples:?}",
        lists.conflicts
    )
}

/// The producer index of an edge's own face (the whole edge is its border).
const OWN: usize = 6;

/// One copy of an authored edge: E's own face (span 0..1, `at` None) or a
/// run of consecutive arc points on E on another face (`at` = arc index and
/// the run's first and last point index).
#[derive(Clone, Debug)]
struct EdgeCopy {
    face: (usize, u32),
    span: (f64, f64),
    carried: Vec<[f64; 3]>,
    producer: usize,
    at: Option<(usize, usize, usize)>,
}

/// A run along a chain of consecutive authored edges of one foreign leaf
/// straddling their shared vertex (or vertices), e.g. a traced curve crossing
/// an intermediate rim vertex of a curved foreign edge.
#[derive(Clone, Debug)]
struct ForeignEdgeChain {
    face: (usize, u32),
    arc_index: usize,
    k0: usize,
    k1: usize,
    /// `(curve_index, shared_vertex_with_next)` in arc walk order.
    edges: Vec<(usize, Option<usize>)>,
}

/// Every copy of every authored edge in a set of face arcs, and every arc
/// point on each edge (the edge's list before merging).
struct EdgeCopies<'a> {
    curves: Vec<&'a EdgeCurve>,
    lists: BTreeMap<usize, Vec<(f64, [f64; 3], u64)>>,
    copies: BTreeMap<usize, Vec<EdgeCopy>>,
    chains: Vec<ForeignEdgeChain>,
}

impl<'a> EdgeCopies<'a> {
    fn collect(
        incidence: &'a Incidence,
        leaves: &[LeafSolid],
        fin: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    ) -> Self {
        Self::collect_with(incidence, leaves, fin, false)
    }

    fn collect_foreign_only(
        incidence: &'a Incidence,
        leaves: &[LeafSolid],
        fin: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    ) -> Self {
        Self::collect_with(incidence, leaves, fin, true)
    }

    fn collect_with(
        incidence: &'a Incidence,
        leaves: &[LeafSolid],
        fin: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
        foreign_only: bool,
    ) -> Self {
        let grid = incidence.curve_grid(leaves);
        let curve_slice = &incidence.curves;
        let curves: Vec<&EdgeCurve> = curve_slice.iter().collect();
        // Phase 1: deduplicate every non-tip canonical point across all
        // overlapping arcs in deterministic arc-walk order, then evaluate
        // `grid.on_edges_hinted` in parallel chunks so consecutive arc points
        // warm-start Newton while every unique 3D point is projected once.
        let mut unique_pts: Vec<[f64; 3]> = Vec::new();
        let mut memo: rustc_hash::FxHashMap<[u64; 3], usize> = rustc_hash::FxHashMap::default();
        struct ArcPlan<'b> {
            face: (usize, u32),
            arc_index: usize,
            arc: &'b super::float_cover::FaceArc,
            n: usize,
            slots: Vec<usize>,
        }
        let mut plans: Vec<ArcPlan<'_>> = Vec::new();
        for (face, arcs) in fin {
            for (arc_index, arc) in arcs.iter().enumerate() {
                let n = arc.ids.len().min(arc.canonical.len());
                if n == 0 || (foreign_only && n < 2) {
                    continue;
                }
                let (mut alo, mut ahi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                let Some(canon) = arc.canonical.get(..n) else {
                    continue;
                };
                for &p in canon {
                    aabb_expand(&mut alo, &mut ahi, p);
                }
                if !grid.overlaps(alo, ahi) {
                    continue;
                }
                let mut slots = Vec::with_capacity(n);
                for (&id, &p) in arc.ids.iter().zip(canon) {
                    if super::identity_census::id_kind(id) == 2 {
                        slots.push(0);
                    } else {
                        let key = [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()];
                        let slot = *memo.entry(key).or_insert_with(|| {
                            let idx = unique_pts.len() + 1; // 0 reserved for empty
                            unique_pts.push(p);
                            idx
                        });
                        slots.push(slot);
                    }
                }
                plans.push(ArcPlan {
                    face: *face,
                    arc_index,
                    arc,
                    n,
                    slots,
                });
            }
        }
        let chunk_size = 64usize;
        let chunk_ranges: Vec<std::ops::Range<usize>> = (0..unique_pts.len())
            .step_by(chunk_size)
            .map(|start| start..(start + chunk_size).min(unique_pts.len()))
            .collect();
        let chunk_hits = super::contact::par_map(&chunk_ranges, |range| {
            let mut out_chunk: Vec<Vec<(usize, f64)>> = Vec::with_capacity(range.len());
            let mut prev: Vec<(usize, f64)> = Vec::new();
            for idx in range.clone() {
                let Some(&pt) = unique_pts.get(idx) else {
                    continue;
                };
                let found = grid.on_edges_hinted(curve_slice, pt, &prev);
                prev.clear();
                prev.extend_from_slice(&found);
                out_chunk.push(found);
            }
            out_chunk
        });
        let mut arena: Vec<Vec<(usize, f64)>> = Vec::with_capacity(unique_pts.len() + 1);
        arena.push(Vec::new()); // index 0 = empty
        for chunk in chunk_hits {
            arena.extend(chunk);
        }
        let is_own = |index: usize, face: (usize, u32)| {
            let Some(&curve) = curves.get(index) else {
                return false;
            };
            curve.key.leaf == face.0 && curve.sides().iter().any(|side| side.face == face.1)
        };
        type OwnEdgePointsMap = BTreeMap<(usize, (usize, u32)), Vec<[f64; 3]>>;
        let mut lists: BTreeMap<usize, Vec<(f64, [f64; 3], u64)>> = BTreeMap::new();
        let mut copies: BTreeMap<usize, Vec<EdgeCopy>> = BTreeMap::new();
        let mut own: OwnEdgePointsMap = BTreeMap::new();
        let mut chains: Vec<ForeignEdgeChain> = Vec::new();
        let shared_vertex = |a: EdgeKey, b: EdgeKey| -> Option<usize> {
            if a.leaf != b.leaf {
                return None;
            }
            if a.lo == b.lo || a.lo == b.hi {
                Some(a.lo)
            } else if a.hi == b.lo || a.hi == b.hi {
                Some(a.hi)
            } else {
                None
            }
        };
        for plan in &plans {
            let face = &plan.face;
            let arc = plan.arc;
            let n = plan.n;
            let hits = &plan.slots;
            let arena_at = |slot_idx: usize| -> &[(usize, f64)] {
                hits.get(slot_idx)
                    .and_then(|&h| arena.get(h))
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
            };
            if !foreign_only {
                for k in 0..n {
                    let (Some(&pt), Some(&id)) = (arc.canonical.get(k), arc.ids.get(k)) else {
                        continue;
                    };
                    for &(index, t) in arena_at(k) {
                        if t > 0.0 && t < 1.0 {
                            lists.entry(index).or_default().push((t, pt, id));
                        }
                        if is_own(index, *face) {
                            own.entry((index, *face)).or_default().push(pt);
                        }
                    }
                }
            }
            // runs: consecutive points on the same edge
            for k in 0..n.saturating_sub(1) {
                let ak = arena_at(k);
                let ak1 = arena_at(k + 1);
                if ak.is_empty() || ak1.is_empty() {
                    continue;
                }
                for &(index, t0) in ak {
                    if !ak1.iter().any(|(i, _)| *i == index) {
                        continue;
                    }
                    // a run starts here only if the previous point is off E
                    if k > 0 && arena_at(k - 1).iter().any(|(i, _)| *i == index) {
                        continue;
                    }
                    if is_own(index, *face) {
                        // E's own faces are counted whole below
                        continue;
                    }
                    let mut end = k + 1;
                    while end + 1 < n && arena_at(end + 1).iter().any(|(i, _)| *i == index) {
                        end += 1;
                    }
                    let t1 = arena_at(end)
                        .iter()
                        .find(|(i, _)| *i == index)
                        .map_or(t0, |(_, t)| *t);
                    copies.entry(index).or_default().push(EdgeCopy {
                        face: *face,
                        span: (t0.min(t1), t0.max(t1)),
                        carried: if foreign_only {
                            Vec::new()
                        } else {
                            arc.canonical
                                .get(k..=end)
                                .map(<[_]>::to_vec)
                                .unwrap_or_default()
                        },
                        producer: producer_of(arc),
                        at: Some((plan.arc_index, k, end)),
                    });
                }
            }
            // multi-edge foreign chains straddling an authored corner vertex
            if foreign_only {
                let mut k = 0usize;
                while k + 1 < n {
                    let ak = arena_at(k);
                    let ak1 = arena_at(k + 1);
                    let mut found_step: Option<(usize, usize, usize)> = None;
                    'pair: for &(idx_a, _) in ak {
                        if is_own(idx_a, *face) || ak1.iter().any(|(i, _)| *i == idx_a) {
                            continue;
                        }
                        for &(idx_b, _) in ak1 {
                            if idx_b == idx_a
                                || is_own(idx_b, *face)
                                || ak.iter().any(|(i, _)| *i == idx_b)
                            {
                                continue;
                            }
                            let (Some(&ca), Some(&cb)) = (curves.get(idx_a), curves.get(idx_b))
                            else {
                                continue;
                            };
                            if let Some(v_mid) = shared_vertex(ca.key, cb.key) {
                                if found_step.is_some() {
                                    // Two authored walks explain the same samples. Leave
                                    // the trace topology and its existing identities alone.
                                    found_step = None;
                                    break 'pair;
                                }
                                found_step = Some((idx_a, idx_b, v_mid));
                            }
                        }
                    }
                    let Some((idx_a, idx_b, v_mid)) = found_step else {
                        k += 1;
                        continue;
                    };
                    let mut k0 = k;
                    while k0 > 0 && arena_at(k0 - 1).iter().any(|(i, _)| *i == idx_a) {
                        k0 -= 1;
                    }
                    let mut edges: Vec<(usize, Option<usize>)> =
                        vec![(idx_a, Some(v_mid)), (idx_b, None)];
                    let mut cur = idx_b;
                    let mut k1 = k + 1;
                    loop {
                        while k1 + 1 < n && arena_at(k1 + 1).iter().any(|(i, _)| *i == cur) {
                            k1 += 1;
                        }
                        if k1 + 1 >= n {
                            break;
                        }
                        let next_hits = arena_at(k1 + 1);
                        let mut extended = None;
                        for &(idx_next, _) in next_hits {
                            if is_own(idx_next, *face)
                                || edges.iter().any(|&(e, _)| e == idx_next)
                                || arena_at(k1).iter().any(|(i, _)| *i == idx_next)
                            {
                                continue;
                            }
                            let (Some(&ccur), Some(&cnext)) =
                                (curves.get(cur), curves.get(idx_next))
                            else {
                                continue;
                            };
                            if let Some(vn) = shared_vertex(ccur.key, cnext.key) {
                                if edges
                                    .len()
                                    .checked_sub(2)
                                    .and_then(|idx| edges.get(idx))
                                    .is_some_and(|e| e.1 == Some(vn))
                                {
                                    continue;
                                }
                                if extended.is_some() {
                                    extended = None;
                                    break;
                                }
                                extended = Some((idx_next, vn));
                            }
                        }
                        let Some((idx_next, vn)) = extended else {
                            break;
                        };
                        if let Some(last) = edges.last_mut() {
                            last.1 = Some(vn);
                        }
                        edges.push((idx_next, None));
                        cur = idx_next;
                        k1 += 1;
                    }
                    chains.push(ForeignEdgeChain {
                        face: *face,
                        arc_index: plan.arc_index,
                        k0,
                        k1,
                        edges,
                    });
                    k = k1;
                }
            }
        }
        if !foreign_only {
            for ((index, face), points) in own {
                copies.entry(index).or_default().push(EdgeCopy {
                    face,
                    span: (0.0, 1.0),
                    carried: points,
                    producer: OWN,
                    at: None,
                });
            }
        }
        EdgeCopies {
            curves,
            lists,
            copies,
            chains,
        }
    }

    /// The edge's list merged by the edge's band, sorted by t, and the number
    /// of merged points that carried two different ids (two names for one
    /// point: an identity question, never resolved here; those are left out).
    fn merged(&self, index: usize) -> (Vec<(f64, [f64; 3], u64)>, usize) {
        let Some(curve) = self.curves.get(index) else {
            return (Vec::new(), 0);
        };
        let band = curve.band();
        let mut merged: Vec<(f64, [f64; 3], u64, bool)> = Vec::new();
        for &(t, p, id) in self.lists.get(&index).into_iter().flatten() {
            match merged.iter_mut().find(|q| dist(q.1, p) <= band) {
                Some(q) => {
                    if q.2 != id {
                        q.3 = true;
                    }
                }
                None => merged.push((t, p, id, false)),
            }
        }
        let conflicts = merged.iter().filter(|q| q.3).count();
        let mut out: Vec<(f64, [f64; 3], u64)> = merged
            .into_iter()
            .filter(|q| !q.3)
            .map(|q| (q.0, q.1, q.2))
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        (out, conflicts)
    }

    /// The list points strictly inside a copy's span (by the band in 3D)
    /// that the copy does not carry.
    fn missing(
        &self,
        curve: &EdgeCurve,
        merged: &[(f64, [f64; 3], u64)],
        copy: &EdgeCopy,
    ) -> Vec<(f64, [f64; 3], u64)> {
        let band = curve.band();
        let (t0, t1) = copy.span;
        let (e0, e1) = (curve.eval(t0), curve.eval(t1));
        merged
            .iter()
            .filter(|(t, p, _)| {
                *t > t0
                    && *t < t1
                    && dist(*p, e0) > band
                    && dist(*p, e1) > band
                    && !copy.carried.iter().any(|q| dist(*q, *p) <= band)
            })
            .copied()
            .collect()
    }
}

/// LOOK_SPLIT_TRACE=<hex id> (diagnostic only): the id whose edge-list
/// membership and own-face split decisions are printed.
fn split_trace_id() -> Option<u64> {
    let raw = std::env::var("LOOK_SPLIT_TRACE").ok()?;
    let id = u64::from_str_radix(raw.trim_start_matches("0x"), 16).ok()?;
    // a short number names a seed (`0x1b9` is seed 0x1b9)
    Some(if id < super::nassemble::LOCAL_ID_BASE {
        super::nassemble::SHARED_ID_BASE | id
    } else {
        id
    })
}

/// The pairing condition R3 checks, per authored edge: the edge's two own
/// faces (one leaf) split it at the same named points. Collects each own
/// face's named points on the edge (arc points within the band; curve
/// samples and spike tips are shape, not splits) and reports, for every edge
/// whose two faces disagree, the points only one face has and the positions
/// both have under different ids, by edge parameter, with the table's list.
/// Diagnostic only (LOOK_PAIR_EDGES=N prints N edges). Returns (edges with
/// two own faces checked, edges whose faces disagree).
pub(super) fn compare_own_copies(
    incidence: &Incidence,
    leaves: &[LeafSolid],
    lists: &EdgeLists,
    out: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    print: usize,
) -> (usize, usize) {
    let grid = incidence.curve_grid(leaves);
    let curves = &incidence.curves;
    let shape = |id: u64| {
        super::identity_census::id_kind(id) == 2
            || (0x5000_cc00_0000_0000..0x5000_d000_0000_0000).contains(&id)
    };
    // (edge index, face) -> id -> (t, point)
    // A face carries a point ON an edge where the face's arrangement will
    // split it: the point's uv lies on the face's side for that edge (the
    // arrangement's own test). The band version (LOOK_PAIR_BY_BAND=1) also
    // counts grazes no face splits at.
    let by_band = crate::boolean::diag::on("LOOK_PAIR_BY_BAND");
    type EdgeFacePointMap = BTreeMap<(usize, FaceKeyTuple), BTreeMap<u64, (f64, [f64; 3])>>;
    let mut on: EdgeFacePointMap = BTreeMap::new();
    for (face, arcs) in out {
        let region = incidence.region(*face);
        for arc in arcs {
            for (k, (id, p)) in arc.ids.iter().zip(&arc.canonical).enumerate() {
                if shape(*id) {
                    continue;
                }
                let hits: Vec<(usize, f64)> = if by_band {
                    grid.on_edges(curves, *p)
                } else {
                    let (Some(region), Some(uv)) = (region, arc.points.get(k)) else {
                        continue;
                    };
                    let corners = region.corners_uv();
                    region
                        .edges()
                        .iter()
                        .zip(
                            corners
                                .iter()
                                .copied()
                                .zip(corners.iter().copied().cycle().skip(1)),
                        )
                        .filter(|(_, (a, b))| {
                            super::float_cover::point_segment_gap_uv(*uv, *a, *b) <= UV_SIDE_GAP_TOL
                        })
                        .filter_map(|((key, _), _)| {
                            let index = *incidence.edges.get(key)?;
                            let curve = curves.get(index)?;
                            Some((index, curve.project(*p).t))
                        })
                        .collect()
                };
                for (index, t) in hits {
                    let Some(curve) = curves.get(index) else {
                        continue;
                    };
                    let own = curve.key.leaf == face.0
                        && curve.sides().iter().any(|side| side.face == face.1);
                    if !own
                        || dist(*p, curve.lo_point) <= curve.band()
                        || dist(*p, curve.hi_point) <= curve.band()
                    {
                        continue;
                    }
                    on.entry((index, *face)).or_default().insert(*id, (t, *p));
                }
            }
        }
    }
    // the edges the table cannot see: no curve, so no list and no check
    if print > 0 {
        for (key, why) in &incidence.refused {
            eprintln!("PAIRS refused edge={key:?} reason={why:?}");
        }
    }
    let (mut checked, mut differing, mut shown) = (0usize, 0usize, 0usize);
    for (index, curve) in curves.iter().enumerate() {
        let faces: Vec<(usize, u32)> = curve
            .sides()
            .iter()
            .map(|side| (curve.key.leaf, side.face))
            .collect();
        let &[f0, f1] = faces.as_slice() else {
            continue;
        };
        if f0 == f1 {
            continue;
        }
        checked += 1;
        let empty = BTreeMap::new();
        let a = on.get(&(index, f0)).unwrap_or(&empty);
        let b = on.get(&(index, f1)).unwrap_or(&empty);
        let band = curve.band();
        let mut only_a: Vec<(u64, f64)> = Vec::new();
        let mut only_b: Vec<(u64, f64)> = Vec::new();
        let mut renamed: Vec<(u64, u64, f64)> = Vec::new();
        for (id, (t, p)) in a {
            if b.contains_key(id) {
                continue;
            }
            match b.iter().find(|(_, (_, q))| dist(*p, *q) <= band) {
                Some((other, _)) => renamed.push((*id, *other, *t)),
                None => only_a.push((*id, *t)),
            }
        }
        for (id, (t, p)) in b {
            if a.contains_key(id) || a.iter().any(|(_, (_, q))| dist(*p, *q) <= band) {
                continue;
            }
            only_b.push((*id, *t));
        }
        if only_a.is_empty() && only_b.is_empty() && renamed.is_empty() {
            continue;
        }
        differing += 1;
        if shown < print {
            shown += 1;
            let list: Vec<(u64, f64)> = lists
                .points(curve.key)
                .iter()
                .filter(|q| !shape(q.id))
                .map(|q| (q.id, q.t))
                .collect();
            eprintln!(
                "PAIRS edge={:?} faces={:?}/{:?} only_first={:x?} only_second={:x?} renamed={:x?} list={:x?}",
                curve.key, f0, f1, only_a, only_b, renamed, list
            );
        }
    }
    (checked, differing)
}

/// Invariant I-K2 (incidence authority plan, section 6): every copy of an
/// authored edge carries exactly the edge's table list over its span. Checks
/// the final arcs (after every reconciler) and reports, per copy that
/// differs: list points it lacks (`missing`), points it carries on the edge
/// that the list does not name (`extra`), and list positions it carries
/// under another id (`renamed`). Diagnostic only (decides nothing): a
/// refusal's unpaired cells then arrive named by the table rule they break.
/// Returns (copies checked, copies differing).
pub(super) fn check_edge_copies(
    incidence: &Incidence,
    leaves: &[LeafSolid],
    lists: &EdgeLists,
    out: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    print: usize,
) -> (usize, usize) {
    let found = EdgeCopies::collect(incidence, leaves, out);
    let (mut checked, mut differing, mut shown) = (0usize, 0usize, 0usize);
    // curve samples (ordinals from SAMPLE_ORDINAL_BASE) are shape for
    // foreign copies, never split points: only NAMED points are compared
    let sample = |id: u64| (0x5000_cc00_0000_0000..0x5000_d000_0000_0000).contains(&id);
    for (index, copies) in &found.copies {
        let Some(&curve) = found.curves.get(*index) else {
            continue;
        };
        let band = curve.band();
        let list = lists.points(curve.key);
        for copy in copies {
            checked += 1;
            let (lo, hi) = copy.span;
            let inside = |p: [f64; 3]| {
                dist(p, curve.lo_point) > band && dist(p, curve.hi_point) > band && {
                    let t = curve.project(p).t;
                    t > lo && t < hi
                }
            };
            // the copy's points on the edge with their ids
            let mut carried: Vec<(u64, [f64; 3])> = Vec::new();
            if let Some((arc_index, k0, k1)) = copy.at {
                if let Some(arc) = out.get(&copy.face).and_then(|arcs| arcs.get(arc_index)) {
                    let end = k1.min(arc.ids.len().min(arc.canonical.len()).saturating_sub(1));
                    if let (Some(ids), Some(canon)) =
                        (arc.ids.get(k0..=end), arc.canonical.get(k0..=end))
                    {
                        carried.extend(ids.iter().copied().zip(canon.iter().copied()));
                    }
                }
            } else if let Some(arcs) = out.get(&copy.face) {
                for arc in arcs {
                    for (id, p) in arc.ids.iter().zip(&arc.canonical) {
                        if super::identity_census::id_kind(*id) != 2
                            && curve.project(*p).gap <= band
                        {
                            carried.push((*id, *p));
                        }
                    }
                }
            }
            let carried: Vec<(u64, [f64; 3])> =
                carried.into_iter().filter(|(_, p)| inside(*p)).collect();
            let mut missing = Vec::new();
            let mut renamed = Vec::new();
            for q in list
                .iter()
                .filter(|q| q.t > lo && q.t < hi && !sample(q.id))
            {
                match carried.iter().find(|(_, p)| dist(*p, q.point) <= band) {
                    None => missing.push(q.id),
                    Some((id, _)) if *id != q.id => renamed.push((*id, q.id)),
                    Some(_) => {}
                }
            }
            let extra: Vec<u64> = carried
                .iter()
                .filter(|(id, p)| {
                    // a sample-free interior trace point of a foreign run is
                    // shape, not a split: only NAMED shared points count
                    super::nassemble::is_shared_identity(*id)
                        && !list.iter().any(|q| dist(q.point, *p) <= band)
                })
                .map(|(id, _)| *id)
                .collect();
            if missing.is_empty() && extra.is_empty() && renamed.is_empty() {
                continue;
            }
            differing += 1;
            if shown < print {
                shown += 1;
                eprintln!(
                    "IK2 edge={:?} copy={:?} {} span=({:.4},{:.4}) list={} missing={:x?} extra={:x?} renamed={:x?}",
                    curve.key,
                    copy.face,
                    if copy.at.is_some() { "foreign" } else { "own" },
                    lo,
                    hi,
                    list.len(),
                    missing,
                    extra,
                    renamed
                );
            }
        }
    }
    // an own face of a listed edge that carries none of its points is no
    // copy above, and is the plainest violation: every point missing
    for (key, list) in lists.edges() {
        if list.iter().all(|q| sample(q.id)) {
            continue;
        }
        let Some(curve) = incidence.edge(*key) else {
            continue;
        };
        let index = found.curves.iter().position(|c| c.key == *key);
        for side in curve.sides() {
            let face = (key.leaf, side.face);
            let has_copy = index.is_some_and(|i| {
                found
                    .copies
                    .get(&i)
                    .is_some_and(|copies| copies.iter().any(|c| c.face == face && c.at.is_none()))
            });
            if has_copy {
                continue;
            }
            checked += 1;
            differing += 1;
            if shown < print {
                shown += 1;
                eprintln!(
                    "IK2 edge={key:?} copy={face:?} own span=(0,1) list={} missing={:x?} extra=[] renamed=[] (the face carries none)",
                    list.len(),
                    list.iter()
                        .filter(|q| !sample(q.id))
                        .map(|q| q.id)
                        .collect::<Vec<_>>()
                );
            }
        }
    }
    (checked, differing)
}

/// I-1 (one point): every final name's seeds, by their OWN model
/// points (not the class point), lie within the identity band of each other.
/// The final name is the seed class after the table's renames. Diagnostic:
/// always counted (`check.i1_class_over_band`), LOOK_CHECKS=N prints N.
/// Returns (names with two or more seeds, names over the band).
pub(super) fn check_class_diameters(
    seeds: &[super::float_trace::EdgeFaceSeed],
    ids: &BTreeMap<super::float_trace::SeedId, u64>,
    lists: &EdgeLists,
    print: usize,
) -> (usize, usize) {
    let mut by_name: BTreeMap<u64, Vec<[f64; 3]>> = BTreeMap::new();
    for seed in seeds {
        let Some(&class) = ids.get(&seed.id) else {
            continue;
        };
        let name = lists.renamed(class).map_or(class, |(winner, _)| winner);
        by_name.entry(name).or_default().push(seed.model);
    }
    let (mut multi, mut over, mut shown) = (0usize, 0usize, 0usize);
    for (name, points) in &by_name {
        if points.len() < 2 {
            continue;
        }
        multi += 1;
        let mut diameter = 0.0f64;
        for (i, p) in points.iter().enumerate() {
            let Some(rest) = points.get(i + 1..) else {
                continue;
            };
            for q in rest {
                diameter = diameter.max(dist(*p, *q));
            }
        }
        let band = same_point(points);
        if diameter > band {
            over += 1;
            super::witness::event("check", "i1_class_over_band"); // @witness(check.i1_class_over_band)
            if shown < print {
                shown += 1;
                eprintln!(
                    "CHECK I1 name={name:#x} seeds={} diameter={diameter:.3e} band={band:.3e}",
                    points.len()
                );
            }
        }
    }
    (multi, over)
}

/// Invariant I-5: an arc end whose uv lies on a side of its face (the
/// arrangement splits the side there) is a point of that side's edge in
/// the record: listed on it, an end of it (an authored vertex), or a
/// spike tip. A breach is an end the arrangement attaches to a side the
/// record knows nothing about. Always counted (`check.i5_end_unattached`);
/// `print` examples. Returns the breaches.
pub(super) fn check_end_attachment(
    incidence: &Incidence,
    lists: &EdgeLists,
    out: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    print: usize,
) -> usize {
    let is_tip = |id: u64| super::identity_census::id_kind(id) == 2;
    let (mut breaches, mut shown) = (0usize, 0usize);
    for (face, arcs) in out {
        let Some(region) = incidence.region(*face) else {
            continue;
        };
        let corners = region.corners_uv();
        for arc in arcs {
            let m = arc.ids.len();
            if m == 0 || arc.points.len() != m || arc.canonical.len() != m {
                continue;
            }
            let ends: &[usize] = if m == 1 { &[0] } else { &[0, m - 1] };
            for &k in ends {
                let (Some(&id), Some(&uv), Some(&p)) =
                    (arc.ids.get(k), arc.points.get(k), arc.canonical.get(k))
                else {
                    continue;
                };
                if is_tip(id) {
                    continue;
                }
                for (&(key, _), (&a, &b)) in region
                    .edges()
                    .iter()
                    .zip(corners.iter().zip(corners.iter().cycle().skip(1)))
                {
                    if super::float_cover::point_segment_gap_uv(uv, a, b) > UV_SIDE_GAP_TOL {
                        continue;
                    }
                    let Some(curve) = incidence.edge(key) else {
                        continue;
                    };
                    let at_end = dist(p, curve.lo_point) <= curve.band()
                        || dist(p, curve.hi_point) <= curve.band();
                    if at_end || lists.points(key).iter().any(|q| q.id == id) {
                        continue;
                    }
                    breaches += 1;
                    super::witness::event("check", "i5_end_unattached"); // @witness(check.i5_end_unattached)
                    if shown < print {
                        shown += 1;
                        eprintln!("CHECK I5 face={face:?} id={id:#x} edge={key:?} uv={uv:?}");
                    }
                }
            }
        }
    }
    breaches
}

/// Check I-2 (one place): on one face, a name placed at two uvs whose
/// images are not all its point is two vertices to the face arrangement.
/// Seam twins (every image is the point to rounding) and spike tips are not
/// counted. Always counted (`cover.one_name_two_places`), `print` examples.
/// Returns the number of (face, name) breaches.
pub(super) fn check_one_place(
    incidence: &Incidence,
    out: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    print: usize,
) -> usize {
    enum PlaceSlot {
        One([f64; 2], [f64; 3]),
        Many(Vec<([f64; 2], [f64; 3])>),
    }
    let (mut breaches, mut shown) = (0usize, 0usize);
    let mut places: rustc_hash::FxHashMap<u64, PlaceSlot> = rustc_hash::FxHashMap::default();
    for (face, arcs) in out {
        let Some(region) = incidence.region(*face) else {
            continue;
        };
        places.clear();
        for arc in arcs {
            if arc.ids.len() != arc.points.len() || arc.canonical.len() != arc.points.len() {
                continue;
            }
            for ((&id, &uv), &pt) in arc.ids.iter().zip(&arc.points).zip(&arc.canonical) {
                if super::identity_census::id_kind(id) == 2 {
                    continue;
                }
                let entry = (uv, pt);
                match places.entry(id) {
                    std::collections::hash_map::Entry::Vacant(slot) => {
                        slot.insert(PlaceSlot::One(entry.0, entry.1));
                    }
                    std::collections::hash_map::Entry::Occupied(mut slot) => match slot.get_mut() {
                        PlaceSlot::One(uv0, p0) => {
                            let first = (*uv0, *p0);
                            *slot.get_mut() = PlaceSlot::Many(vec![first, entry]);
                        }
                        PlaceSlot::Many(list) => list.push(entry),
                    },
                }
            }
        }
        for (&id, slot) in &places {
            let PlaceSlot::Many(list) = slot else {
                continue;
            };
            let Some(&(first, first_pt)) = list.first() else {
                continue;
            };
            let spread = list
                .iter()
                .map(|(uv, _)| ((uv[0] - first[0]).powi(2) + (uv[1] - first[1]).powi(2)).sqrt())
                .fold(0.0f64, f64::max);
            if spread <= 1.0e-12 {
                continue;
            }
            let worst = list
                .iter()
                .map(|(uv, p)| dist(arr(region.surface().subs(uv[0], uv[1])), *p))
                .fold(0.0f64, f64::max);
            if worst <= band_at(first_pt) {
                continue;
            }
            breaches += 1;
            super::witness::event("cover", "one_name_two_places"); // @witness(cover.one_name_two_places)
            if shown < print {
                shown += 1;
                eprintln!(
                    "TWOPLACES face={face:?} id={id:#x} places={} uv_spread={spread:.3e} worst_miss={worst:.3e}",
                    list.len()
                );
            }
        }
    }
    breaches
}

/// Foreign runs: a run of a face arc that lies along an authored edge (of
/// any leaf, the arc's own face not being one of the edge's) IS that edge
/// between the run's ends: its interior is replaced by the edge's table
/// list (named points and curve samples) strictly inside the run, in
/// order, at the host surface's exact inverse (hinted by the run, verified
/// to the band). Every copy of the curve then carries one point sequence,
/// the one the edge's own faces split at; a run whose points do not all
/// verify is left as traced, never partly replaced (marched and exact
/// points interleaved form two polylines between equal names).
/// Returns (runs replaced, runs left because a point did not verify).
pub(super) fn complete_foreign_runs(
    incidence: &Incidence,
    leaves: &[LeafSolid],
    lists: &EdgeLists,
    vertex_ids: &BTreeMap<(usize, usize), u64>,
    vertex_points: &BTreeMap<(usize, usize), [f64; 3]>,
    out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> (usize, usize) {
    super::witness::event("ran", "complete_foreign_runs"); // @witness(ran.complete_foreign_runs)
                                                           // A run belongs to the TRACE ARC, not to one copy of it: every copy of
                                                           // the arc (same trace ordinal, same point order) gets the same
                                                           // replacement, or none does; replacing one copy leaves its twin with the
                                                           // marched points and the two no longer pair.
                                                           // (ordinal, k0, k1, id at k0, id at k1) -> the list points strictly
                                                           // inside the run, in arc order
    type RunKey = (usize, usize, usize, u64, u64);
    let mut runs: BTreeMap<RunKey, Vec<(u64, [f64; 3])>> = BTreeMap::new();
    let lap_timing = super::diag::on("LOOK_TABLE_TIMING");
    let lap_clock = std::cell::Cell::new(std::time::Instant::now());
    let lap = |name: &'static str| {
        let started = lap_clock.get();
        if lap_timing {
            eprintln!(
                "PASSTIME foreign_runs:{name} {:.1} ms",
                started.elapsed().as_secs_f64() * 1e3
            );
        }
        super::dlog::timed("time", "foreign_runs", started)
            .text(|| name.to_string())
            .emit();
        lap_clock.set(std::time::Instant::now());
    };
    {
        let found = EdgeCopies::collect_foreign_only(incidence, leaves, out);
        lap("collect");
        for (index, copies) in &found.copies {
            let Some(&curve) = found.curves.get(*index) else {
                continue;
            };
            let band = curve.band();
            let list = lists.points(curve.key);
            for copy in copies {
                let Some((arc_index, k0, k1)) = copy.at else {
                    continue;
                };
                if k1 <= k0 {
                    continue;
                }
                let Some(arc) = out.get(&copy.face).and_then(|arcs| arcs.get(arc_index)) else {
                    continue;
                };
                let Some((ordinal, partner)) = arc.origin else {
                    super::witness::event("incidence", "foreign_run_without_origin_left"); // @witness(incidence.foreign_run_without_origin_left)
                    continue;
                };
                // The foreign-run rule by owner of the edge. A THIRD body's copy (the
                // arc crosses faces of two bodies and runs along an edge of neither's
                // partner) has no own-face copy for the border dropper to decide
                // differently, so it collapses within the band. When the edge belongs to
                // the arc's own partner face, the arc is that face's crossing near its
                // own edge and may be a real sliver within the band, which R4 keeps:
                // it collapses only when the run is the edge exactly (every run point
                // within 1e-9 of scale, or the exact edge on this copy's face), the same
                // answer the border dropper gives.
                if partner.0 == curve.key.leaf {
                    let Some(arc) = out.get(&copy.face).and_then(|arcs| arcs.get(arc_index)) else {
                        continue;
                    };
                    let exact = (k0..=k1).all(|k| {
                        arc.canonical
                            .get(k)
                            .is_some_and(|p| curve.project(*p).gap <= exact_at(&[*p]))
                    });
                    // The marched points are noisy along a coincident edge: the run IS the
                    // edge when the edge lies on this copy's face (exact geometry).
                    let on_exact_geometry = !exact
                        && arc.canonical.get(k0..=k1).is_some_and(|run| {
                            edge_lies_on_partner(incidence, curve, copy.face, run)
                        });
                    if !exact && !on_exact_geometry {
                        super::witness::event("incidence", "foreign_run_partner_owns_edge_left"); // @witness(incidence.foreign_run_partner_owns_edge_left)
                        continue;
                    }
                    super::witness::event("incidence", "foreign_run_partner_owns_edge_exact");
                    // @witness(incidence.foreign_run_partner_owns_edge_exact)
                }
                if arc.canonical.len() != arc.points.len() || arc.ids.len() != arc.points.len() {
                    continue;
                }
                let (Some(&p_k0), Some(&p_k1), Some(&id_k0), Some(&id_k1)) = (
                    arc.canonical.get(k0),
                    arc.canonical.get(k1),
                    arc.ids.get(k0),
                    arc.ids.get(k1),
                ) else {
                    continue;
                };
                let (ta, tb) = (curve.project(p_k0).t, curve.project(p_k1).t);
                let (lo, hi) = (ta.min(tb), ta.max(tb));
                let mut inner: Vec<(u64, [f64; 3])> = list
                    .iter()
                    .filter(|q| {
                        q.t > lo
                            && q.t < hi
                            && dist(q.point, p_k0) > band
                            && dist(q.point, p_k1) > band
                    })
                    .map(|q| (q.id, q.point))
                    .collect();
                if tb < ta {
                    inner.reverse();
                }
                runs.entry((ordinal, k0, k1, id_k0, id_k1)).or_insert(inner);
            }
        }
        for chain in &found.chains {
            let Some(arc) = out
                .get(&chain.face)
                .and_then(|arcs| arcs.get(chain.arc_index))
            else {
                continue;
            };
            let Some((ordinal, partner)) = arc.origin else {
                continue;
            };
            if arc.canonical.len() != arc.points.len()
                || arc.ids.len() != arc.points.len()
                || chain.k1 >= arc.canonical.len()
                || chain.k1 <= chain.k0
            {
                continue;
            }
            let (Some(&chain_p0), Some(&chain_p1), Some(&chain_id0), Some(&chain_id1)) = (
                arc.canonical.get(chain.k0),
                arc.canonical.get(chain.k1),
                arc.ids.get(chain.k0),
                arc.ids.get(chain.k1),
            ) else {
                continue;
            };
            let Some(&first_edge) = chain.edges.first() else {
                continue;
            };
            let Some(&first_curve) = found.curves.get(first_edge.0) else {
                continue;
            };
            let leaf = first_curve.key.leaf;
            if partner.0 == leaf {
                continue;
            }
            let Some(leaf_verts) = leaves.get(leaf).map(|l| l.boundary().vertices()) else {
                continue;
            };
            let vertex_entry = |v: usize| -> Option<(u64, [f64; 3])> {
                let pt = vertex_points
                    .get(&(leaf, v))
                    .copied()
                    .or_else(|| leaf_verts.get(v).copied())?;
                let id = vertex_ids
                    .get(&(leaf, v))
                    .copied()
                    .unwrap_or(((leaf as u64) << 32) | (v as u64));
                Some((id, pt))
            };
            let mut inner: Vec<(u64, [f64; 3])> = Vec::new();
            let mut prev_v: Option<(usize, [f64; 3])> = None;
            let mut chain_ok = true;
            for (pos, &(curve_idx, next_v)) in chain.edges.iter().enumerate() {
                let Some(&curve) = found.curves.get(curve_idx) else {
                    chain_ok = false;
                    break;
                };
                let band = curve.band();
                let list = lists.points(curve.key);
                let (t_start, start_pt) = if pos == 0 {
                    (curve.project(chain_p0).t, chain_p0)
                } else if let Some((pv, ppt)) = prev_v {
                    (if pv == curve.key.lo { 0.0 } else { 1.0 }, ppt)
                } else {
                    chain_ok = false;
                    break;
                };
                let (t_end, end_pt, corner_entry) = if let Some(nv) = next_v {
                    let Some((cid, cpt)) = vertex_entry(nv) else {
                        chain_ok = false;
                        break;
                    };
                    (
                        if nv == curve.key.lo { 0.0 } else { 1.0 },
                        cpt,
                        Some((nv, cid, cpt)),
                    )
                } else {
                    (curve.project(chain_p1).t, chain_p1, None)
                };
                let (lo, hi) = (t_start.min(t_end), t_start.max(t_end));
                let mut seg: Vec<(u64, [f64; 3])> = list
                    .iter()
                    .filter(|q| {
                        q.t > lo
                            && q.t < hi
                            && dist(q.point, start_pt) > band
                            && dist(q.point, end_pt) > band
                    })
                    .map(|q| (q.id, q.point))
                    .collect();
                if t_end < t_start {
                    seg.reverse();
                }
                inner.extend(seg);
                if let Some((nv, cid, cpt)) = corner_entry {
                    if dist(cpt, chain_p0) > band && dist(cpt, chain_p1) > band {
                        inner.push((cid, cpt));
                    }
                    prev_v = Some((nv, cpt));
                }
            }
            if chain_ok && !inner.is_empty() {
                runs.entry((ordinal, chain.k0, chain.k1, chain_id0, chain_id1))
                    .or_insert(inner);
            }
        }
    }
    lap("runs");
    let band_of = |p: [f64; 3]| band_at(p);
    // per copy (face, arc index): the runs to apply, each with its uvs
    type ArcRunPlan = (usize, usize, Vec<([f64; 2], u64, [f64; 3])>);
    type ArcRunPlanMap = BTreeMap<(FaceKeyTuple, usize), Vec<ArcRunPlan>>;
    let mut plans: ArcRunPlanMap = BTreeMap::new();
    let (mut replaced, mut left) = (0usize, 0usize);
    // The copies of each trace arc, in face order then arc order (the order a
    // scan of every arc of every face visits them), found once: a scan per
    // run was runs x arcs.
    type OrdinalCopyVec = Vec<(FaceKeyTuple, usize)>;
    let mut copies_of: BTreeMap<usize, OrdinalCopyVec> = BTreeMap::new();
    for (face, arcs) in out.iter() {
        for (arc_index, arc) in arcs.iter().enumerate() {
            if let Some((ordinal, _)) = arc.origin {
                copies_of
                    .entry(ordinal)
                    .or_default()
                    .push((*face, arc_index));
            }
        }
    }
    for ((ordinal, k0, k1, id0, id1), inner) in &runs {
        let mut staged = Vec::new();
        let mut ok = true;
        'copies: for &(face_key, arc_index) in copies_of.get(ordinal).into_iter().flatten() {
            let face = &face_key;
            let Some(arc) = out.get(face).and_then(|arcs| arcs.get(arc_index)) else {
                continue;
            };
            {
                if arc.origin.map(|o| o.0) != Some(*ordinal)
                    || arc.ids.get(*k0) != Some(id0)
                    || arc.ids.get(*k1) != Some(id1)
                    || arc.canonical.len() != arc.points.len()
                {
                    continue;
                }
                let Some(region) = incidence.region(*face) else {
                    ok = false;
                    break 'copies;
                };
                let Some(&pt_k0) = arc.points.get(*k0) else {
                    ok = false;
                    break 'copies;
                };
                let hint_at = |p: [f64; 3]| -> [f64; 2] {
                    (*k0..=*k1)
                        .filter_map(|idx| arc.canonical.get(idx).map(|&c| (idx, c)))
                        .min_by(|(_, ca), (_, cb)| dist(*ca, p).total_cmp(&dist(*cb, p)))
                        .and_then(|(idx, _)| arc.points.get(idx).copied())
                        .unwrap_or(pt_k0)
                };
                let mut replacement = Vec::with_capacity(inner.len());
                for (id, p) in inner {
                    let projection = region.project(*p, Some(hint_at(*p)));
                    if projection.gap > band_of(*p) {
                        ok = false;
                        break 'copies;
                    }
                    replacement.push((projection.uv, *id, *p));
                }
                staged.push(((*face, arc_index), replacement));
            }
        }
        if !ok || staged.is_empty() {
            left += 1;
            continue;
        }
        super::witness::event_by("incidence", "foreign_run_copies", staged.len() as u64); // @witness(incidence.foreign_run_copies)
        for (copy, replacement) in staged {
            plans.entry(copy).or_default().push((*k0, *k1, replacement));
        }
        replaced += 1;
    }
    lap("stage");
    for ((face, arc_index), mut list) in plans {
        let Some(arc) = out.get_mut(&face).and_then(|arcs| arcs.get_mut(arc_index)) else {
            continue;
        };
        // Drop verified runs strictly contained inside a wider verified run
        // (e.g. a multi-edge foreign chain supersedes its single-edge sub-runs),
        // then apply from the back so earlier indices stay valid.
        let spans: Vec<(usize, usize)> = list.iter().map(|&(k0, k1, _)| (k0, k1)).collect();
        list.retain(|&(k0, k1, _)| {
            !spans
                .iter()
                .any(|&(s0, s1)| s0 <= k0 && k1 <= s1 && (s0, s1) != (k0, k1))
        });
        list.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        let mut floor = usize::MAX;
        for (k0, k1, replacement) in list {
            if k1 > floor {
                continue;
            }
            floor = k0;
            let tail_ids = arc.ids.split_off(k1);
            let tail_points = arc.points.split_off(k1);
            let tail_canonical = arc.canonical.split_off(k1);
            arc.ids.truncate(k0 + 1);
            arc.points.truncate(k0 + 1);
            arc.canonical.truncate(k0 + 1);
            for (uv, id, p) in replacement {
                arc.ids.push(id);
                arc.points.push(uv);
                arc.canonical.push(p);
            }
            arc.ids.extend(tail_ids);
            arc.points.extend(tail_points);
            arc.canonical.extend(tail_canonical);
        }
    }
    lap("apply");
    (replaced, left)
}

/// P2/P4: the table's incidence rules for the points the trace put on face
/// arcs, applied once, right after the arcs are built and before any cover
/// pass. They replace the passes that each decided incidence with their own
/// tolerance (snap_arc_points_onto_corners: rounding; place_on_incident_sides:
/// 1e-6 uv; snap_dangling_ends_onto_shared_edges: 0.1 mm), so one face can no
/// longer split an edge where its neighbour does not.
/// (A) Vertex: an arc point within the band of an authored vertex of its own
///     face IS that vertex: it takes the vertex class's name and point on
///     every face, and the corner uv on the faces that have the corner (the
///     rule seed_vertex_renames applies to seeds, for every arc point). A
///     point within the band of two different vertices keeps its name.
/// (B) Edge: an arc END within the band of an edge of its own face, outside
///     the band of the edge's ends and of every list point, is a named point
///     of that edge: it joins the edge's list, so split_own_faces places it
///     on the edge and splits every face of the edge there.
/// Returns (points renamed to a vertex, ends added to an edge list).
pub(super) fn table_point_rules(
    incidence: &Incidence,
    leaves: &[LeafSolid],
    vertex_ids: &BTreeMap<(usize, usize), u64>,
    lists: &mut EdgeLists,
    out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> (usize, usize) {
    super::witness::event("ran", "table_point_rules"); // @witness(ran.table_point_rules)
    let is_tip = |id: u64| super::identity_census::id_kind(id) == 2;
    let vertex_class: rustc_hash::FxHashSet<u64> = vertex_ids.values().copied().collect();
    // Canonical coordinate per shared vertex class (lowest `(leaf, vertex)`
    // member), so Rule A assigns one coordinate to a vertex class regardless of
    // which leaf face triggers the rename.
    let mut class_canonical_point: rustc_hash::FxHashMap<u64, [f64; 3]> =
        rustc_hash::FxHashMap::default();
    for (&(leaf_idx, v_idx), &class_id) in vertex_ids {
        if let Some(&pt) = leaves
            .get(leaf_idx)
            .and_then(|l| l.boundary().vertices().get(v_idx))
        {
            class_canonical_point.entry(class_id).or_insert(pt);
        }
    }
    // (A) vertex rule: decide the renames over all faces first
    let mut rename: rustc_hash::FxHashMap<u64, Option<(u64, [f64; 3])>> =
        rustc_hash::FxHashMap::default();
    let mut corner_of: rustc_hash::FxHashMap<((usize, u32), u64), [f64; 2]> =
        rustc_hash::FxHashMap::default();
    let mut rule_a_considered = 0u64;
    for (face, arcs) in out.iter() {
        let (Some(region), Some(leaf)) = (incidence.region(*face), leaves.get(face.0)) else {
            continue;
        };
        let Some(authored) = leaf.boundary().faces().get(face.1 as usize) else {
            continue;
        };
        let vertices = leaf.boundary().vertices();
        let corners: Vec<(u64, [f64; 3], [f64; 2])> = authored
            .loop_()
            .iter()
            .zip(region.corners_uv())
            .filter_map(|(&v, uv)| {
                let class_id = *vertex_ids.get(&(face.0, v))?;
                let pt = class_canonical_point
                    .get(&class_id)
                    .copied()
                    .or_else(|| vertices.get(v).copied())?;
                Some((class_id, pt, *uv))
            })
            .collect();
        for (class, _, uv) in &corners {
            corner_of.insert((*face, *class), *uv);
        }
        for arc in arcs {
            for (id, p) in arc.ids.iter().zip(&arc.canonical) {
                // A seed class is a vertex only by the identity table's one
                // decision (already applied as a rename); rule A decides
                // the other arc points.
                if is_tip(*id)
                    || vertex_class.contains(id)
                    || super::identity_census::id_kind(*id) == 0
                {
                    continue;
                }
                rule_a_considered += 1;
                let band = if region.plane().is_some() {
                    exact_at(&[*p])
                } else {
                    band_at(*p)
                };
                let mut hit: Option<(u64, [f64; 3])> = None;
                let mut multi = false;
                for &(c_id, q, _) in &corners {
                    if dist(*p, q) <= band {
                        if hit.is_some() {
                            multi = true;
                            break;
                        }
                        hit = Some((c_id, q));
                    }
                }
                let decided = if multi {
                    None
                } else if let Some(one) = hit {
                    Some(one)
                } else {
                    continue;
                };
                match rename.get(id) {
                    None => {
                        rename.insert(*id, decided);
                    }
                    Some(Some((v, _))) if decided.map(|d| d.0) != Some(*v) => {
                        rename.insert(*id, None);
                    }
                    _ => {}
                }
            }
        }
    }
    if rule_a_considered > 0 {
        super::witness::event_by("considered", "table_rule_a", rule_a_considered);
        // @witness(considered.table_rule_a)
    }
    let mut renamed = 0usize;
    {
        for (face, arcs) in out.iter_mut() {
            for arc in arcs.iter_mut() {
                for k in 0..arc.ids.len() {
                    let Some(&old) = arc.ids.get(k) else {
                        continue;
                    };
                    let Some(Some((class, point))) = rename.get(&old).copied() else {
                        continue;
                    };
                    super::provenance::note(old, || {
                        format!("table rule A: is vertex {class:#x} (on face {face:?})")
                    });
                    if let Some(slot) = arc.ids.get_mut(k) {
                        *slot = class;
                    }
                    if let Some(c) = arc.canonical.get_mut(k) {
                        *c = point;
                    }
                    if let Some(slot) = arc.points.get_mut(k) {
                        if let Some(uv) = corner_of.get(&(*face, class)) {
                            *slot = *uv;
                        } else if let Some(uv) = incidence.place_uv(*face, *slot, point) {
                            // A face without the corner (the vertex lies on
                            // its side or interior) re-projects the uv.
                            *slot = uv;
                        }
                    }
                    renamed += 1;
                }
                // a rename can make neighbours one point
                let mut k = 1;
                while k < arc.ids.len() {
                    if arc.ids.len() > 2 && arc.ids.get(k) == arc.ids.get(k - 1) {
                        arc.ids.remove(k);
                        arc.points.remove(k);
                        if k < arc.canonical.len() {
                            arc.canonical.remove(k);
                        }
                    } else {
                        k += 1;
                    }
                }
            }
        }
    }
    // (B) edge rule: arc ends on an own edge join its list
    type FaceArcEntry<'a> = (&'a FaceKeyTuple, &'a Vec<super::float_cover::FaceArc>);
    let face_entries: Vec<FaceArcEntry<'_>> = out.iter().collect();
    let rule_b_per_face = super::contact::par_map(&face_entries, |&(face, arcs)| {
        super::witness::capture(|| {
            let mut local_adds: Vec<(EdgeKey, EdgePoint, f64, Evidence)> = Vec::new();
            let mut local_considered = 0u64;
            let Some(region) = incidence.region(*face) else {
                return (local_adds, local_considered);
            };
            let face_edges: Vec<(EdgeKey, &EdgeCurve)> = region
                .edges()
                .iter()
                .filter_map(|(key, _)| Some((*key, incidence.edge(*key)?)))
                .collect();
            let face_boxes: Vec<([f64; 3], [f64; 3])> =
                face_edges.iter().map(|(_, curve)| curve.bounds()).collect();
            let edge_grid = (face_edges.len() > 16).then(|| BoxGrid::new(face_boxes.clone()));
            let mut picks_buf: Vec<usize> = Vec::new();
            let mut prev_hints: Vec<(usize, f64)> = Vec::new();
            let mut curr_hints: Vec<(usize, f64)> = Vec::new();
            for arc in arcs {
                if arc.ids.is_empty() || arc.canonical.len() != arc.ids.len() {
                    continue;
                }
                let n = arc.ids.len();
                prev_hints.clear();
                let mut k = 0usize;
                while k < n {
                    let (Some(&id), Some(&p)) = (arc.ids.get(k), arc.canonical.get(k)) else {
                        k += 1;
                        continue;
                    };
                    let interior = k != 0 && k + 1 != n;
                    if is_tip(id) || vertex_class.contains(&id) {
                        prev_hints.clear();
                        k += 1;
                        continue;
                    }
                    picks_buf.clear();
                    if let Some(grid) = &edge_grid {
                        picks_buf.extend(grid.containing(p));
                    } else {
                        for (idx, &(lo, hi)) in face_boxes.iter().enumerate() {
                            if (lo[0]..=hi[0]).contains(&p[0])
                                && (lo[1]..=hi[1]).contains(&p[1])
                                && (lo[2]..=hi[2]).contains(&p[2])
                            {
                                picks_buf.push(idx);
                            }
                        }
                    }
                    curr_hints.clear();
                    for &pick in &picks_buf {
                        let Some((key, curve)) = face_edges.get(pick) else {
                            continue;
                        };
                        let curve = *curve;
                        local_considered += 1;
                        let band = curve.band();
                        let hint_t = prev_hints
                            .iter()
                            .find(|&&(p_idx, _)| p_idx == pick)
                            .map(|&(_, t)| t);
                        let projection = curve.project_hinted(p, hint_t);
                        if projection.gap > band {
                            continue;
                        }
                        curr_hints.push((pick, projection.t));
                        if interior
                            && arc.canonical.get(k - 1).is_some_and(|&prev_p| {
                                curve.project_hinted(prev_p, Some(projection.t)).gap <= band
                            })
                            && arc.canonical.get(k + 1).is_some_and(|&next_p| {
                                curve.project_hinted(next_p, Some(projection.t)).gap <= band
                            })
                        {
                            continue;
                        }
                        let on_own_side = arc.points.get(k).is_some_and(|uv| {
                            let corners = region.corners_uv();
                            region
                                .edges()
                                .iter()
                                .zip(
                                    corners
                                        .iter()
                                        .copied()
                                        .zip(corners.iter().copied().cycle().skip(1)),
                                )
                                .any(|((side_key, _), (a, b))| {
                                    side_key == key
                                        && super::float_cover::point_segment_gap_uv(*uv, a, b)
                                            <= UV_SIDE_GAP_TOL
                                })
                        });
                        let evidence = if on_own_side {
                            Evidence::Construction
                        } else if projection.gap > band {
                            continue;
                        } else {
                            match curve.certified_on(p, curve.exact()) {
                                super::enclosure::Decision::On { .. } => Evidence::Certified,
                                super::enclosure::Decision::Off { .. } => {
                                    super::witness::event("incidence", "rule_b_near_not_on"); // @witness(incidence.rule_b_near_not_on)
                                    continue;
                                }
                                super::enclosure::Decision::Unresolved { .. } => {
                                    super::witness::event("incidence", "rule_b_unresolved"); // @witness(incidence.rule_b_unresolved)
                                    continue;
                                }
                            }
                        };
                        let same = curve.exact();
                        let end_guard = if curve.is_straight() { same } else { band };
                        if projection.gap > band
                            || dist(p, curve.lo_point) <= end_guard
                            || dist(p, curve.hi_point) <= end_guard
                            || lists
                                .points(*key)
                                .iter()
                                .any(|q| q.id == id || dist(q.point, p) <= same)
                        {
                            continue;
                        }
                        super::provenance::note(id, || {
                            format!(
                                "table rule B: arc {} on own edge {key:?} at gap {:.3e} (band {band:.3e}), listed",
                                if interior { "interior touch" } else { "end" },
                                projection.gap
                            )
                        });
                        local_adds.push((
                            *key,
                            EdgePoint {
                                t: projection.t,
                                id,
                                point: p,
                            },
                            band,
                            evidence,
                        ));
                    }
                    std::mem::swap(&mut prev_hints, &mut curr_hints);
                    k += 1;
                }
            }
            (local_adds, local_considered)
        })
    });
    let mut adds: Vec<(EdgeKey, EdgePoint, f64, Evidence)> = Vec::new();
    let mut rule_b_considered = 0u64;
    for ((local_adds, local_considered), captured) in rule_b_per_face {
        super::witness::replay(&captured);
        rule_b_considered += local_considered;
        adds.extend(local_adds);
    }
    if rule_b_considered > 0 {
        super::witness::event_by("considered", "table_rule_b", rule_b_considered);
        // @witness(considered.table_rule_b)
    }
    let mut added = 0usize;
    for (key, point, band, evidence) in adds {
        if lists.add_point(key, point, band, evidence) {
            added += 1;
        }
    }
    // (C) Misnamed boundary end: an arc end whose uv lies ON a side of its
    // face (the arrangement splits the side there) but whose name's point is
    // outside the band of that side's edge was matched by the trace to a root
    // on another edge of the face. Keyed by `(ordinal, old_id, old_point)` so
    // split pieces and reversed arc copies stay aligned, and checked against
    // `lists.add_point` so an existing edge-list name is reused rather than
    // silently dropped.
    type FreshEdgePointEntry = (usize, u64, [f64; 3], u64, [f64; 3], f64);
    let mut fresh: Vec<FreshEdgePointEntry> = Vec::new();
    let mut serial = 0u64;
    for (face, arcs) in out.iter() {
        let Some(region) = incidence.region(*face) else {
            continue;
        };
        let corners = region.corners_uv();
        for arc in arcs {
            let Some((ordinal, _)) = arc.origin else {
                continue;
            };
            if arc.ids.len() < 2
                || arc.canonical.len() != arc.ids.len()
                || arc.points.len() != arc.ids.len()
            {
                continue;
            }
            for k in [0usize, arc.ids.len() - 1] {
                let (Some(&old_id), Some(&old_pt), Some(&uv)) =
                    (arc.ids.get(k), arc.canonical.get(k), arc.points.get(k))
                else {
                    continue;
                };
                if is_tip(old_id) || vertex_class.contains(&old_id) {
                    continue;
                }
                let Some(side) = corners
                    .iter()
                    .copied()
                    .zip(corners.iter().copied().cycle().skip(1))
                    .position(|(a, b)| {
                        super::float_cover::point_segment_gap_uv(uv, a, b) <= UV_SIDE_GAP_TOL
                    })
                else {
                    continue;
                };
                let Some((key, _)) = region.edges().get(side) else {
                    continue;
                };
                let Some(curve) = incidence.edge(*key) else {
                    continue;
                };
                let band = curve.band();
                if fresh.iter().any(|&(ord, oid, opt, _, _, _)| {
                    ord == ordinal && oid == old_id && dist(opt, old_pt) <= band
                }) {
                    continue;
                }
                let at = arr(region.surface().subs(uv[0], uv[1]));
                super::witness::event("considered", "table_rule_c"); // @witness(considered.table_rule_c)
                let named_off = curve.project(old_pt).gap > band;
                let exit_on = curve.project(at);
                let end_guard = if curve.is_straight() {
                    curve.exact()
                } else {
                    band
                };
                if !named_off
                    || exit_on.gap > band
                    || dist(at, curve.lo_point) <= end_guard
                    || dist(at, curve.hi_point) <= end_guard
                {
                    continue;
                }
                serial += 1;
                let candidate_id = super::nassemble::shared_arc_identity(0x00ee_0000 + serial, 1);
                let (named_gap, exit_gap) = (curve.project(old_pt).gap, exit_on.gap);
                let (id, resolved_at) = if lists.add_point(
                    *key,
                    EdgePoint {
                        t: exit_on.t,
                        id: candidate_id,
                        point: at,
                    },
                    band,
                    // the end's uv lies on this side: construction
                    Evidence::Construction,
                ) {
                    (candidate_id, at)
                } else if let Some(existing) = lists
                    .points(*key)
                    .iter()
                    .min_by(|a, b| dist(a.point, at).total_cmp(&dist(b.point, at)))
                    .filter(|q| dist(q.point, at) <= band)
                {
                    (existing.id, existing.point)
                } else {
                    continue;
                };
                super::provenance::note(old_id, || {
                    format!(
                        "table rule C: misnamed end on face {face:?} edge {key:?} (name {named_gap:.3e} off, exit {exit_gap:.3e}); renamed {id:#x}"
                    )
                });
                super::provenance::note(id, || {
                    format!("table rule C: new name for the exit of {old_id:#x} on edge {key:?}")
                });
                fresh.push((ordinal, old_id, old_pt, id, resolved_at, band));
                super::witness::event("incidence", "misnamed_boundary_end"); // @witness(incidence.misnamed_boundary_end)
            }
        }
    }
    if !fresh.is_empty() {
        for (copy_face, arcs) in out.iter_mut() {
            for arc in arcs.iter_mut() {
                let Some((ordinal, _)) = arc.origin else {
                    continue;
                };
                let n = arc.ids.len();
                if n < 2 || arc.canonical.len() != n {
                    continue;
                }
                for k in [0usize, n - 1] {
                    let (Some(&cur_id), Some(&cur_pt)) = (arc.ids.get(k), arc.canonical.get(k))
                    else {
                        continue;
                    };
                    if let Some(&(_, _, _, id, at, _)) =
                        fresh.iter().find(|&&(ord, oid, opt, _, _, band)| {
                            ord == ordinal && oid == cur_id && dist(opt, cur_pt) <= band
                        })
                    {
                        let face = *copy_face;
                        super::provenance::note(id, || {
                            format!("table rule C: copy on face {face:?} renamed from {cur_id:#x}")
                        });
                        if let Some(slot) = arc.ids.get_mut(k) {
                            *slot = id;
                        }
                        if let Some(slot) = arc.canonical.get_mut(k) {
                            *slot = at;
                        }
                        if let Some(slot) = arc.points.get_mut(k) {
                            if let Some(uv) = incidence.place_uv(face, *slot, at) {
                                *slot = uv;
                            }
                        }
                    }
                }
            }
        }
    }
    (renamed, added + fresh.len())
}

/// One point, one name, for arc ends: an arc END that coincides with a
/// named point of an edge list of its own face, on that edge, takes the
/// list's name and point on every face that carries it. The table names
/// list points (vertices, seeds, overlay nodes, samples) but not the ends
/// the trace gave arcs. An end matching two different list points is
/// ambiguous and keeps its name (counted).
/// Returns (ends renamed, ambiguous ends).
pub(super) fn join_arc_ends_to_lists(
    incidence: &Incidence,
    lists: &EdgeLists,
    out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> (usize, usize) {
    join_arc_ends_to_lists_only(incidence, lists, out, None)
}

/// [`join_arc_ends_to_lists`] restricted to the ids in `only` (W1's late
/// join of fresh exit names), or every id when `None`.
pub(super) fn join_arc_ends_to_lists_only(
    incidence: &Incidence,
    lists: &EdgeLists,
    out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    only: Option<&std::collections::BTreeSet<u64>>,
) -> (usize, usize) {
    super::witness::event("ran", "join_arc_ends_to_lists"); // @witness(ran.join_arc_ends_to_lists)
    let mut boxes: BTreeMap<EdgeKey, ([f64; 3], [f64; 3])> = BTreeMap::new();
    let listed: std::collections::BTreeSet<u64> = lists
        .edges()
        .flat_map(|(_, points)| points.iter().map(|q| q.id))
        .collect();
    let mut map: BTreeMap<u64, Option<(u64, [f64; 3])>> = BTreeMap::new();
    for (face, arcs) in out.iter() {
        let Some(region) = incidence.region(*face) else {
            continue;
        };
        // The face's edges once, and a grid over the
        // discovery boxes of those with list points (see table_point_rules).
        let face_edges: Vec<(EdgeKey, &EdgeCurve)> = region
            .edges()
            .iter()
            .filter_map(|(key, _)| Some((*key, incidence.edge(*key)?)))
            .collect();
        let face_boxes: Vec<([f64; 3], [f64; 3])> = face_edges
            .iter()
            .map(|(key, curve)| {
                if lists.points(*key).is_empty() {
                    ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3])
                } else {
                    *boxes.entry(curve.key).or_insert_with(|| curve.bounds())
                }
            })
            .collect();
        let edge_grid = (face_edges.len() > 16).then(|| BoxGrid::new(face_boxes.clone()));
        let mut picks_buf: Vec<usize> = Vec::new();
        for arc in arcs {
            if arc.ids.is_empty() || arc.canonical.len() != arc.ids.len() {
                continue;
            }
            let n = arc.ids.len();
            let mut k = 0usize;
            while k < n {
                let (Some(&id), Some(&at)) = (arc.ids.get(k), arc.canonical.get(k)) else {
                    k += 1;
                    continue;
                };
                if listed.contains(&id)
                    || super::identity_census::id_kind(id) == 2
                    || only.is_some_and(|only| !only.contains(&id))
                {
                    k += 1;
                    continue;
                }
                if k != 0 && k + 1 != n {
                    super::witness::event("considered", "join_interior_point"); // @witness(considered.join_interior_point)
                }
                // No list point, or outside the discovery box: no join.
                picks_buf.clear();
                if let Some(grid) = &edge_grid {
                    picks_buf.extend(grid.containing(at));
                } else {
                    for (idx, &(lo, hi)) in face_boxes.iter().enumerate() {
                        if (lo[0]..=hi[0]).contains(&at[0])
                            && (lo[1]..=hi[1]).contains(&at[1])
                            && (lo[2]..=hi[2]).contains(&at[2])
                        {
                            picks_buf.push(idx);
                        }
                    }
                }
                for &pick in &picks_buf {
                    let Some((key, curve)) = face_edges.get(pick) else {
                        continue;
                    };
                    let curve = *curve;
                    let points = lists.points(*key);
                    let band = curve.band();
                    let gap = curve.project(at).gap;
                    if gap > band {
                        continue;
                    }
                    // An interior point joins a list point only where its face's
                    // boundary meets it (exact, or uv on a side): renaming a graze
                    // would move it onto the edge (as rule B's interior case).
                    if k != 0 && k + 1 != n {
                        let exact = gap <= exact_at(&[at]);
                        let on_side = arc.points.get(k).is_some_and(|uv| {
                            let corners = region.corners_uv();
                            corners
                                .iter()
                                .copied()
                                .zip(corners.iter().copied().cycle().skip(1))
                                .any(|(a, b)| {
                                    super::float_cover::point_segment_gap_uv(*uv, a, b)
                                        <= UV_SIDE_GAP_TOL
                                })
                        });
                        if !exact && !on_side {
                            super::witness::event("incidence", "join_interior_graze_left"); // @witness(incidence.join_interior_graze_left)
                            continue;
                        }
                    }
                    // One name per point by coincidence, not proximity: an end takes a list
                    // point's name only when the two coincide exactly (1e-9 of scale). A
                    // different end within the band is a second point of the edge, listed by
                    // rule B under its own name.
                    let same = curve.exact();
                    for q in points.iter().filter(|q| dist(q.point, at) <= same) {
                        match map.get(&id) {
                            None => {
                                map.insert(id, Some((q.id, q.point)));
                            }
                            Some(Some((other, _))) if *other != q.id => {
                                map.insert(id, None);
                            }
                            _ => {}
                        }
                    }
                }
                k += 1;
            }
        }
    }
    let ambiguous = map.values().filter(|v| v.is_none()).count();
    let mut renamed = 0usize;
    for (face, arcs) in out.iter_mut() {
        for arc in arcs.iter_mut() {
            for k in 0..arc.ids.len() {
                let Some(&cur_id) = arc.ids.get(k) else {
                    continue;
                };
                if let Some(Some((id, point))) = map.get(&cur_id) {
                    if let Some(slot) = arc.ids.get_mut(k) {
                        *slot = *id;
                    }
                    if let Some(c) = arc.canonical.get_mut(k) {
                        *c = *point;
                    }
                    // The uv follows the point.
                    if let Some(slot) = arc.points.get_mut(k) {
                        if let Some(uv) = incidence.place_uv(*face, *slot, *point) {
                            *slot = uv;
                        }
                    }
                    renamed += 1;
                }
            }
        }
    }
    (renamed, ambiguous)
}

/// P2 step 3, the one own-face splitter (table mode): every
/// point of an edge's frozen list that some arc in the cover uses splits the
/// edge on each of its own faces that does not carry it yet, as a border
/// spike at the edge's exact side uv (the same parameter on every face of the
/// edge). Replaces the edge-point spikes, `share_edge_splits`,
/// `cross_leaf_edge_splits` and `overlay_border_splits`, which each split
/// own faces from their own list. Returns (added, unplaced).
pub(super) fn split_own_faces(
    incidence: &Incidence,
    lists: &mut EdgeLists,
    out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> (usize, usize) {
    super::witness::event("ran", "split_own_faces"); // @witness(ran.split_own_faces)
    let is_tip = |id: u64| super::identity_census::id_kind(id) == 2;
    let used: std::collections::BTreeSet<u64> = out
        .values()
        .flatten()
        .flat_map(|arc| arc.ids.iter().copied())
        .filter(|id| !is_tip(*id))
        .collect();
    // A traced arc that runs along an authored edge of its own face for part
    // of its length (a step face whose edge lies in the partner's coplanar
    // face, the arc leaving the edge at its vertex) carries points of that
    // edge. They join the edge's list, which owns the edge's vertex
    // sequence, so the phases below place them on the own face and split
    // every other face of the edge at the same parameters. On the edge means
    // certified within the edge's exact band, in a run of at least two such
    // points: a crossing is one point and is already a list point.
    let mut run_points: Vec<(EdgeKey, EdgePoint, f64)> = Vec::new();
    for (face, arcs) in out.iter() {
        let Some(region) = incidence.region(*face) else {
            continue;
        };
        for arc in arcs
            .iter()
            .filter(|arc| arc.origin.is_some() && arc.canonical.len() >= 3)
        {
            for (key, _) in region.edges() {
                let Some(curve) = incidence.edge(*key) else {
                    continue;
                };
                if curve.sides().len() < 2 {
                    continue;
                }
                let exact = curve.exact();
                let on: Vec<Option<f64>> = arc
                    .canonical
                    .iter()
                    .enumerate()
                    .map(|(k, p)| {
                        let projection = curve.project(*p);
                        if !(projection.gap <= exact
                            && projection.t > 1.0e-9
                            && projection.t < 1.0 - 1.0e-9)
                        {
                            return None;
                        }
                        let skip_thin_tangent = !curve.is_straight()
                            && arc.points.get(k).is_some_and(|&at| {
                                curve
                                    .sides()
                                    .iter()
                                    .filter(|s| s.face == face.1)
                                    .map(|s| s.uv(projection.t))
                                    .min_by(|a, b| {
                                        let da = (a[0] - at[0]).hypot(a[1] - at[1]);
                                        let db = (b[0] - at[0]).hypot(b[1] - at[1]);
                                        da.total_cmp(&db)
                                    })
                                    .is_some_and(|edge_uv| {
                                        off_edge_across_thin_metric(
                                            region,
                                            at,
                                            edge_uv,
                                            *p,
                                            curve.band(),
                                        )
                                    })
                            });
                        (!skip_thin_tangent).then_some(projection.t)
                    })
                    .collect();
                for (k, t) in on.iter().enumerate() {
                    let Some(t) = *t else {
                        continue;
                    };
                    let in_run = (k > 0 && on.get(k - 1).copied().flatten().is_some())
                        || on.get(k + 1).copied().flatten().is_some();
                    let (Some(&id), Some(&point)) = (arc.ids.get(k), arc.canonical.get(k)) else {
                        continue;
                    };
                    if !in_run || is_tip(id) {
                        continue;
                    }
                    run_points.push((*key, EdgePoint { t, id, point }, exact));
                }
            }
        }
    }
    let mut run_listed = 0u64;
    // A run point is interior to an arc lying along the border, which does
    // not split the border there: every face of the edge, the own face
    // included, takes a border split at it.
    let run_ids: std::collections::BTreeSet<u64> =
        run_points.iter().map(|(_, q, _)| q.id).collect();
    for (key, point, exact) in run_points {
        let Some(curve) = incidence.edge(key) else {
            continue;
        };
        match curve.certified_on(point.point, exact) {
            super::enclosure::Decision::On { .. } => {
                if lists.add_point(key, point, curve.band(), Evidence::Certified) {
                    run_listed += 1;
                }
            }
            _ => super::witness::event("incidence", "border_run_point_unresolved"), // @witness(incidence.border_run_point_unresolved)
        }
    }
    super::witness::event_by("incidence", "border_run_listed", run_listed); // @witness(incidence.border_run_listed)
                                                                            // Three phases, in this order: (1) place every carried list point at
                                                                            // its edge uv, (2) drop the arcs that then lie on their own face's
                                                                            // border, (3) spike every face of the edge that no longer carries the
                                                                            // point. Deciding "carries" before the drop leaves a face whose only
                                                                            // carrier was a border arc split nowhere (hypercar details face 2:258,
                                                                            // seed 0xd5; suspension_front face 13:301).
    let mut placed = 0usize;
    for (key, points) in lists.edges() {
        let Some(curve) = incidence.edge(*key) else {
            continue;
        };
        let curve_band = curve.band();
        let curve_exact = curve.exact();
        let curve_agree = curve.agreement();
        for q in points.iter().filter(|q| used.contains(&q.id)) {
            for side in curve.sides() {
                let face = (key.leaf, side.face);
                // The list places q ON this edge, so every face of the edge
                // that carries q carries it at the edge's own uv: an arc
                // point named q lying within the band of the edge but off it
                // in uv (corner m002 leaf 7: shared vertex 0x244 2.6e-4 off
                // edge 56-57, an arc end on face 26, a spike on face 27)
                // would leave one face split at q and its partner not.
                if let (Some(arcs), Some(region)) = (out.get_mut(&face), incidence.region(face)) {
                    let surface_band = if curve.is_straight() && region.plane().is_some() {
                        curve_exact
                    } else {
                        curve_band
                    };
                    let placed_band = if curve.is_straight() {
                        curve_exact.max(curve_agree)
                    } else {
                        curve_band
                    };
                    placed += place_on_edge(
                        arcs,
                        face,
                        q.id,
                        side.uv(q.t),
                        q.point,
                        region,
                        PlaceEdgeBands {
                            surface: surface_band,
                            placed: placed_band,
                            curved: !curve.is_straight(),
                        },
                    );
                }
            }
        }
    }
    super::witness::event_by("incidence", "list_point_placed", placed as u64); // @witness(incidence.list_point_placed)
    let dropped = drop_border_arcs(incidence, out);
    super::witness::event_by("incidence", "border_arc_dropped", dropped as u64); // @witness(incidence.border_arc_dropped)

    // Recompute `used` after dropping border-only arcs: a point (e.g. a table
    // sample) whose sole carrier was a dropped border arc has no surviving arc
    // on the foreign face, so spiking its own edge would subdivide one leaf
    // without the other. Points still carried by any surviving arc remain used.
    let used = if dropped > 0 {
        out.values()
            .flatten()
            .flat_map(|arc| arc.ids.iter().copied())
            .filter(|id| !is_tip(*id))
            .collect()
    } else {
        used
    };
    let mut splits: Vec<((usize, u32), super::float_cover::FaceArc)> = Vec::new();
    let mut unplaced = 0usize;
    let traced = split_trace_id();
    if let Some(id) = traced {
        for (key, points) in lists.edges() {
            if let Some(q) = points.iter().find(|q| q.id == id) {
                eprintln!(
                    "SPLITTRACE list edge={key:?} t={:.9} used={} sides={:?}",
                    q.t,
                    used.contains(&id),
                    incidence.edge(*key).map(|c| c
                        .sides()
                        .iter()
                        .map(|s| s.face)
                        .collect::<Vec<_>>())
                );
            }
        }
    }
    for (key, points) in lists.edges() {
        let Some(curve) = incidence.edge(*key) else {
            continue;
        };
        for q in points.iter().filter(|q| used.contains(&q.id)) {
            for side in curve.sides() {
                let face = (key.leaf, side.face);
                // Carried AT THIS EDGE: the face names q at the edge's own uv
                // (an arc point placed there in phase 1, or a border split). A
                // face that carries q only on another of its edges still needs
                // the split here: a point within the band of two edges of a
                // sub-band sliver (chassis leaf 4 face 1195, seed 0x329 2.8e-3
                // from vertex d, on edges e-d and f-d) splits both, and the
                // sub-band tip between them is a zero-area slit the cover drops.
                let at = side.uv(q.t);
                let here = |uv: &[f64; 2]| {
                    (uv[0] - at[0]).abs() <= 1.0e-9 && (uv[1] - at[1]).abs() <= 1.0e-9
                };
                let on_run = run_ids.contains(&q.id);
                let carries = out.get(&face).is_some_and(|arcs| {
                    arcs.iter().any(|arc| {
                        (!on_run || arc.is_border_split())
                            && arc
                                .ids
                                .iter()
                                .zip(&arc.points)
                                .any(|(id, uv)| *id == q.id && here(uv))
                    })
                }) || splits.iter().any(|(f, arc)| {
                    *f == face
                        && arc.ids.first() == Some(&q.id)
                        && arc.points.first().is_some_and(here)
                });
                if traced == Some(q.id) {
                    eprintln!("SPLITTRACE decide edge={key:?} face={face:?} carries={carries}");
                }
                if carries {
                    continue;
                }
                if incidence.region(face).is_none() {
                    unplaced += 1;
                    continue;
                }
                let uv = side.uv(q.t);
                let (a, b) = (side.uv(0.0), side.uv(1.0));
                let (sx, sy) = (b[0] - a[0], b[1] - a[1]);
                let length = (sx * sx + sy * sy).sqrt();
                if !length.gt(&0.0) {
                    unplaced += 1;
                    continue;
                }
                {
                    let (q_id, q_t) = (q.id, q.t);
                    super::provenance::note(q_id, || {
                        format!(
                            "split_own_faces: border split on face {face:?} edge {key:?} at t {q_t:.6}"
                        )
                    });
                }
                splits.push((
                    face,
                    super::float_cover::FaceArc::border_split(uv, q.id, q.point),
                ));
            }
        }
    }
    let added = splits.len();
    for (face, arc) in splits {
        out.entry(face).or_default().push(arc);
    }
    (added, unplaced)
}

/// Incidence by provenance: whether a point with no construction on `curve`
/// (a seed of another edge, an overlay node of another side, a vertex of
/// another leaf) is a point of it. Decided by the certified predicate
/// against the edge's exact band (1e-9 of scale), never by the identity
/// band: `Some(Certified)` on, `None` off or undecided (an undecided
/// candidate is counted by the caller, I-6).
fn incident_elsewhere(curve: &EdgeCurve, point: [f64; 3]) -> Result<Evidence, bool> {
    match curve.certified_on(point, curve.exact()) {
        super::enclosure::Decision::On { .. } => Ok(Evidence::Certified),
        super::enclosure::Decision::Off { .. } => Err(false),
        super::enclosure::Decision::Unresolved { .. } => {
            super::witness::event("incidence", "certified_on_edge_unresolved"); // @witness(incidence.certified_on_edge_unresolved)
            Err(true)
        }
    }
}

/// Whether two edge curves cross transversally at a point within
/// `a.exact().max(b.exact())` of `near`, certified on the exact curves (the
/// edge-edge predicate over a window of each curve around `near`). A computed
/// root on one edge lies on the other only to the solver's accuracy; the
/// crossing of the exact edges is the reason it is a point of both. Nearly
/// parallel windows give no crossing reason.
fn edges_cross_near(a: &EdgeCurve, b: &EdgeCurve, near: [f64; 3]) -> bool {
    use super::enclosure::{curves_meet, Decision, FaceEncloser, SideCurve};
    const W: f64 = 2.0 / 256.0;
    let window = |c: &EdgeCurve| -> Option<([f64; 2], [f64; 2], [f64; 3])> {
        let t = c.project(near).t;
        let (t0, t1) = ((t - W).max(0.0), (t + W).min(1.0));
        let side = c.primary_side()?;
        let (p0, p1) = (c.eval(t0), c.eval(t1));
        Some((
            side.uv(t0),
            side.uv(t1),
            [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]],
        ))
    };
    let (Some((a0, a1, da)), Some((b0, b1, db))) = (window(a), window(b)) else {
        return false;
    };
    let cross = [
        da[1] * db[2] - da[2] * db[1],
        da[2] * db[0] - da[0] * db[2],
        da[0] * db[1] - da[1] * db[0],
    ];
    let norm = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if !(norm(da) > 0.0 && norm(db) > 0.0) || norm(cross) < 1.0e-3 * norm(da) * norm(db) {
        return false;
    }
    let (Some(ea), Some(eb)) = (
        a.encloser
            .get_or_init(|| FaceEncloser::new(a.surface.nurbs()))
            .as_ref(),
        b.encloser
            .get_or_init(|| FaceEncloser::new(b.surface.nurbs()))
            .as_ref(),
    ) else {
        return false;
    };
    let sa = SideCurve {
        encloser: ea,
        surface: a.surface.nurbs(),
        a: a0,
        b: a1,
    };
    let sb = SideCurve {
        encloser: eb,
        surface: b.surface.nurbs(),
        a: b0,
        b: b1,
    };
    let exact = a.exact().max(b.exact());
    let (decision, at) = curves_meet(&sa, &sb, exact);
    matches!(decision, Decision::On { .. }) && dist(at, near) <= exact
}

/// Whether `p` lies in `curve`'s discovery box (cached per edge).
/// Which of a set of boxes contain a point, through a uniform grid over
/// their union: [`BoxGrid::containing`] returns exactly the indices whose box
/// contains the point (closed bounds), in ascending order, as a scan of every
/// box would.
pub(super) struct BoxGrid {
    boxes: Vec<([f64; 3], [f64; 3])>,
    origin: [f64; 3],
    cell: f64,
    cells: std::collections::HashMap<[i64; 3], Vec<usize>>,
    /// Boxes spanning too many cells (or not finite): tested on every query.
    always: Vec<usize>,
}

impl BoxGrid {
    pub(super) fn new(boxes: Vec<([f64; 3], [f64; 3])>) -> Self {
        let mut origin = [f64::INFINITY; 3];
        let mut far = [f64::NEG_INFINITY; 3];
        for (lo, hi) in &boxes {
            for (((o, f), &l), &h) in origin
                .iter_mut()
                .zip(far.iter_mut())
                .zip(lo.iter())
                .zip(hi.iter())
            {
                if l.is_finite() && h.is_finite() {
                    *o = o.min(l);
                    *f = f.max(h);
                }
            }
        }
        let extent = far
            .iter()
            .zip(origin.iter())
            .map(|(&f, &o)| f - o)
            .filter(|e| e.is_finite())
            .fold(0.0f64, f64::max);
        let cell = extent / (boxes.len() as f64).cbrt().max(1.0);
        let mut grid = BoxGrid {
            boxes,
            origin,
            cell,
            cells: std::collections::HashMap::new(),
            always: Vec::new(),
        };
        for index in 0..grid.boxes.len() {
            let Some(&(lo, hi)) = grid.boxes.get(index) else {
                continue;
            };
            let (a, b) = (grid.key(lo), grid.key(hi));
            let spans = match (a, b) {
                (Some(a), Some(b)) if grid.cell > 0.0 => Some(
                    (b[0].saturating_sub(a[0]).saturating_add(1))
                        .saturating_mul(b[1].saturating_sub(a[1]).saturating_add(1))
                        .saturating_mul(b[2].saturating_sub(a[2]).saturating_add(1)),
                )
                .filter(|count| (1..=512).contains(count))
                .map(|_| (a, b)),
                _ => None,
            };
            let Some((a, b)) = spans else {
                grid.always.push(index);
                continue;
            };
            for x in a[0]..=b[0] {
                for y in a[1]..=b[1] {
                    for z in a[2]..=b[2] {
                        grid.cells.entry([x, y, z]).or_default().push(index);
                    }
                }
            }
        }
        grid
    }

    fn key(&self, p: [f64; 3]) -> Option<[i64; 3]> {
        let bin = |v: f64, orig: f64| -> Option<i64> {
            let x = ((v - orig) / self.cell).floor();
            x.is_finite().then_some(x as i64)
        };
        Some([
            bin(p[0], self.origin[0])?,
            bin(p[1], self.origin[1])?,
            bin(p[2], self.origin[2])?,
        ])
    }

    pub(super) fn containing(&self, p: [f64; 3]) -> Vec<usize> {
        let inside = |index: &usize| {
            self.boxes
                .get(*index)
                .is_some_and(|&(lo, hi)| aabb_contains(p, lo, hi))
        };
        let mut out: Vec<usize> = self.always.iter().copied().filter(inside).collect();
        // (p - origin) / cell rounds monotonically in p, so a point inside a
        // box keys into a cell the box was registered in.
        if let Some(key) = self.key(p).filter(|_| self.cell > 0.0) {
            out.extend(
                self.cells
                    .get(&key)
                    .into_iter()
                    .flatten()
                    .filter(|i| inside(i)),
            );
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// How a run of arc points lies along an edge curve (invariant I-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum RunGrade {
    /// Some point is outside the band (or a chord sags beyond the table's
    /// chord tolerance): not the edge.
    Off,
    /// Within the band but not exact: real thin geometry under the near-band
    /// policy, preserved in every stage.
    Snapped,
    /// Every point on the curve to 1e-9 of the edge's scale (the chord
    /// authority's tight band, `chord_cuts`): the run IS the edge.
    Exact,
}

/// The one answer to "is this run that edge", read by the border dropper,
/// the foreign-run rule and (through the same exact band) the
/// border-chord authority, so geometry between two thresholds never gets
/// two answers. Chord midpoints are tested against `max(band,
/// SAMPLE_SAG)`: a polyline along a curved edge sags between exact
/// points.
pub(super) fn run_is_edge(curve: &EdgeCurve, points: &[[f64; 3]]) -> RunGrade {
    if points.len() < 2 {
        return RunGrade::Off;
    }
    let band = curve.band();
    let exact = band * 1.0e-3;
    let mut grade = RunGrade::Exact;
    for p in points {
        if !curve.may_reach(*p) {
            return RunGrade::Off;
        }
        let gap = curve.project(*p).gap;
        if gap > band {
            return RunGrade::Off;
        }
        if gap > exact {
            grade = RunGrade::Snapped;
        }
    }
    for (&p0, &p1) in points.iter().zip(points.iter().skip(1)) {
        let mid = [
            (p0[0] + p1[0]) / 2.0,
            (p0[1] + p1[1]) / 2.0,
            (p0[2] + p1[2]) / 2.0,
        ];
        // Straight edges have zero curvature sag; curved edges allow bounded
        // chord sag relative to segment length so shallow crescents are not
        // misclassified as authored edges.
        let sag_limit = if curve.is_straight() {
            band
        } else {
            band.max(SAMPLE_SAG.min(CURVED_CHORD_SAG_RATIO * dist(p0, p1)))
        };
        if curve.project(mid).gap > sag_limit {
            return RunGrade::Off;
        }
    }
    grade
}

/// Re-grades a run whose marched points are Snapped, on exact geometry:
/// the edge curve itself, sampled over the run's parameter range (17
/// points, ends included), tested on the partner face's surface with the
/// certified predicate against the edge's exact band. Marching along a
/// coincident edge is ill-conditioned, so the marched points carry
/// numerical noise well above the exact band; whether the edge lies on the
/// partner surface is the geometric question. `true`: every sample On and
/// inside the partner's trim. A sample-wise certificate, not one for the
/// whole curve segment (witness `run_regraded_on_partner`).
fn edge_lies_on_partner(
    incidence: &Incidence,
    curve: &EdgeCurve,
    partner: (usize, u32),
    run: &[[f64; 3]],
) -> bool {
    if run.len() < 2 {
        return false;
    }
    let Some(region) = incidence.region(partner) else {
        return false;
    };
    let exact = curve.exact();
    // A run can be the edge only if it starts and ends ON the edge. An arc
    // shorter than the band that departs from the edge lies within the band
    // of it everywhere, yet its far end is off the edge: it is a curve of
    // its own, not a stretch of the edge.
    let (Some(&first), Some(&last)) = (run.first(), run.last()) else {
        return false;
    };
    let on = |p: [f64; 3]| {
        matches!(
            curve.certified_on(p, exact),
            super::enclosure::Decision::On { .. }
        )
    };
    if !on(first) || !on(last) {
        return false;
    }
    let (t0, t1) = (curve.project(first).t, curve.project(last).t);
    const SAMPLES: usize = 16;
    for k in 0..=SAMPLES {
        let t = t0 + (t1 - t0) * k as f64 / SAMPLES as f64;
        match region.certified_on_surface(curve.eval(t), exact) {
            Some((super::enclosure::Decision::On { .. }, true)) => {}
            _ => return false,
        }
    }
    super::witness::event("incidence", "run_regraded_on_partner"); // @witness(incidence.run_regraded_on_partner)
    true
}

/// Drops every arc of a face that lies, point for point, within the band of
/// one of that face's own authored edges: it splits nothing there (the edge
/// already bounds the face, split at the same list points on both its
/// faces), and kept as an interior arc it encloses a zero-area sliver with
/// the edge (suspension_rear m000 face 0:376: trace arc 0x29-0x81 along the
/// edge to face 0:433, the cell used three times). The arc's copy on the
/// other leaf's face is a real split there and stays. Spikes (a tip id) are
/// never dropped. Returns the number of arcs dropped.
fn drop_border_arcs(
    incidence: &Incidence,
    out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> usize {
    let is_tip = |id: u64| super::identity_census::id_kind(id) == 2;
    let mut dropped = 0;
    for (face, arcs) in out.iter_mut() {
        let Some(region) = incidence.region(*face) else {
            continue;
        };
        let curves: Vec<&EdgeCurve> = region
            .edges()
            .iter()
            .filter_map(|(key, _)| incidence.edge(*key))
            .collect();
        if curves.is_empty() {
            continue;
        }
        let before = arcs.len();
        arcs.retain(|arc| {
            if arc.canonical.len() < 2 || arc.ids.iter().any(|id| is_tip(*id)) {
                return true;
            }
            // The one run predicate decides: only an Exact run is the edge; a
            // Snapped run is kept as a thin strip, unless the exact edge lies on the
            // partner face.
            !curves.iter().any(|curve| {
                let grade = run_is_edge(curve, &arc.canonical);
                if grade == RunGrade::Snapped {
                    // the marched points are noisy; decide on the edge
                    if let Some((_, partner)) = arc.origin {
                        if edge_lies_on_partner(incidence, curve, partner, &arc.canonical) {
                            return true;
                        }
                    }
                    super::witness::event("incidence", "border_arc_snapped_kept");
                    // @witness(incidence.border_arc_snapped_kept)
                }
                grade == RunGrade::Exact
            })
        });
        dropped += before - arcs.len();
    }
    dropped
}

fn region_uv_box(region: &FaceRegion) -> Option<([f64; 2], [f64; 2], f64)> {
    let corners = region.corners_uv();
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for &c in corners {
        aabb_2d_expand(&mut lo, &mut hi, c);
    }
    let diag = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2)).sqrt();
    (diag > 0.0 && diag.is_finite()).then_some((lo, hi, diag))
}

/// Returns `true` when `at` lies significantly inside `region` along a
/// sub-band thin direction relative to `edge_uv` (`||∂S/∂v|| <= edge_band`)
/// while `edge_uv` is strictly farther from `point` than `at` (e.g. a
/// tangent-graze sample diverging across an anisotropic thin wall).
fn off_edge_across_thin_metric(
    region: &FaceRegion,
    at: [f64; 2],
    edge_uv: [f64; 2],
    point: [f64; 3],
    edge_band: f64,
) -> bool {
    const REL_UV_GUARD: f64 = 1.0e-3; // H-3: dimensionless chart-width fraction guard
    const METRIC_PROBE_FRAC: f64 = 0.125; // H-3: dimensionless central-difference half-step
    let Some((lo, hi, _)) = region_uv_box(region) else {
        return false;
    };
    let span = [hi[0] - lo[0], hi[1] - lo[1]];
    let rel_u = if span[0] > 0.0 {
        (at[0] - edge_uv[0]).abs() / span[0]
    } else {
        0.0
    };
    let rel_v = if span[1] > 0.0 {
        (at[1] - edge_uv[1]).abs() / span[1]
    } else {
        0.0
    };
    let rel_step = rel_u.hypot(rel_v);
    if !rel_step.gt(&REL_UV_GUARD) {
        return false;
    }
    let mid = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
    let step_scale = 0.5 / METRIC_PROBE_FRAC;
    let chord_u = step_scale
        * dist(
            arr(region
                .surface()
                .subs(mid[0] - METRIC_PROBE_FRAC * span[0], mid[1])),
            arr(region
                .surface()
                .subs(mid[0] + METRIC_PROBE_FRAC * span[0], mid[1])),
        );
    let chord_v = step_scale
        * dist(
            arr(region
                .surface()
                .subs(mid[0], mid[1] - METRIC_PROBE_FRAC * span[1])),
            arr(region
                .surface()
                .subs(mid[0], mid[1] + METRIC_PROBE_FRAC * span[1])),
        );
    let dir_span = (rel_u * chord_u).hypot(rel_v * chord_v) / rel_step;
    if !dir_span.le(&edge_band) {
        return false;
    }
    let at_gap = dist(arr(region.surface().subs(at[0], at[1])), point);
    let edge_gap = dist(arr(region.surface().subs(edge_uv[0], edge_uv[1])), point);
    edge_gap > at_gap
}

/// Distance and curvature bands used by [`place_on_edge`].
#[derive(Clone, Copy)]
struct PlaceEdgeBands {
    surface: f64,
    placed: f64,
    curved: bool,
}

/// Moves every arc point named `id` on one face onto the edge position `uv`
/// (3D `point`) when it is the same place: within `bands.surface` of the edge
/// point in 3D, nearer than a quarter of the face's uv diagonal (so the twin of
/// a seam vertex, the same 3D point at the other side of the chart, stays), and
/// whose destination edge uv evaluates within `bands.placed` of `point`.
/// Returns the number of points moved.
fn place_on_edge(
    arcs: &mut [super::float_cover::FaceArc],
    face: (usize, u32),
    id: u64,
    uv: [f64; 2],
    point: [f64; 3],
    region: &FaceRegion,
    bands: PlaceEdgeBands,
) -> usize {
    let Some((_, _, diag)) = region_uv_box(region) else {
        return 0;
    };
    let mut moved = 0;
    for arc in arcs.iter_mut() {
        for k in 0..arc.ids.len() {
            if arc.ids.get(k).copied() != Some(id) || arc.points.get(k).copied() == Some(uv) {
                continue;
            }
            let Some(&at) = arc.points.get(k) else {
                continue;
            };
            let gap = ((at[0] - uv[0]).powi(2) + (at[1] - uv[1]).powi(2)).sqrt();
            let surface_gap = dist(arr(region.surface().subs(at[0], at[1])), point);
            if gap > 0.25 * diag || surface_gap > bands.surface {
                continue;
            }
            // Also verify the destination edge uv evaluates within `bands.placed`
            // of `point` so a non-incident list point is never pulled onto an
            // unrelated straight edge or across an exact planar cap boundary.
            let placed_gap = dist(arr(region.surface().subs(uv[0], uv[1])), point);
            if placed_gap > bands.placed {
                continue;
            }
            if bands.curved && off_edge_across_thin_metric(region, at, uv, point, bands.surface) {
                continue;
            }
            if super::dlog::on() || super::provenance::on() {
                super::dlog::record("cover", "place_on_edge")
                    .outcome("moved")
                    .id(id)
                    .face(face)
                    .gap(placed_gap, "band", bands.placed)
                    .point(point)
                    .text(|| {
                        format!(
                            "uv {at:?} -> {uv:?} (uv step {gap:.3e}; old uv {surface_gap:.3e} from the point)"
                        )
                    })
                    .emit();
            }
            if let Some(slot) = arc.points.get_mut(k) {
                *slot = uv;
            }
            if let Some(slot) = arc.canonical.get_mut(k) {
                *slot = point;
            }
            moved += 1;
        }
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use truck_base::cgmath64::Vector4;
    use truck_geometry::prelude::NurbsSurface;

    #[test]
    fn golden_section_matches_evaluating_every_probe() {
        let plain = |mut lo: f64, mut hi: f64, steps: usize, gap: &dyn Fn(f64) -> f64| {
            let phi = 0.5 * (5.0f64.sqrt() - 1.0);
            for _ in 0..steps {
                let (x1, x2) = (hi - phi * (hi - lo), lo + phi * (hi - lo));
                if gap(x1) <= gap(x2) {
                    hi = x2;
                } else {
                    lo = x1;
                }
            }
            (lo, hi)
        };
        let mut state = 0x7a3c_9e15_d2b4_6f01u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        for case in 0..2000 {
            let k = (next() * 64.0).floor();
            let (lo, hi) = (((k - 1.0) / 64.0).max(0.0), ((k + 1.0) / 64.0).min(1.0));
            let target = next();
            let wiggle = next() * 40.0;
            let gap = move |t: f64| match case % 3 {
                0 => (t - target).powi(2),
                1 => (t - target).powi(2) + 1.0e-3 * (t * wiggle).sin(),
                _ => ((t - target) * 1.0e6).round().abs(), // plateaus: ties
            };
            for steps in [60usize, 80, 90] {
                let (a, b) = golden_section(lo, hi, steps, &gap);
                let (c, d) = plain(lo, hi, steps, &gap);
                assert_eq!((a.to_bits(), b.to_bits()), (c.to_bits(), d.to_bits()));
            }
        }
    }

    #[test]
    fn first_least_sample_picks_the_sample_min_by_picks() -> Result<(), String> {
        type GapFn<'a> = Box<dyn Fn(f64) -> f64 + 'a>;
        let gaps: Vec<GapFn<'_>> = vec![
            Box::new(|t: f64| (t - 0.3).powi(2)),
            Box::new(|t: f64| ((t * 7.0).sin() + 1.0).floor()), // ties
            Box::new(|t: f64| if t > 0.5 { f64::NAN } else { 1.0 - t }),
            Box::new(|_| 2.0),
            Box::new(|t: f64| if t == 0.25 { -0.0 } else { 0.0 }),
        ];
        for gap in &gaps {
            for samples in [1usize, 7, 64] {
                let step = 1.0 / samples as f64;
                let expected = (0..=samples)
                    .map(|k| k as f64 * step)
                    .min_by(|x, y| gap(*x).total_cmp(&gap(*y)))
                    .ok_or_else(|| String::from("non-empty"))?;
                assert_eq!(
                    first_least_sample(samples, gap).to_bits(),
                    expected.to_bits()
                );
            }
        }
        Ok(())
    }

    #[test]
    fn an_edge_point_matches_its_own_name_and_an_exact_twin_anywhere_in_the_band() {
        let at = |t: f64, id: u64, x: f64| EdgePoint {
            t,
            id,
            point: [x, 0.0, 0.0],
        };
        let merged = vec![at(0.0, 1, 0.0), at(0.1, 2, 0.05), at(0.2, 3, 0.08)];
        let candidates = [0, 1, 2];
        let exact = |gap: f64| gap <= 1.0e-9;
        // Its own name is the second candidate, not the first.
        let own = band_match(&merged, &candidates, at(0.1, 2, 0.05), &exact);
        assert_eq!(own.map(|q| q.id), Some(2));
        // An exact twin under another name is the third candidate.
        let twin = band_match(&merged, &candidates, at(0.2, 9, 0.08), &exact);
        assert_eq!(twin.map(|q| q.id), Some(3));
        // Nothing exact: the first candidate is reported.
        let near = band_match(&merged, &candidates, at(0.2, 9, 0.07), &exact);
        assert_eq!(near.map(|q| q.id), Some(1));
    }

    #[test]
    fn the_sample_box_of_an_arc_past_half_a_turn_holds_the_whole_arc() {
        // A 340 degree arc of radius 10: its chord is short, nine samples
        // miss its bulge between them by up to 0.7.
        let arc = |t: f64| {
            let angle = t * 340.0_f64.to_radians();
            [10.0 * angle.cos(), 10.0 * angle.sin(), 0.0]
        };
        let samples: Vec<[f64; 3]> = (0..=8).map(|k| arc(k as f64 / 8.0)).collect();
        let chord = dist(arc(0.0), arc(1.0));
        let (lo, hi) = sample_box(&samples, 0.01 * chord);
        for k in 0..=1000 {
            let p = arc(k as f64 / 1000.0);
            assert!(
                p.iter()
                    .zip(lo.iter())
                    .zip(hi.iter())
                    .all(|((&pv, &lv), &hv)| pv >= lv && pv <= hv),
                "{p:?} outside {lo:?}..{hi:?}"
            );
        }
    }

    #[test]
    fn curve_grid_finds_an_edge_spanning_the_whole_model() -> Result<(), String> {
        // A sheared box whose side edges run along the model's space
        // diagonal: each side edge's box covers every grid cell, more than
        // any cell list holds.
        use super::super::nary::{CarrierClass, LeafBoundary};
        let base = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ];
        let mut corners: Vec<[f64; 3]> = base.to_vec();
        corners.extend(
            base.iter()
                .map(|p| [p[0] + 100.0, p[1] + 100.0, p[2] + 100.0]),
        );
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let boundary = LeafBoundary::from_parts(
            corners,
            quads
                .iter()
                .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
                .collect(),
        )
        .ok_or_else(|| String::from("the sheared box is closed and oriented"))?;
        let leaves = vec![LeafSolid::from_boundary(0, boundary)];
        let incidence = Incidence::build(&leaves);
        let curves: Vec<EdgeCurve> = incidence.edge_curves().cloned().collect();
        let grid = incidence.curve_grid(&leaves);
        assert_eq!(curves.len(), 12, "every box edge has a curve");
        for (index, curve) in curves.iter().enumerate() {
            for step in 1..8 {
                let s = step as f64 / 8.0;
                let p = [
                    curve.lo_point[0] + s * (curve.hi_point[0] - curve.lo_point[0]),
                    curve.lo_point[1] + s * (curve.hi_point[1] - curve.lo_point[1]),
                    curve.lo_point[2] + s * (curve.hi_point[2] - curve.lo_point[2]),
                ];
                let found = grid.on_edges(&curves, p);
                assert!(
                    found.iter().any(|&(i, _)| i == index),
                    "edge {index} not found at {p:?}: {found:?}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn box_grid_finds_exactly_the_boxes_a_scan_finds() {
        // A deterministic spread of boxes (small, long, flat, degenerate,
        // empty), queried at points on their corners, faces and outside.
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut boxes = Vec::new();
        for i in 0..400 {
            let lo = [next() * 100.0, next() * 100.0, next() * 100.0];
            let size = match i % 5 {
                0 => [next(), next(), next()],
                1 => [next() * 90.0, next(), next()],
                2 => [next() * 30.0, next() * 30.0, 0.0],
                3 => [0.0, 0.0, 0.0],
                _ => [next() * 5.0, next() * 5.0, next() * 5.0],
            };
            boxes.push((lo, [lo[0] + size[0], lo[1] + size[1], lo[2] + size[2]]));
        }
        boxes.push(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]));
        let grid = BoxGrid::new(boxes.clone());
        let mut queries: Vec<[f64; 3]> = Vec::new();
        for (lo, hi) in boxes.iter().take(400) {
            queries.push(*lo);
            queries.push(*hi);
            queries.push([lo[0], hi[1], lo[2]]);
        }
        for _ in 0..2000 {
            queries.push([
                next() * 110.0 - 5.0,
                next() * 110.0 - 5.0,
                next() * 110.0 - 5.0,
            ]);
        }
        for p in queries {
            let scan: Vec<usize> = boxes
                .iter()
                .enumerate()
                .filter(|(_, (blo, bhi))| {
                    p.iter()
                        .zip(blo.iter())
                        .zip(bhi.iter())
                        .all(|((&pv, &lv), &hv)| pv >= lv && pv <= hv)
                })
                .map(|(i, _)| i)
                .collect();
            assert_eq!(grid.containing(p), scan, "at {p:?}");
        }
    }

    fn x0_seed(lo: usize, model: [f64; 3]) -> super::super::float_trace::EdgeFaceSeed {
        super::super::float_trace::EdgeFaceSeed {
            id: super::super::float_trace::SeedId {
                edge_leaf: 0,
                edge_lo: lo,
                edge_hi: lo + 1,
                other_leaf: 1,
                other_face: 0,
                root: 0,
            },
            tau: 0.5,
            model,
            uv_incident: Vec::new(),
            uv_other: [0.0, 0.0],
            edge_side_gap: 0.0,
            broadphase_miss: false,
            other_crossed: true,
        }
    }

    #[test]
    fn check_i1_counts_a_name_whose_seeds_span_more_than_the_band() -> Result<(), String> {
        // band at |x| ~ 1000 is 1e-6 * 1001 ~ 1e-3
        let seeds = vec![
            x0_seed(0, [1000.0, 0.0, 0.0]),
            x0_seed(2, [1000.0, 2.0e-3, 0.0]),
            x0_seed(4, [1000.0, 0.0, 5.0e-4]),
        ];
        let lists = EdgeLists::default();
        // all three under one name: 2e-3 > band
        let mut ids = BTreeMap::new();
        for seed in &seeds {
            ids.insert(seed.id, 7u64);
        }
        assert_eq!(check_class_diameters(&seeds, &ids, &lists, 0), (1, 1));
        // the far seed under its own name: within band
        let second = seeds
            .get(1)
            .ok_or_else(|| String::from("check_i1 expects 3 seeds"))?;
        ids.insert(second.id, 8u64);
        assert_eq!(check_class_diameters(&seeds, &ids, &lists, 0), (1, 0));
        Ok(())
    }

    #[test]
    fn check_i2_counts_a_name_at_two_places_of_one_face() -> Result<(), String> {
        use super::super::float_cover::FaceArc;
        let leaves = vec![stacked_box(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0])?];
        let incidence = Incidence::build(&leaves);
        let face = (0usize, 0u32);
        let region = incidence
            .region(face)
            .ok_or_else(|| String::from("box face 0 has a region"))?;
        let at = |uv: [f64; 2]| arr(region.surface().subs(uv[0], uv[1]));
        let p = at([0.3, 0.4]);
        let q = at([0.6, 0.7]);
        let arc = |uv: [f64; 2], point: [f64; 3]| FaceArc {
            points: vec![uv, [0.9, 0.9]],
            ids: vec![0x4000_0000_0000_0007, 0x5000_0000_0001_0001],
            canonical: vec![point, at([0.9, 0.9])],
            ..FaceArc::default()
        };
        let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        // one name, one place: no breach
        out.insert(face, vec![arc([0.3, 0.4], p), arc([0.3, 0.4], p)]);
        assert_eq!(check_one_place(&incidence, &out, 0), 0);
        // the same name at a second uv whose image is not its point: a breach
        out.insert(face, vec![arc([0.3, 0.4], p), arc([0.6, 0.7], p)]);
        assert_eq!(check_one_place(&incidence, &out, 0), 1);
        let _ = q;
        Ok(())
    }

    #[test]
    fn check_i5_counts_an_end_on_a_side_the_record_does_not_list() -> Result<(), String> {
        use super::super::float_cover::FaceArc;
        let leaves = vec![stacked_box(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0])?];
        let incidence = Incidence::build(&leaves);
        let face = (0usize, 0u32);
        let region = incidence
            .region(face)
            .ok_or_else(|| String::from("box face 0 has a region"))?;
        let corners = region.corners_uv().to_vec();
        let key = region
            .edges()
            .first()
            .ok_or_else(|| String::from("side 0 edge"))?
            .0;
        let curve = incidence
            .edge(key)
            .ok_or_else(|| String::from("side 0 has a curve"))?;
        // an end at the middle of side 0, the other end inside the face
        let c0 = corners
            .first()
            .copied()
            .ok_or_else(|| String::from("corner 0"))?;
        let c1 = corners
            .get(1)
            .copied()
            .ok_or_else(|| String::from("corner 1"))?;
        let uv = [0.5 * (c0[0] + c1[0]), 0.5 * (c0[1] + c1[1])];
        let at = |uv: [f64; 2]| arr(region.surface().subs(uv[0], uv[1]));
        let id = 0x4000_0000_0000_0011u64;
        let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        out.insert(
            face,
            vec![FaceArc {
                points: vec![uv, [0.5, 0.5]],
                ids: vec![id, 0x5000_0000_0001_0001],
                canonical: vec![at(uv), at([0.5, 0.5])],
                ..FaceArc::default()
            }],
        );
        let mut lists = EdgeLists::default();
        // the record does not list the end on side 0's edge: a breach
        assert_eq!(check_end_attachment(&incidence, &lists, &out, 0), 1);
        // listed there (by construction): no breach
        let t = curve.project(at(uv)).t;
        assert!(lists.add_point(
            key,
            EdgePoint {
                t,
                id,
                point: at(uv),
            },
            curve.band(),
            Evidence::Construction,
        ));
        assert_eq!(check_end_attachment(&incidence, &lists, &out, 0), 0);
        assert_eq!(lists.evidence(key, id), Some(Evidence::Construction));
        Ok(())
    }

    #[test]
    fn add_point_keeps_a_snapped_neighbour_and_merges_an_exact_one() -> Result<(), String> {
        let leaves = vec![stacked_box(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0])?];
        let incidence = Incidence::build(&leaves);
        let region = incidence
            .region((0, 0))
            .ok_or_else(|| String::from("box face 0 has a region"))?;
        let key = region
            .edges()
            .first()
            .ok_or_else(|| String::from("side 0 edge"))?
            .0;
        let curve = incidence
            .edge(key)
            .ok_or_else(|| String::from("side 0 has a curve"))?;
        let p = curve.eval(0.5);
        let mut lists = EdgeLists::default();
        let point = |id: u64, at: [f64; 3]| EdgePoint {
            t: curve.project(at).t,
            id,
            point: at,
        };
        assert!(lists.add_point(key, point(1, p), curve.band(), Evidence::Construction));
        // a second name half a band along the edge: Snapped, a second point
        let q = curve.eval(0.5 + 0.5 * curve.band() / dist(curve.eval(0.0), curve.eval(1.0)));
        let kept = lists.add_point(key, point(2, q), curve.band(), Evidence::Construction);
        // a third name at the first point exactly: the same point, refused
        let merged = !lists.add_point(key, point(3, p), curve.band(), Evidence::Construction);
        assert!(kept, "a Snapped neighbour is a second point of the edge");
        assert!(merged, "an exactly coincident point is not added twice");
        Ok(())
    }

    use truck_geometry::prelude::{BSplineSurface, KnotVec};

    /// The exact quarter-cylinder band: u around (rational quadratic quarter
    /// circle of radius r in the y-z plane), v along x in [0, len].
    fn quarter_band(r: f64, len: f64) -> NurbsSurface<Vector4> {
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let ring = [
            [0.0, r, 0.0, 1.0],
            [0.0, r * w, r * w, w],
            [0.0, 0.0, r, 1.0],
        ];
        let control: Vec<Vec<Vector4>> = ring
            .iter()
            .map(|c| {
                vec![
                    Vector4::new(c[0], c[1], c[2], c[3]),
                    Vector4::new(len * c[3], c[1], c[2], c[3]),
                ]
            })
            .collect();
        NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(2), KnotVec::bezier_knot(1)),
            control,
        ))
    }

    fn arc_curve(r: f64) -> (NurbsSurface<Vector4>, impl Fn(f64) -> [f64; 3]) {
        let surface = quarter_band(r, 10.0);
        let s = surface.clone();
        // the v = 0 side: the quarter circle in x = 0
        let eval = move |t: f64| arr(s.subs(t, 0.0));
        (surface, eval)
    }

    #[test]
    fn vertices_on_another_leafs_face_are_promoted_and_only_those() -> Result<(), String> {
        // box 1 stands on box 0's top face: its four bottom corners lie on
        // that face (inside its trim), nothing of box 0 touches box 1
        let leaves = vec![
            stacked_box(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])?,
            stacked_box(1, [0.25, 0.25, 1.0], [0.75, 0.75, 2.0])?,
        ];
        let found = vertices_on_other_leaves(&leaves);
        let expected: std::collections::BTreeSet<(usize, usize)> = (0..4).map(|v| (1, v)).collect();
        assert_eq!(found, expected);
        Ok(())
    }

    #[test]
    fn vertices_on_other_leaves_rejects_sub_band_offset_outside_face_and_edge() -> Result<(), String>
    {
        let gap = 1.0e-6_f64; // H-3: sub-band micron clearance matching rad+1e-06 / corner_through
        let leaves = vec![
            stacked_box(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0])?,
            stacked_box(1, [0.25, 0.25, 10.0 + gap], [0.75, 0.75, 11.0])?,
            stacked_box(2, [10.0 + gap, 4.0, 0.0], [11.0, 6.0, 6.0])?,
        ];
        let found = with_leaves_extent(&leaves, || vertices_on_other_leaves(&leaves));
        assert!(
            found.is_empty(),
            "disjoint vertices at 1 um clearance must not be falsely promoted across band: {found:?}"
        );
        Ok(())
    }

    fn stacked_box(leaf: usize, lo: [f64; 3], hi: [f64; 3]) -> Result<LeafSolid, String> {
        use super::super::nary::{CarrierClass, LeafBoundary};
        let corners = [
            [lo[0], lo[1], lo[2]],
            [hi[0], lo[1], lo[2]],
            [hi[0], hi[1], lo[2]],
            [lo[0], hi[1], lo[2]],
            [lo[0], lo[1], hi[2]],
            [hi[0], lo[1], hi[2]],
            [hi[0], hi[1], hi[2]],
            [lo[0], hi[1], hi[2]],
        ];
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let boundary = LeafBoundary::from_parts(
            corners.to_vec(),
            quads
                .iter()
                .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
                .collect(),
        )
        .ok_or_else(|| String::from("the synthetic box is closed and oriented"))?;
        Ok(LeafSolid::from_boundary(leaf as u64, boundary))
    }

    /// The copy census can fail: box 1 stands on box 0's top face, so box 1's
    /// bottom edge 0-1 ((2,2,10)-(8,2,10)) has a foreign copy on face 0:1.
    /// Box 1's own side face 2 carries a split at x = 3.5; the host copy
    /// that skips it is one missing foreign split, the one that carries it
    /// is none.
    #[test]
    fn copy_census_counts_a_split_missing_on_a_foreign_copy() -> Result<(), String> {
        use super::super::float_cover::FaceArc;
        let leaves = vec![
            stacked_box(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0])?,
            stacked_box(1, [2.0, 2.0, 10.0], [8.0, 8.0, 20.0])?,
        ];
        let incidence = Incidence::build(&leaves);
        assert!(incidence.edge(EdgeKey::new(1, 0, 1)).is_some());
        let (a, x, b) = (
            0x4000_0000_0000_0001u64,
            0x4000_0000_0000_0002,
            0x4000_0000_0000_0003,
        );
        let host = |carry: bool| {
            let mut points = vec![[2.0, 2.0, 10.0]];
            let mut ids = vec![a];
            if carry {
                points.push([3.5, 2.0, 10.0]);
                ids.push(x);
            }
            points.push([8.0, 2.0, 10.0]);
            ids.push(b);
            FaceArc {
                points: points.iter().map(|p| [p[0] / 10.0, p[1] / 10.0]).collect(),
                ids,
                canonical: points,
                origin: Some((7, (1, 0))),
                ..FaceArc::default()
            }
        };
        let spike = FaceArc {
            points: vec![[0.25, 0.0], [0.25, 1.0e-6]],
            ids: vec![x, 0x5000_00d0_0000_0001],
            canonical: vec![[3.5, 2.0, 10.0], [3.5, 2.0 + 1.0e-3, 10.0]],
            ..FaceArc::default()
        };
        for (carry, expected) in [(false, "missing_foreign=1 "), (true, "missing_foreign=0 ")] {
            let mut fin: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
            fin.entry((0, 1)).or_default().push(host(carry));
            fin.entry((1, 2)).or_default().push(spike.clone());
            let line = edge_copy_census(&incidence, &leaves, &fin);
            assert!(line.contains(expected), "carry={carry}: {line}");
        }
        Ok(())
    }

    /// The frozen list names a foreign authored vertex inside an edge: box
    /// 1's corner (5, 0, 10) lies inside box 0's top edge (0,0,10)-(10,0,10)
    /// (vertices 4-5), at t = 0.5, under the vertex's class id.
    #[test]
    fn a_rename_cycle_merges_to_the_lowest_id_instead_of_swapping() {
        let mut lists = EdgeLists::default();
        let (a, b) = (0x4000_0000_0000_006c_u64, 0x4000_0000_0000_01e3_u64);
        lists.renames.insert(b, (a, [0.0; 3]));
        lists.renames.insert(a, (b, [1.0; 3]));
        assert_eq!(lists.renamed(a), None, "the lowest id keeps its name");
        assert_eq!(lists.renamed(b).map(|r| r.0), Some(a));
        assert_eq!(
            lists.renamed(b).map(|r| r.1.map(f64::to_bits)),
            Some([0.0_f64; 3].map(f64::to_bits))
        );
    }

    #[test]
    fn pair_check_reports_one_sided_splits_and_is_silent_when_both_faces_agree(
    ) -> Result<(), String> {
        use super::super::float_cover::FaceArc;
        let leaves = vec![
            stacked_box(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0])?,
            stacked_box(1, [5.0, 0.0, 10.0], [15.0, 10.0, 20.0])?,
        ];
        let incidence = Incidence::build(&leaves);
        let (vertex_ids, vertex_points) =
            super::super::identity_table::authored_vertex_classes(&leaves);
        let lists = EdgeLists::build(
            &incidence,
            &leaves,
            &EdgeListsBuildInput {
                seeds: &[],
                seed_ids: &BTreeMap::new(),
                seed_models: &BTreeMap::new(),
                vertex_ids: &vertex_ids,
                vertex_points: &vertex_points,
                sampled: &BTreeMap::new(),
                overlay_nodes: None,
                hints: None,
                at_vertex: None,
            },
        );
        let key = EdgeKey::new(0, 4, 5);
        let &q = lists
            .points(key)
            .first()
            .ok_or_else(|| String::from("list point 0"))?;
        let faces: Vec<(usize, u32)> = incidence
            .edge(key)
            .ok_or_else(|| String::from("edge 0:4-5 exists"))?
            .sides()
            .iter()
            .map(|s| (0, s.face))
            .collect();
        // each face places the edge point at ITS uv of the point (the check
        // reads the face's side, as the arrangement does): one shared uv for
        // both faces was not a real configuration
        let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        for &face in &faces {
            let region = incidence
                .region(face)
                .ok_or_else(|| format!("region missing for {face:?}"))?;
            out.insert(
                face,
                vec![FaceArc {
                    points: vec![region.project(q.point, None).uv, [0.5, 0.5]],
                    ids: vec![q.id, 0x5000_0000_0001_0001],
                    canonical: vec![q.point, [5.0, 5.0, 10.0]],
                    ..FaceArc::default()
                }],
            );
        }
        assert_eq!(
            compare_own_copies(&incidence, &leaves, &lists, &out, 0).1,
            0
        );
        let &face1 = faces.get(1).ok_or_else(|| String::from("face 1"))?;
        out.insert(face1, Vec::new());
        assert_eq!(
            compare_own_copies(&incidence, &leaves, &lists, &out, 0).1,
            1
        );
        Ok(())
    }

    #[test]
    fn ik2_flags_a_face_of_an_edge_that_lacks_the_list_point_and_passes_one_that_carries_it(
    ) -> Result<(), String> {
        use super::super::float_cover::FaceArc;
        let leaves = vec![
            stacked_box(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0])?,
            stacked_box(1, [5.0, 0.0, 10.0], [15.0, 10.0, 20.0])?,
        ];
        let incidence = Incidence::build(&leaves);
        let (vertex_ids, vertex_points) =
            super::super::identity_table::authored_vertex_classes(&leaves);
        let lists = EdgeLists::build(
            &incidence,
            &leaves,
            &EdgeListsBuildInput {
                seeds: &[],
                seed_ids: &BTreeMap::new(),
                seed_models: &BTreeMap::new(),
                vertex_ids: &vertex_ids,
                vertex_points: &vertex_points,
                sampled: &BTreeMap::new(),
                overlay_nodes: None,
                hints: None,
                at_vertex: None,
            },
        );
        let key = EdgeKey::new(0, 4, 5);
        let &q = lists
            .points(key)
            .first()
            .ok_or_else(|| String::from("list point 0"))?;
        let faces: Vec<(usize, u32)> = incidence
            .edge(key)
            .ok_or_else(|| String::from("edge 0:4-5 exists"))?
            .sides()
            .iter()
            .map(|s| (0, s.face))
            .collect();
        assert_eq!(faces.len(), 2);
        let carrying = || FaceArc {
            points: vec![[0.0, 0.0], [0.5, 0.5]],
            ids: vec![q.id, 0x5000_0000_0001_0001],
            canonical: vec![q.point, [5.0, 5.0, 10.0]],
            ..FaceArc::default()
        };
        // both faces carry the point: no violation on this edge
        let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        for face in &faces {
            out.insert(*face, vec![carrying()]);
        }
        let ok = check_edge_copies(&incidence, &leaves, &lists, &out, 0);
        // one face lacks it: at least that copy differs
        let &face1 = faces.get(1).ok_or_else(|| String::from("face 1"))?;
        out.insert(face1, Vec::new());
        let bad = check_edge_copies(&incidence, &leaves, &lists, &out, 0);
        assert!(bad.1 > ok.1, "ok={ok:?} bad={bad:?}");
        Ok(())
    }

    #[test]
    fn edge_lists_name_a_foreign_vertex_inside_an_edge() -> Result<(), String> {
        let leaves = vec![
            stacked_box(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0])?,
            stacked_box(1, [5.0, 0.0, 10.0], [15.0, 10.0, 20.0])?,
        ];
        let incidence = Incidence::build(&leaves);
        let (vertex_ids, vertex_points) =
            super::super::identity_table::authored_vertex_classes(&leaves);
        let lists = EdgeLists::build(
            &incidence,
            &leaves,
            &EdgeListsBuildInput {
                seeds: &[],
                seed_ids: &BTreeMap::new(),
                seed_models: &BTreeMap::new(),
                vertex_ids: &vertex_ids,
                vertex_points: &vertex_points,
                sampled: &BTreeMap::new(),
                overlay_nodes: None,
                hints: None,
                at_vertex: None,
            },
        );
        let top = lists.points(EdgeKey::new(0, 4, 5));
        assert_eq!(top.len(), 1, "{top:?}");
        let top0 = top.first().ok_or_else(|| String::from("top 0"))?;
        assert!((top0.t - 0.5).abs() < 1.0e-12); // H-3: dimensionless edge parameter check
        let v_1_0 = vertex_ids
            .get(&(1, 0))
            .copied()
            .ok_or_else(|| String::from("vertex (1, 0)"))?;
        assert_eq!(top0.id, v_1_0);
        // and symmetrically box 0's corner (10, 0, 10) inside box 1's bottom
        // edge (5,0,10)-(15,0,10); box 1's own corner never lists on it
        let bottom = lists.points(EdgeKey::new(1, 0, 1));
        assert_eq!(bottom.len(), 1, "{bottom:?}");
        let bottom0 = bottom.first().ok_or_else(|| String::from("bottom 0"))?;
        let v_0_5 = vertex_ids
            .get(&(0, 5))
            .copied()
            .ok_or_else(|| String::from("vertex (0, 5)"))?;
        assert_eq!(bottom0.id, v_0_5);
        assert_eq!(lists.conflicts, 0);
        Ok(())
    }

    #[test]
    fn project_matches_analytic_circle() {
        let r = 50.0;
        let (surface, eval) = arc_curve(r);
        for k in 1..40 {
            let angle = std::f64::consts::FRAC_PI_2 * k as f64 / 40.0;
            for radial in [0.0, 1.0e-3, 0.7, -3.0] {
                let rr = r + radial;
                let p = [0.0, rr * angle.cos(), rr * angle.sin()];
                let projection = project_on_side(&surface, [0.0, 0.0], [1.0, 0.0], p, &eval);
                // the nearest point of a circle is radial: gap = |radial|
                assert!(
                    (projection.gap - radial.abs()).abs() < 1.0e-9,
                    "angle {angle} radial {radial}: gap {} want {}",
                    projection.gap,
                    radial.abs()
                );
                let q = projection.point;
                let q_angle = q[2].atan2(q[1]);
                assert!(
                    (q_angle - angle).abs() < 1.0e-9,
                    "angle {angle} got {q_angle}"
                );
            }
        }
    }

    #[test]
    fn project_is_not_worse_than_side_param() {
        let r = 1000.0; // hypercar scale: side_param's golden section is flat here
        let (surface, eval) = arc_curve(r);
        let mut worst_new = 0.0f64;
        let mut worst_old = 0.0f64;
        for k in 1..200 {
            let angle = std::f64::consts::FRAC_PI_2 * k as f64 / 200.0;
            let p = [0.0, r * angle.cos(), r * angle.sin()];
            let projection = project_on_side(&surface, [0.0, 0.0], [1.0, 0.0], p, &eval);
            let (_, old) =
                crate::boolean::float_cover::side_param(&surface, [0.0, 0.0], [1.0, 0.0], p);
            worst_new = worst_new.max(projection.gap);
            worst_old = worst_old.max(old);
            assert!(projection.gap <= old + 1.0e-12);
        }
        assert!(worst_new < 1.0e-9, "on-curve projection gap {worst_new}");
        eprintln!("on-curve worst: new {worst_new:.3e} side_param {worst_old:.3e}");
    }

    #[test]
    fn ends_clamp_and_beyond() {
        let (surface, eval) = arc_curve(50.0);
        // beyond the lo end (angle < 0): the nearest point is the end itself
        let p = [0.0, 50.0, -10.0];
        let projection = project_on_side(&surface, [0.0, 0.0], [1.0, 0.0], p, &eval);
        assert_eq!(projection.t.to_bits(), 0.0_f64.to_bits());
        assert!((projection.gap - 10.0).abs() < 1.0e-12);
    }

    #[test]
    fn nonuniform_line_is_not_a_chord() {
        // a straight degree-2 edge whose middle control point is 1e-3 mm off
        // centre: geometrically a line, but its parameter is not the chord
        // ratio (5e-4 mm at t = 0.5, inside the old 1e-6-of-scale band)
        let (lo, hi) = ([0.0, 0.0, 0.0], [1000.0, 0.0, 0.0]);
        let mid = 500.001;
        let curve = |t: f64| [2.0 * t * (1.0 - t) * mid + t * t * 1000.0, 0.0, 0.0];
        let scale = scale_of(&[lo, hi]);
        assert!(!is_chord(curve, lo, hi, scale));
        assert!(dist(curve(0.5), [500.0, 0.0, 0.0]) < SAME_POINT * scale);
        let uniform = |t: f64| [1000.0 * t, 0.0, 0.0];
        assert!(is_chord(uniform, lo, hi, scale));
    }

    #[test]
    fn polygon_contains_boundary() {
        let square = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        assert!(uv_in_polygon(&square, [0.5, 0.5]));
        assert!(uv_in_polygon(&square, [1.0, 0.5]));
        assert!(uv_in_polygon(&square, [0.0, 0.0]));
        assert!(!uv_in_polygon(&square, [1.0 + 1.0e-9, 0.5]));
        let triangle = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        assert!(!uv_in_polygon(&triangle, [0.6, 0.6]));
        assert!(uv_in_polygon(&triangle, [0.5, 0.5]));
    }

    #[test]
    fn support_list_merges_and_orders() {
        let key = EdgeKey::new(0, 3, 1);
        assert_eq!((key.lo, key.hi), (1, 3));
        let mk = |t: f64, x: f64| SupportPoint {
            t,
            point: [x, 0.0, 0.0],
        };
        let mut list = SupportList::default();
        list.insert(mk(0.5, 5.0), 1.0e-6);
        list.insert(mk(0.2, 2.0), 1.0e-6);
        assert_eq!(list.insert(mk(0.5000001, 5.0 + 1.0e-7), 1.0e-6), 1);
        list.insert(mk(0.9, 9.0), 1.0e-6);
        let ts: Vec<u64> = list.points().iter().map(|p| p.t().to_bits()).collect();
        assert_eq!(ts, [0.2_f64, 0.5, 0.9].map(f64::to_bits));
    }

    #[test]
    fn edge_curve_agreement_blocks_false_certified_on() {
        use truck_base::cgmath64::Vector4;
        use truck_geometry::prelude::{BSplineSurface, KnotVec, NurbsSurface};
        let surface = super::super::fast_surface::SharedSurface::from_nurbs(NurbsSurface::new(
            BSplineSurface::new(
                (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
                vec![
                    vec![
                        Vector4::new(0.0, 0.0, 0.0, 1.0),
                        Vector4::new(0.0, 1.0, 0.0, 1.0),
                    ],
                    vec![
                        Vector4::new(1.0, 0.0, 0.0, 1.0),
                        Vector4::new(1.0, 1.0, 0.0, 1.0),
                    ],
                ],
            ),
        ));
        let curve = EdgeCurve {
            key: EdgeKey::new(0, 0, 1),
            lo_point: [0.0, 0.0, 0.0],
            hi_point: [1.0, 0.0, 0.0],
            sides: vec![Side {
                face: 0,
                index: 0,
                uv_lo: [0.0, 0.0],
                uv_hi: [1.0, 0.0],
                netted: true,
            }],
            primary: 0,
            surface,
            straight: true,
            scale: 1.0,
            agreement: 1.0e-5,
            encloser: std::sync::OnceLock::new(),
            boxed: std::sync::OnceLock::new(),
        };
        let decision = curve.certified_on([0.5, 0.0, 0.0], 1.0e-9);
        assert!(
            matches!(
                decision,
                super::super::enclosure::Decision::Unresolved { .. }
            ),
            "edge side disagreement > exact must not claim Decision::On: {decision:?}"
        );
    }

    #[test]
    fn uv_on_side_disambiguates_periodic_seam_sides() {
        use truck_base::cgmath64::Vector4;
        use truck_geometry::prelude::{BSplineSurface, KnotVec, NurbsSurface};
        let surface = super::super::fast_surface::SharedSurface::from_nurbs(NurbsSurface::new(
            BSplineSurface::new(
                (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
                vec![
                    vec![
                        Vector4::new(0.0, 0.0, 0.0, 1.0),
                        Vector4::new(0.0, 1.0, 0.0, 1.0),
                    ],
                    vec![
                        Vector4::new(1.0, 0.0, 0.0, 1.0),
                        Vector4::new(1.0, 1.0, 0.0, 1.0),
                    ],
                ],
            ),
        ));
        // Same face traverses one periodic seam edge on side 1 (u=0) and side 3 (u=1).
        let curve = EdgeCurve {
            key: EdgeKey::new(0, 0, 1),
            lo_point: [0.0, 0.0, 0.0],
            hi_point: [0.0, 1.0, 0.0],
            sides: vec![
                Side {
                    face: 0,
                    index: 1,
                    uv_lo: [0.0, 0.0],
                    uv_hi: [0.0, 1.0],
                    netted: true,
                },
                Side {
                    face: 0,
                    index: 3,
                    uv_lo: [1.0, 0.0],
                    uv_hi: [1.0, 1.0],
                    netted: true,
                },
            ],
            primary: 0,
            surface,
            straight: true,
            scale: 1.0,
            agreement: 0.0,
            encloser: std::sync::OnceLock::new(),
            boxed: std::sync::OnceLock::new(),
        };
        assert_eq!(
            curve.uv_on_side(0, 1, 0.5).map(|uv| uv.map(f64::to_bits)),
            Some([0.0_f64, 0.5].map(f64::to_bits))
        );
        assert_eq!(
            curve.uv_on_side(0, 3, 0.5).map(|uv| uv.map(f64::to_bits)),
            Some([1.0_f64, 0.5].map(f64::to_bits))
        );
    }

    #[test]
    fn curve_grid_c2_overflow_routes_large_edges_to_always_list() -> Result<(), String> {
        let mut tilted = stacked_box(0, [0.0, 0.0, 0.0], [100.0, 100.0, 100.0])?;
        let mut verts = tilted.boundary().vertices().to_vec();
        let angle = 0.6_f64;
        let (s, c) = angle.sin_cos();
        for p in &mut verts {
            let [x, y, z] = *p;
            let x1 = c * x - s * y;
            let y1 = s * x + c * y;
            let y2 = c * y1 - s * z;
            let z2 = s * y1 + c * z;
            *p = [x1, y2, z2];
        }
        let faces: Vec<_> = tilted
            .boundary()
            .faces()
            .iter()
            .map(|f| (f.loop_().to_vec(), f.carriers().to_vec()))
            .collect();
        let tilted_boundary = super::super::nary::LeafBoundary::from_parts(verts.clone(), faces)
            .ok_or_else(|| String::from("tilted box"))?;
        tilted = LeafSolid::from_boundary(0, tilted_boundary);
        let &v0 = verts.first().ok_or_else(|| String::from("vert 0"))?;
        let &v1 = verts.get(1).ok_or_else(|| String::from("vert 1"))?;
        let edge_mid = [
            0.5 * (v0[0] + v1[0]),
            0.5 * (v0[1] + v1[1]),
            0.5 * (v0[2] + v1[2]),
        ];
        let probe_box = stacked_box(
            1,
            [edge_mid[0] - 1.0, edge_mid[1] - 1.0, edge_mid[2] - 1.0],
            [edge_mid[0] + 1.0, edge_mid[1] + 1.0, edge_mid[2] + 1.0],
        )?;
        let leaves = vec![tilted, probe_box];
        let incidence = Incidence::build(&leaves);
        let grid = incidence.curve_grid(&leaves);
        assert!(
            !grid.always.is_empty(),
            "diagonal edges of rotated 100mm box must overflow 4096 cells into `always`"
        );
        let hits = grid.on_edges(&incidence.curves, edge_mid);
        assert!(
            !hits.is_empty(),
            "CurveGrid::on_edges must still locate overflowing edges via `always`"
        );
        assert!(grid.on_foreign_edge_interior(&incidence.curves, edge_mid, 1));
        Ok(())
    }

    #[test]
    fn c3_edge_lists_dedup_full_class_across_band_and_renames() -> Result<(), String> {
        use super::super::float_trace::{EdgeFaceSeed, SeedId};
        let leaves = vec![stacked_box(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0])?];
        let incidence = Incidence::build(&leaves);
        let key = EdgeKey::new(0, 4, 5);
        let curve = incidence
            .edge(key)
            .ok_or_else(|| String::from("edge 4-5 exists"))?;
        let p_mid = curve.eval(0.5);
        let p_far = curve.eval(0.52);
        assert!(dist(p_mid, p_far) > curve.band());

        let s1 = EdgeFaceSeed {
            id: SeedId {
                edge_leaf: 0,
                edge_lo: 4,
                edge_hi: 5,
                other_leaf: 1,
                other_face: 0,
                root: 0,
            },
            tau: 0.5,
            model: p_mid,
            uv_incident: Vec::new(),
            uv_other: [0.5, 0.5],
            edge_side_gap: 0.0,
            broadphase_miss: false,
            other_crossed: true,
        };
        let s2 = EdgeFaceSeed {
            id: SeedId {
                edge_leaf: 0,
                edge_lo: 4,
                edge_hi: 5,
                other_leaf: 1,
                other_face: 0,
                root: 1,
            },
            tau: 0.52,
            model: p_far,
            uv_incident: Vec::new(),
            uv_other: [0.52, 0.5],
            edge_side_gap: 0.0,
            broadphase_miss: false,
            other_crossed: true,
        };
        let mut seed_ids = BTreeMap::new();
        seed_ids.insert(s1.id, 0x4000_0000_0000_0010);
        seed_ids.insert(s2.id, 0x4000_0000_0000_0010);
        let mut seed_models = BTreeMap::new();
        seed_models.insert(s1.id, p_mid);
        seed_models.insert(s2.id, p_far);

        let mut lists = EdgeLists::build(
            &incidence,
            &leaves,
            &EdgeListsBuildInput {
                seeds: &[s1, s2],
                seed_ids: &seed_ids,
                seed_models: &seed_models,
                vertex_ids: &BTreeMap::new(),
                vertex_points: &BTreeMap::new(),
                sampled: &BTreeMap::new(),
                overlay_nodes: None,
                hints: None,
                at_vertex: None,
            },
        );
        let pts = lists.points(key);
        assert_eq!(
            pts.len(),
            1,
            "same class id must never appear twice on one edge list: {pts:?}"
        );

        let loser = 0x4000_0000_0000_0099;
        let winner = 0x4000_0000_0000_0020;
        let q_loser = EdgePoint {
            t: 0.25,
            id: loser,
            point: curve.eval(0.25),
        };
        let q_winner = EdgePoint {
            t: 0.75,
            id: winner,
            point: curve.eval(0.75),
        };
        assert!(lists.add_point(key, q_loser, curve.band(), Evidence::Construction));
        assert!(lists.add_point(key, q_winner, curve.band(), Evidence::Construction));
        let mut origins = BTreeMap::new();
        origins.insert(loser, q_winner.point);
        lists.add_renames_with_origins(vec![(loser, (winner, q_winner.point))], &origins);
        lists.sync_lists_with_renames(&BTreeMap::new());
        let after = lists.points(key);
        let winner_entries: Vec<_> = after.iter().filter(|p| p.id == winner).collect();
        assert_eq!(
            winner_entries.len(),
            1,
            "renamed class collapses to one entry"
        );
        let winner_entry = winner_entries
            .first()
            .ok_or_else(|| String::from("winner entry"))?;
        assert!(
            (winner_entry.t - 0.75).abs() < 1.0e-12, // H-3: dimensionless parameter check
            "native winner parameter is preserved over earlier renamed loser"
        );
        assert!(
            !lists.add_point(key, q_loser, curve.band(), Evidence::Construction),
            "add_point must reject a renamed id whose canonical winner is already listed"
        );
        Ok(())
    }

    #[test]
    fn t15_typed_bands_separate_arithmetic_from_translation_invariant_extent() {
        let far = [1234.5678, -2345.6789, 3456.7891];
        let shift = |p: [f64; 3], off: [f64; 3]| [p[0] + off[0], p[1] + off[1], p[2] + off[2]];
        let box_pts =
            |off: [f64; 3], size: f64| -> [[f64; 3]; 2] { [off, shift([size, size, size], off)] };

        let (e_origin, s_origin, c_origin) = with_optional_model_extent(Some(10.0), || {
            let pts = box_pts([0.0; 3], 10.0);
            (
                exact_at(&pts),
                same_point(&pts),
                same_point_cell(pts.iter()),
            )
        });
        let (e_far, s_far, c_far) = with_optional_model_extent(Some(10.0), || {
            let pts = box_pts(far, 10.0);
            (
                exact_at(&pts),
                same_point(&pts),
                same_point_cell(pts.iter()),
            )
        });
        assert_eq!(e_origin, e_far);
        assert_eq!(s_origin, s_far);
        assert_eq!(c_origin, c_far);
        assert!(
            e_far < 1.0e-7,                                      // H-3: test exact_at bound
            "10mm exact_at at FAR must stay << 1e-6: {e_far:e}"  // H-3: test assert
        );
        assert!(
            s_far < 2.0e-5,                                      // H-3: test same_point bound
            "10mm same_point at FAR must stay ~1e-5: {s_far:e}"  // H-3: test assert
        );

        let a_zero = ArithmeticBound::of_coords(&[[0.0, 0.0, 0.0]]);
        let a_1e3 = ArithmeticBound::of_coords(&[[1.0e3, 0.0, 0.0]]);
        let a_1e6 = ArithmeticBound::of_coords(&[[1.0e6, 0.0, 0.0]]);
        assert_eq!(a_zero.as_f64().to_bits(), 0.0_f64.to_bits());
        assert!(a_1e3.as_f64() > 1.0e-12 && a_1e3.as_f64() < 1.0e-9); // H-3: test arith bound
        assert!(a_1e6.as_f64() > 1.0e-9 && a_1e6.as_f64() < 1.0e-6); // H-3: test arith bound

        let extent_micro = 1.0e-3; // H-3: test scale
        let (e_micro0, s_micro0) = with_optional_model_extent(Some(extent_micro), || {
            let pts = box_pts([0.0; 3], extent_micro);
            (exact_at(&pts), same_point(&pts))
        });
        let (e_micro1e3, s_micro1e3) = with_optional_model_extent(Some(extent_micro), || {
            let pts = box_pts([1.0e3, 0.0, 0.0], extent_micro);
            (exact_at(&pts), same_point(&pts))
        });
        let (e_micro1e6, s_micro1e6) = with_optional_model_extent(Some(extent_micro), || {
            let pts = box_pts([1.0e6, 0.0, 0.0], extent_micro);
            (exact_at(&pts), same_point(&pts))
        });
        assert!((e_micro0 - 1.0e-12).abs() < 1.0e-24); // H-3: test exact bound
        assert!((s_micro0 - 1.0e-9).abs() < 1.0e-21); // H-3: test same_point bound
        assert!(e_micro1e3 < 1.0e-10 && s_micro1e3 < 1.0e-8); // H-3: test micro bound
        assert!(e_micro1e6 < 1.0e-7 && s_micro1e6 < 1.0e-6); // H-3: test micro bound

        let iu = InputUncertainty::from_tau_in(1.0e-2); // H-3: test tau_in
        assert_eq!(
            with_optional_model_extent(Some(10.0), || iu.capped_by_feature(1.0e-2, 1.0e-2)), // H-3: test cap
            1.0e-2 // H-3: test cap
        );
        assert_eq!(
            with_optional_model_extent(Some(1.0e-3), || iu.capped_by_feature(1.0e-2, 1.0e-2)), // H-3: test cap
            1.0e-5 // H-3: test cap
        );
    }

    #[test]
    fn t15_far_and_far_rot_allen_1e6_1e9_invariance() -> Result<(), String> {
        use super::super::boolfn::{BoolFn, Expr};
        use super::super::nary::{realize_nary, CarrierClass, LeafBoundary};

        let make_transformed_box = |id: u64,
                                    lo: [f64; 3],
                                    hi: [f64; 3],
                                    rot: bool,
                                    far: [f64; 3]|
         -> Result<LeafSolid, String> {
            let mut pts = vec![
                [lo[0], lo[1], lo[2]],
                [hi[0], lo[1], lo[2]],
                [hi[0], hi[1], lo[2]],
                [lo[0], hi[1], lo[2]],
                [lo[0], lo[1], hi[2]],
                [hi[0], lo[1], hi[2]],
                [hi[0], hi[1], hi[2]],
                [lo[0], hi[1], hi[2]],
            ];
            let (ax, ay, az) = (1.0_f64, 2.0_f64, 3.0_f64);
            let norm = (ax * ax + ay * ay + az * az).sqrt();
            let (kx, ky, kz) = (ax / norm, ay / norm, az / norm);
            let (s, c) = 0.7371_f64.sin_cos();
            let t = 1.0 - c;
            let r = [
                [t * kx * kx + c, t * kx * ky - s * kz, t * kx * kz + s * ky],
                [t * ky * kx + s * kz, t * ky * ky + c, t * ky * kz - s * kx],
                [t * kz * kx - s * ky, t * kz * ky + s * kx, t * kz * kz + c],
            ];
            for p in &mut pts {
                if rot {
                    let v = *p;
                    *p = [
                        r[0][0] * v[0] + r[0][1] * v[1] + r[0][2] * v[2],
                        r[1][0] * v[0] + r[1][1] * v[1] + r[1][2] * v[2],
                        r[2][0] * v[0] + r[2][1] * v[1] + r[2][2] * v[2],
                    ];
                }
                p[0] += far[0];
                p[1] += far[1];
                p[2] += far[2];
            }
            let quads = [
                [0, 3, 2, 1],
                [4, 5, 6, 7],
                [0, 1, 5, 4],
                [1, 2, 6, 5],
                [2, 3, 7, 6],
                [3, 0, 4, 7],
            ];
            let boundary = LeafBoundary::from_parts(
                pts,
                quads
                    .iter()
                    .map(|q| (q.to_vec(), vec![CarrierClass::Line; 4]))
                    .collect(),
            )
            .ok_or_else(|| String::from("box boundary"))?;
            Ok(LeafSolid::from_boundary(id, boundary))
        };
        let union_fn = BoolFn::new(Expr::Or(vec![Expr::Var(0), Expr::Var(1)]));
        let inter_fn = BoolFn::new(Expr::And(vec![Expr::Var(0), Expr::Var(1)]));
        let diff_fn = BoolFn::new(Expr::And(vec![
            Expr::Var(0),
            Expr::Not(Box::new(Expr::Var(1))),
        ]));
        let far_vec = [1234.5678, -2345.6789, 3456.7891];
        let mut next_witness = 900_000_000_u64;
        let mut alloc_witness = || {
            let w = next_witness;
            next_witness += 1;
            w
        };

        let deltas = [1.0e-6_f64, -1.0e-6_f64, 1.0e-9_f64, -1.0e-9_f64]; // H-3: test slab deltas
        for delta in deltas {
            let b_lo = [6.0, 6.0, delta];
            let b_hi = [14.0, 14.0, 14.0];
            let expected_va = 1000.0;
            let expected_vb = 8.0 * 8.0 * (14.0 - delta);
            let expected_vi = 4.0 * 4.0 * (10.0 - delta.max(0.0));
            let expected_union = expected_va + expected_vb - expected_vi;
            let expected_diff = expected_va - expected_vi;

            for (label, rot, far) in [
                ("id", false, [0.0; 3]),
                ("far", false, far_vec),
                ("far_rot", true, far_vec),
            ] {
                let leaves = [
                    make_transformed_box(alloc_witness(), [0.0; 3], [10.0; 3], rot, far)?,
                    make_transformed_box(alloc_witness(), b_lo, b_hi, rot, far)?,
                ];
                for (op_name, expr, want) in [
                    ("union", &union_fn, expected_union),
                    ("intersect", &inter_fn, expected_vi),
                    ("subtract", &diff_fn, expected_diff),
                ] {
                    let realized = realize_nary(expr, &leaves)
                        .map_err(|e| format!("{label} {op_name} d={delta:e} failed: {e:?}"))?;
                    let assembled = realized
                        .assembled()
                        .ok_or_else(|| String::from("assembled"))?;
                    let (vol, _) = super::super::result_table::ResultTable::from_assembly(
                        None,
                        assembled,
                        &[],
                    )
                    .exact_volume_and_area();
                    assert!(
                        (vol - want).abs() <= 1.0e-6 * want, // H-3: relative test tol
                        "{label} {op_name} d={delta:e}: got {vol}, want {want}"
                    );
                }
            }
        }

        for (far_x, size) in [(0.0, 10.0), (1.0e3, 10.0), (1.0e6, 100.0)] {
            let cut = 1.0e-3; // H-3: test cut thickness
            let leaves = [
                make_transformed_box(
                    alloc_witness(),
                    [0.0; 3],
                    [size; 3],
                    false,
                    [far_x, 0.0, 0.0],
                )?,
                make_transformed_box(
                    alloc_witness(),
                    [0.6 * size, 0.6 * size, size - cut],
                    [1.4 * size, 1.4 * size, 1.4 * size],
                    false,
                    [far_x, 0.0, 0.0],
                )?,
            ];
            let realized = realize_nary(&inter_fn, &leaves)
                .map_err(|e| format!("thin feature intersect at {far_x:e} failed: {e:?}"))?;
            let assembled = realized
                .assembled()
                .ok_or_else(|| String::from("assembled"))?;
            let (vol, _) =
                super::super::result_table::ResultTable::from_assembly(None, assembled, &[])
                    .exact_volume_and_area();
            let want = (0.4 * size) * (0.4 * size) * cut;
            assert!(
                (vol - want).abs() <= 1.0e-6 * want, // H-3: relative test tol
                "thin feature intersect at {far_x:e}: got {vol:e}, want {want:e}"
            );
        }
        Ok(())
    }

    #[test]
    fn t15_leaves_scale_homogeneity_and_rotation_invariance() -> Result<(), String> {
        let far = [8765.4321, -9876.5432, 7654.3210];
        let unit = [stacked_box(998_000, [-0.5; 3], [0.5; 3])?];
        let unit_fs = leaves_feature_scale(&unit);
        let unit_ex = leaves_extent(&unit);
        assert!(
            (unit_fs - 0.5).abs() < 1.0e-12, // H-3: dimensionless unit-cube half-span check
            "unit cube feature scale should be 0.5, got {unit_fs}"
        );
        assert!(
            (unit_ex - 1.0).abs() < 1.0e-12, // H-3: dimensionless unit-cube extent check
            "unit cube extent should be 1.0, got {unit_ex}"
        );

        let rot_box =
            |id: u64, lo: [f64; 3], hi: [f64; 3], far_off: [f64; 3]| -> Result<LeafSolid, String> {
                use super::super::nary::{CarrierClass, LeafBoundary};
                let (ax, ay, az) = (1.0_f64, 2.0_f64, 3.0_f64);
                let norm = (ax * ax + ay * ay + az * az).sqrt();
                let (kx, ky, kz) = (ax / norm, ay / norm, az / norm);
                let (s, c) = 0.7371_f64.sin_cos();
                let t = 1.0 - c;
                let r = [
                    [t * kx * kx + c, t * kx * ky - s * kz, t * kx * kz + s * ky],
                    [t * ky * kx + s * kz, t * ky * ky + c, t * ky * kz - s * kx],
                    [t * kz * kx - s * ky, t * kz * ky + s * kx, t * kz * kz + c],
                ];
                let pts: Vec<[f64; 3]> = [
                    [lo[0], lo[1], lo[2]],
                    [hi[0], lo[1], lo[2]],
                    [hi[0], hi[1], lo[2]],
                    [lo[0], hi[1], lo[2]],
                    [lo[0], lo[1], hi[2]],
                    [hi[0], lo[1], hi[2]],
                    [hi[0], hi[1], hi[2]],
                    [lo[0], hi[1], hi[2]],
                ]
                .into_iter()
                .map(|p| {
                    [
                        r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2] + far_off[0],
                        r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2] + far_off[1],
                        r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2] + far_off[2],
                    ]
                })
                .collect();
                let quads = [
                    [0, 3, 2, 1],
                    [4, 5, 6, 7],
                    [0, 1, 5, 4],
                    [1, 2, 6, 5],
                    [2, 3, 7, 6],
                    [3, 0, 4, 7],
                ];
                let boundary = LeafBoundary::from_parts(
                    pts,
                    quads
                        .iter()
                        .map(|q| (q.to_vec(), vec![CarrierClass::Line; 4]))
                        .collect(),
                )
                .ok_or_else(|| String::from("box boundary"))?;
                Ok(LeafSolid::from_boundary(id, boundary))
            };

        let test_scales = [1.0e-3_f64, 1.0, 1.0e3]; // H-3: dimensionless test scale ladder
        for s in test_scales {
            let id_box = [stacked_box(998_010, [-0.5 * s; 3], [0.5 * s; 3])?];
            let rot_far_box = [rot_box(998_020, [-0.5 * s; 3], [0.5 * s; 3], far)?];
            let fs_id = leaves_feature_scale(&id_box);
            let ex_id = leaves_extent(&id_box);
            let fs_far = leaves_feature_scale(&rot_far_box);
            let ex_far = leaves_extent(&rot_far_box);
            assert!(
                (fs_id - s * unit_fs).abs() <= 1.0e-12 * s, // H-3: dimensionless homogeneity check
                "leaves_feature_scale not homogeneous at s={s:e}: {fs_id} vs {}",
                s * unit_fs
            );
            assert!(
                (ex_id - s * unit_ex).abs() <= 1.0e-12 * s, // H-3: dimensionless homogeneity check
                "leaves_extent not homogeneous at s={s:e}: {ex_id} vs {}",
                s * unit_ex
            );
            let tol = 1.0e-8 * s; // H-3: dimensionless rigid-invariance check at FAR_1E4
            assert!(
                (fs_far - fs_id).abs() <= tol,
                "leaves_feature_scale not rigid-invariant at s={s:e}: {fs_far} vs {fs_id}"
            );
            assert!(
                (ex_far - ex_id).abs() <= tol,
                "leaves_extent not rigid-invariant at s={s:e}: {ex_far} vs {ex_id}"
            );
        }

        let pair_id = [
            stacked_box(998_030, [-0.5; 3], [0.5; 3])?,
            stacked_box(998_031, [9.5, -0.5, -0.5], [10.5, 0.5, 0.5])?,
        ];
        let pair_far_rot = [
            rot_box(998_032, [-0.5; 3], [0.5; 3], far)?,
            rot_box(998_033, [9.5, -0.5, -0.5], [10.5, 0.5, 0.5], far)?,
        ];
        assert!(
            (leaves_extent(&pair_id) - leaves_extent(&pair_far_rot)).abs() <= 1.0e-8, // H-3: dimensionless rotation-invariance check
            "two-leaf leaves_extent changed under rigid transform: {} vs {}",
            leaves_extent(&pair_id),
            leaves_extent(&pair_far_rot)
        );
        Ok(())
    }

    #[test]
    fn exact_uv_for_span_and_range_scale_proportionally() {
        assert!((exact_uv_for_span(1.0) - 1.0e-9).abs() <= 1.0e-21); // H-3: test UV span check
        assert!((exact_uv_for_span(1000.0) - 1.0e-6).abs() <= 1.0e-18); // H-3: test UV span check
        assert!((exact_uv_for_span(1.0e-3) - 1.0e-12).abs() <= 1.0e-24); // H-3: test UV span check
        let far_range = exact_uv_for_range(1000.0, 1001.0);
        assert!(far_range >= exact_uv_for_span(1.0));
        assert!(far_range < 1.0e-7); // H-3: test UV range bound
        let micro_extent = 1.0e-3; // H-3: dimensionless test scale
        let weld_micro =
            with_optional_model_extent(Some(micro_extent), || arc_point_weld_gap(micro_extent));
        assert!((weld_micro - 1.0e-9).abs() <= 1.0e-21); // H-3: test weld bound
    }

    #[test]
    fn edges_cross_near_rejects_grazing_seed_off_foreign_meridian() -> Result<(), String> {
        use super::super::float_trace::{EdgeFaceSeed, SeedId};
        use super::super::nary::{CarrierClass, LeafBoundary, RationalNet};

        let quarter_cyl = |leaf_id: u64, cx: f64, z0: f64, z1: f64| -> Result<LeafSolid, String> {
            let r = 5.0_f64;
            let verts = vec![
                [cx + r, 0.0, z0],
                [cx, r, z0],
                [cx - r, 0.0, z0],
                [cx, -r, z0],
                [cx + r, 0.0, z1],
                [cx, r, z1],
                [cx - r, 0.0, z1],
                [cx, -r, z1],
            ];
            let mid_xy = [[r, r], [-r, r], [-r, -r], [r, -r]];
            let w_mid = std::f64::consts::FRAC_1_SQRT_2;
            let ku = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let kv = vec![0.0, 0.0, 1.0, 1.0];
            let mut faces = Vec::with_capacity(6);
            for (k, &[dx, dy]) in mid_xy.iter().enumerate() {
                let a = k;
                let b = (k + 1) % 4;
                let c = b + 4;
                let d = a + 4;
                let mx = cx + dx;
                let my = dy;
                let get_v = |idx: usize| {
                    verts
                        .get(idx)
                        .copied()
                        .ok_or_else(|| format!("vertex {idx}"))
                };
                let net = RationalNet::from_parts(
                    2,
                    1,
                    ku.clone(),
                    kv.clone(),
                    vec![
                        get_v(a)?,
                        [mx, my, z0],
                        get_v(b)?,
                        get_v(d)?,
                        [mx, my, z1],
                        get_v(c)?,
                    ],
                    vec![1.0, w_mid, 1.0, 1.0, w_mid, 1.0],
                    vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                )
                .ok_or_else(|| String::from("quarter cylinder rational net failed"))?;
                faces.push((
                    vec![a, b, c, d],
                    vec![
                        CarrierClass::Circle,
                        CarrierClass::Line,
                        CarrierClass::Circle,
                        CarrierClass::Line,
                    ],
                    Some(net),
                ));
            }
            faces.push((vec![0, 3, 2, 1], vec![CarrierClass::Circle; 4], None));
            faces.push((vec![4, 5, 6, 7], vec![CarrierClass::Circle; 4], None));
            let boundary = LeafBoundary::from_parts_with_nets(verts, faces)
                .ok_or_else(|| String::from("cylinder boundary failed"))?;
            Ok(LeafSolid::from_boundary(leaf_id, boundary))
        };

        let shift = 1.0e-6_f64; // H-3: test fixture radial shift matching coaxial_equal shift+1e-06
        let leaves = vec![
            quarter_cyl(0, 0.0, -8.0, 8.0)?,
            quarter_cyl(1, shift, -12.0, 12.0)?,
        ];
        let incidence = Incidence::build(&leaves);
        let rim_key = EdgeKey::new(0, 0, 1);
        let mer_key = EdgeKey::new(1, 1, 5);
        let rim_curve = incidence
            .edge(rim_key)
            .ok_or_else(|| String::from("rim curve exists"))?;
        let mer_curve = incidence
            .edge(mer_key)
            .ok_or_else(|| String::from("meridian curve exists"))?;

        let sx = 0.5 * shift;
        let sy = (25.0_f64 - sx * sx).sqrt();
        let seed_pt = [sx, sy, -8.0];
        let crossing_pt = [shift, 5.0, -8.0];

        assert!(
            !edges_cross_near(rim_curve, mer_curve, seed_pt),
            "grazing seed 5e-7 off foreign meridian must not list via edges_cross_near"
        );
        assert!(
            edges_cross_near(rim_curve, mer_curve, crossing_pt),
            "exact edge-edge crossing point on meridian must still match"
        );

        let seed_id = SeedId {
            edge_leaf: 0,
            edge_lo: 0,
            edge_hi: 1,
            other_leaf: 1,
            other_face: 1,
            root: 0,
        };
        let seed_class = 0x4000_0000_0000_0000_u64;
        let seeds = vec![EdgeFaceSeed {
            id: seed_id,
            tau: rim_curve.project(seed_pt).t,
            model: seed_pt,
            uv_incident: vec![((0, 0), [1.0, 0.0])],
            uv_other: [0.0, 1.0 / 6.0],
            edge_side_gap: 0.0,
            broadphase_miss: false,
            other_crossed: true,
        }];
        let seed_ids = BTreeMap::from([(seed_id, seed_class)]);
        let seed_models = BTreeMap::from([(seed_id, seed_pt)]);
        let (vertex_ids, vertex_points) =
            super::super::identity_table::authored_vertex_classes(&leaves);
        let lists = EdgeLists::build(
            &incidence,
            &leaves,
            &EdgeListsBuildInput {
                seeds: &seeds,
                seed_ids: &seed_ids,
                seed_models: &seed_models,
                vertex_ids: &vertex_ids,
                vertex_points: &vertex_points,
                sampled: &BTreeMap::new(),
                overlay_nodes: None,
                hints: None,
                at_vertex: None,
            },
        );
        assert!(
            lists.points(mer_key).is_empty(),
            "foreign meridian must not carry displaced grazing seed: {:?}",
            lists.points(mer_key)
        );
        Ok(())
    }

    #[test]
    fn place_on_edge_rejects_off_edge_target_uv() -> Result<(), String> {
        use super::super::float_cover::FaceArc;
        use super::super::nary::{CarrierClass, LeafBoundary, RationalNet};

        let r = 5.0_f64;
        let z0 = -8.0_f64;
        let z1 = 8.0_f64;
        let verts = vec![
            [r, 0.0, z0],
            [0.0, r, z0],
            [-r, 0.0, z0],
            [0.0, -r, z0],
            [r, 0.0, z1],
            [0.0, r, z1],
            [-r, 0.0, z1],
            [0.0, -r, z1],
        ];
        let mid_xy = [[r, r], [-r, r], [-r, -r], [r, -r]];
        let w_mid = std::f64::consts::FRAC_1_SQRT_2;
        let ku = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let kv = vec![0.0, 0.0, 1.0, 1.0];
        let mut faces = Vec::with_capacity(6);
        for (k, &[mx, my]) in mid_xy.iter().enumerate() {
            let a = k;
            let b = (k + 1) % 4;
            let c = b + 4;
            let d = a + 4;
            let get_v = |idx: usize| {
                verts
                    .get(idx)
                    .copied()
                    .ok_or_else(|| format!("vertex {idx}"))
            };
            let net = RationalNet::from_parts(
                2,
                1,
                ku.clone(),
                kv.clone(),
                vec![
                    get_v(a)?,
                    [mx, my, z0],
                    get_v(b)?,
                    get_v(d)?,
                    [mx, my, z1],
                    get_v(c)?,
                ],
                vec![1.0, w_mid, 1.0, 1.0, w_mid, 1.0],
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            )
            .ok_or_else(|| String::from("quarter cylinder rational net failed"))?;
            faces.push((
                vec![a, b, c, d],
                vec![
                    CarrierClass::Circle,
                    CarrierClass::Line,
                    CarrierClass::Circle,
                    CarrierClass::Line,
                ],
                Some(net),
            ));
        }
        faces.push((vec![0, 3, 2, 1], vec![CarrierClass::Circle; 4], None));
        faces.push((vec![4, 5, 6, 7], vec![CarrierClass::Circle; 4], None));
        let boundary = LeafBoundary::from_parts_with_nets(verts, faces)
            .ok_or_else(|| String::from("cylinder boundary failed"))?;
        let leaves = vec![LeafSolid::from_boundary(0, boundary)];
        let incidence = Incidence::build(&leaves);

        let wall_face = (0, 0);
        let region = incidence
            .region(wall_face)
            .ok_or_else(|| String::from("wall face region exists"))?;
        let mer_key = EdgeKey::new(0, 1, 5);
        let mer_curve = incidence
            .edge(mer_key)
            .ok_or_else(|| String::from("meridian curve exists"))?;
        assert!(mer_curve.is_straight());

        // Point displaced one micrometre in UV along the wall (`placed_gap > exact`)
        // while `surface(at)` matches `point` exactly (`surface_gap == 0.0`).
        let du = 1.414_213_5e-7_f64; // H-3: micrometre UV offset on 90-degree cylinder arc
        let at_off = [1.0 - du, 0.5];
        let pt_off = arr(region.surface().subs(at_off[0], at_off[1]));
        let uv_edge = [1.0, 0.5];
        let pt_edge = arr(region.surface().subs(uv_edge[0], uv_edge[1]));
        let shared_id = 0x7600_0000_0000_0001_u64;

        let mut direct_arcs = vec![FaceArc {
            points: vec![at_off, [0.5, 0.5]],
            ids: vec![shared_id, 0x4000_0000_0000_0001_u64],
            canonical: vec![pt_off, [3.5, 3.5, 0.0]],
            partner: Some(1),
            origin: Some((0, (1, 0))),
            also: Vec::new(),
        }];
        let moved_direct = place_on_edge(
            &mut direct_arcs,
            wall_face,
            shared_id,
            uv_edge,
            pt_off,
            region,
            PlaceEdgeBands {
                surface: mer_curve.band(),
                placed: mer_curve.exact(),
                curved: !mer_curve.is_straight(),
            },
        );
        assert_eq!(
            moved_direct, 0,
            "place_on_edge must reject moves whose target edge uv has placed_gap > placed_band"
        );
        let direct0 = direct_arcs
            .first()
            .and_then(|a| a.points.first())
            .copied()
            .ok_or_else(|| String::from("direct_arcs[0].points[0]"))?;
        assert_eq!(direct0, at_off);

        // Straight seam placement via split_own_faces must not snap an
        // off-edge point onto u=1.0 on a curved wall, while still snapping a
        // drifted trace UV whose canonical list point actually lies on the seam.
        let mut lists = EdgeLists::default();
        assert!(lists.add_point(
            mer_key,
            EdgePoint {
                t: 0.5,
                id: shared_id,
                point: pt_off,
            },
            mer_curve.band(),
            Evidence::Construction,
        ));
        let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        out.insert(wall_face, direct_arcs);
        out.insert((0, 1), Vec::new());
        let _ = split_own_faces(&incidence, &mut lists, &mut out);
        let wall0 = out
            .get(&wall_face)
            .and_then(|arcs| arcs.first())
            .and_then(|a| a.points.first())
            .copied()
            .ok_or_else(|| String::from("out[&wall_face][0].points[0]"))?;
        assert_eq!(
            wall0, at_off,
            "split_own_faces must keep off-seam point off u=1.0 on curved wall"
        );

        let drifted_at = [1.0 - du, 0.5];
        let mut drifted_arcs = vec![FaceArc {
            points: vec![drifted_at, [0.5, 0.5]],
            ids: vec![shared_id, 0x4000_0000_0000_0002_u64],
            canonical: vec![pt_edge, [3.5, 3.5, 0.0]],
            partner: Some(1),
            origin: Some((0, (1, 0))),
            also: Vec::new(),
        }];
        let moved_valid = place_on_edge(
            &mut drifted_arcs,
            wall_face,
            shared_id,
            uv_edge,
            pt_edge,
            region,
            PlaceEdgeBands {
                surface: mer_curve.band(),
                placed: mer_curve.exact(),
                curved: !mer_curve.is_straight(),
            },
        );
        assert_eq!(
            moved_valid, 1,
            "place_on_edge must still snap drifted trace uv when target edge uv matches point"
        );
        let drifted0 = drifted_arcs
            .first()
            .and_then(|a| a.points.first())
            .copied()
            .ok_or_else(|| String::from("drifted_arcs[0].points[0]"))?;
        assert_eq!(drifted0, uv_edge);
        Ok(())
    }

    #[test]
    fn thin_wall_anisotropic_annulus_keeps_tangent_graze_samples_off_curved_rim(
    ) -> Result<(), String> {
        use super::super::float_cover::FaceArc;
        use super::super::nary::{CarrierClass, LeafBoundary, LeafSolid, RationalNet};

        let r_out = 50.0_f64;
        let eps = 1.0e-6_f64; // H-3: sub-band wall thickness matching thin_wall/axial.sub.eps1e-06
        let r_in = r_out - eps;
        let z0 = -20.0_f64;
        let z1 = 20.0_f64;
        let dir = [[1.0_f64, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]];
        let mid_dir = [[1.0_f64, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];
        let w_mid = std::f64::consts::FRAC_1_SQRT_2;

        let mut verts = Vec::with_capacity(16);
        for [dx, dy] in dir {
            verts.push([r_in * dx, r_in * dy, z0]);
        }
        for [dx, dy] in dir {
            verts.push([r_out * dx, r_out * dy, z0]);
        }
        for [dx, dy] in dir {
            verts.push([r_out * dx, r_out * dy, z1]);
        }
        for [dx, dy] in dir {
            verts.push([r_in * dx, r_in * dy, z1]);
        }

        let ku = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let kv = vec![0.0, 0.0, 1.0, 1.0];
        let loop_uv = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let make_net = |ra: f64, za: f64, rb: f64, zb: f64, k: usize| -> Option<RationalNet> {
            let a = k;
            let b = (k + 1) % 4;
            let &[mx, my] = mid_dir.get(k)?;
            let &[dax, day] = dir.get(a)?;
            let &[dbx, dby] = dir.get(b)?;
            RationalNet::from_parts(
                2,
                1,
                ku.clone(),
                kv.clone(),
                vec![
                    [ra * dax, ra * day, za],
                    [ra * mx, ra * my, za],
                    [ra * dbx, ra * dby, za],
                    [rb * dax, rb * day, zb],
                    [rb * mx, rb * my, zb],
                    [rb * dbx, rb * dby, zb],
                ],
                vec![1.0, w_mid, 1.0, 1.0, w_mid, 1.0],
                loop_uv.clone(),
            )
        };

        let mut faces = Vec::with_capacity(16);
        for k in 0..4 {
            let a = k;
            let b = (k + 1) % 4;
            let mut push_quad =
                |lp: Vec<usize>, ra: f64, za: f64, rb: f64, zb: f64| -> Result<(), String> {
                    let net = make_net(ra, za, rb, zb, k)
                        .ok_or_else(|| "annulus ring rational net failed".to_string())?;
                    faces.push((
                        lp,
                        vec![
                            CarrierClass::Circle,
                            CarrierClass::Line,
                            CarrierClass::Circle,
                            CarrierClass::Line,
                        ],
                        Some(net),
                    ));
                    Ok(())
                };
            // Bottom annulus (face 0 is k=0): u azimuthal (~78.5 mm), v radial (eps).
            push_quad(vec![a, b, 4 + b, 4 + a], r_in, z0, r_out, z0)?;
            push_quad(vec![4 + a, 4 + b, 8 + b, 8 + a], r_out, z0, r_out, z1)?;
            push_quad(vec![8 + a, 8 + b, 12 + b, 12 + a], r_out, z1, r_in, z1)?;
            push_quad(vec![12 + a, 12 + b, b, a], r_in, z1, r_in, z0)?;
        }

        let boundary = LeafBoundary::from_parts_with_nets(verts, faces)
            .ok_or_else(|| "thin-wall ring boundary failed".to_string())?;
        let leaves = vec![LeafSolid::from_boundary(0, boundary)];
        let incidence = Incidence::build(&leaves);

        let annulus_face = (0, 0);
        let region = incidence
            .region(annulus_face)
            .ok_or_else(|| "annulus region missing".to_string())?;
        let rim_key = EdgeKey::new(0, 0, 1);
        let rim_curve = incidence
            .edge(rim_key)
            .ok_or_else(|| "rim curve missing".to_string())?;
        assert!(!rim_curve.is_straight());

        // Tangent-graze interior points at v=0.02481 and v=0.03062 lie
        // within curve.exact() of v=0 across the sub-band wall.
        let at_9 = [9.09e-6_f64, 0.02481_f64];
        let at_10 = [1.01e-5_f64, 0.03062_f64];
        let at_11 = [2.0e-5_f64, 0.12_f64];
        let u_end = 1.0e-4_f64; // H-3: dimensionless UV exit coordinate
        let pt_start = arr(region.surface().subs(0.0, 0.0));
        let pt_9 = arr(region.surface().subs(at_9[0], at_9[1]));
        let pt_10 = arr(region.surface().subs(at_10[0], at_10[1]));
        let pt_11 = arr(region.surface().subs(at_11[0], at_11[1]));
        let pt_end = arr(region.surface().subs(u_end, 1.0));
        let id_9 = 0x4000_0000_0000_0009_u64;
        let id_10 = 0x4000_0000_0000_000a_u64;

        let mut direct = vec![FaceArc {
            points: vec![[0.0, 0.0], at_9, at_10, at_11, [u_end, 1.0]],
            ids: vec![
                0x7600_0000_0000_0001_u64,
                id_9,
                id_10,
                0x4000_0000_0000_000b_u64,
                0x4000_0000_0000_000c_u64,
            ],
            canonical: vec![pt_start, pt_9, pt_10, pt_11, pt_end],
            partner: Some(1),
            origin: Some((0, (1, 0))),
            also: Vec::new(),
        }];
        let moved = place_on_edge(
            &mut direct,
            annulus_face,
            id_10,
            [1.01e-5_f64, 0.0],
            pt_10,
            region,
            PlaceEdgeBands {
                surface: rim_curve.band(),
                placed: rim_curve.band(),
                curved: !rim_curve.is_straight(),
            },
        );
        assert_eq!(
            moved, 0,
            "place_on_edge must not pull interior tangent-graze point across thin annulus"
        );
        let direct2 = direct
            .first()
            .and_then(|a| a.points.get(2))
            .copied()
            .ok_or_else(|| String::from("direct[0].points[2]"))?;
        assert_eq!(direct2, at_10);

        let mut lists = EdgeLists::default();
        let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        out.insert(annulus_face, direct);
        out.insert((0, 3), Vec::new());
        let _ = split_own_faces(&incidence, &mut lists, &mut out);
        assert!(
            !lists
                .points(rim_key)
                .iter()
                .any(|q| q.id == id_9 || q.id == id_10),
            "border_run_listed must not list diverging tangent-graze samples onto curved rim"
        );
        let out_annulus = out
            .get(&annulus_face)
            .and_then(|arcs| arcs.first())
            .ok_or_else(|| String::from("out[&annulus_face][0]"))?;
        let out_p1 = out_annulus
            .points
            .get(1)
            .copied()
            .ok_or_else(|| String::from("out[&annulus_face][0].points[1]"))?;
        let out_p2 = out_annulus
            .points
            .get(2)
            .copied()
            .ok_or_else(|| String::from("out[&annulus_face][0].points[2]"))?;
        assert_eq!(out_p1, at_9);
        assert_eq!(out_p2, at_10);

        // A genuinely drifted rim vertex (canonical point ON v=0) still snaps back cleanly.
        let rim_uv = [0.5_f64, 0.0];
        let rim_pt = arr(region.surface().subs(rim_uv[0], rim_uv[1]));
        let mut drifted = vec![FaceArc {
            points: vec![[0.5_f64, 0.02_f64], [0.5_f64, 1.0]],
            ids: vec![0x7600_0000_0000_0002_u64, 0x4000_0000_0000_000d_u64],
            canonical: vec![rim_pt, arr(region.surface().subs(0.5, 1.0))],
            partner: Some(1),
            origin: Some((0, (1, 0))),
            also: Vec::new(),
        }];
        let snapped = place_on_edge(
            &mut drifted,
            annulus_face,
            0x7600_0000_0000_0002_u64,
            rim_uv,
            rim_pt,
            region,
            PlaceEdgeBands {
                surface: rim_curve.band(),
                placed: rim_curve.band(),
                curved: !rim_curve.is_straight(),
            },
        );
        assert_eq!(
            snapped, 1,
            "place_on_edge must still snap an on-rim point whose UV drifted across thin wall"
        );
        let drifted0 = drifted
            .first()
            .and_then(|a| a.points.first())
            .copied()
            .ok_or_else(|| String::from("drifted[0].points[0]"))?;
        assert_eq!(drifted0, rim_uv);
        Ok(())
    }

    #[test]
    fn edge_lists_rejects_displaced_straight_own_seed_off_meridian() -> Result<(), String> {
        use super::super::float_trace::{EdgeFaceSeed, SeedId};
        use super::super::nary::{CarrierClass, LeafBoundary, LeafSolid, RationalNet};

        let quarter_cyl = |leaf_id: u64, cx: f64, z0: f64, z1: f64| -> Result<LeafSolid, String> {
            let r = 5.0_f64;
            let verts = vec![
                [cx + r, 0.0, z0],
                [cx, r, z0],
                [cx - r, 0.0, z0],
                [cx, -r, z0],
                [cx + r, 0.0, z1],
                [cx, r, z1],
                [cx - r, 0.0, z1],
                [cx, -r, z1],
            ];
            let mid_xy = [[r, r], [-r, r], [-r, -r], [r, -r]];
            let w_mid = std::f64::consts::FRAC_1_SQRT_2;
            let ku = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let kv = vec![0.0, 0.0, 1.0, 1.0];
            let mut faces = Vec::with_capacity(6);
            for (k, &[mx_off, my_off]) in mid_xy.iter().enumerate() {
                let a = k;
                let b = (k + 1) % 4;
                let c = b + 4;
                let d = a + 4;
                let mx = cx + mx_off;
                let my = my_off;
                let get_v = |idx: usize| {
                    verts
                        .get(idx)
                        .copied()
                        .ok_or_else(|| format!("vertex {idx}"))
                };
                let net = RationalNet::from_parts(
                    2,
                    1,
                    ku.clone(),
                    kv.clone(),
                    vec![
                        get_v(a)?,
                        [mx, my, z0],
                        get_v(b)?,
                        get_v(d)?,
                        [mx, my, z1],
                        get_v(c)?,
                    ],
                    vec![1.0, w_mid, 1.0, 1.0, w_mid, 1.0],
                    vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                )
                .ok_or_else(|| "quarter cylinder rational net failed".to_string())?;
                faces.push((
                    vec![a, b, c, d],
                    vec![
                        CarrierClass::Circle,
                        CarrierClass::Line,
                        CarrierClass::Circle,
                        CarrierClass::Line,
                    ],
                    Some(net),
                ));
            }
            faces.push((vec![0, 3, 2, 1], vec![CarrierClass::Circle; 4], None));
            faces.push((vec![4, 5, 6, 7], vec![CarrierClass::Circle; 4], None));
            let boundary = LeafBoundary::from_parts_with_nets(verts, faces)
                .ok_or_else(|| "cylinder boundary failed".to_string())?;
            Ok(LeafSolid::from_boundary(leaf_id, boundary))
        };

        let shift = 1.0e-6_f64; // H-3: test fixture radial shift matching coaxial_equal
        let leaves = vec![
            quarter_cyl(0, 0.0, -8.0, 8.0)?,
            quarter_cyl(1, shift, -12.0, 12.0)?,
        ];
        let incidence = Incidence::build(&leaves);
        let mer_key = EdgeKey::new(1, 1, 5);
        let mer_curve = incidence
            .edge(mer_key)
            .ok_or_else(|| "meridian curve missing".to_string())?;
        assert!(mer_curve.is_straight());

        let mer_seed_id = SeedId {
            edge_leaf: 1,
            edge_lo: 1,
            edge_hi: 5,
            other_leaf: 0,
            other_face: 5,
            root: 0,
        };
        let mer_pt = [shift, 5.0, 8.0];
        let sx = 0.5 * shift;
        let sy = (25.0_f64 - sx * sx).sqrt();
        let displaced_rep = [sx, sy, 8.0];
        let seed_class = 0x4000_0000_0000_000e_u64;
        let seeds = vec![EdgeFaceSeed {
            id: mer_seed_id,
            tau: mer_curve.project(mer_pt).t,
            model: mer_pt,
            uv_incident: vec![((1, 0), [1.0, 20.0 / 24.0])],
            uv_other: [0.5, 0.5],
            edge_side_gap: 0.0,
            broadphase_miss: false,
            other_crossed: true,
        }];
        let seed_ids = BTreeMap::from([(mer_seed_id, seed_class)]);
        let (vertex_ids, vertex_points) =
            super::super::identity_table::authored_vertex_classes(&leaves);

        // Displaced class representative half-micrometre off straight meridian 1:1-5 must not list on 1:1-5.
        let displaced_models = BTreeMap::from([(mer_seed_id, displaced_rep)]);
        let displaced_lists = EdgeLists::build(
            &incidence,
            &leaves,
            &EdgeListsBuildInput {
                seeds: &seeds,
                seed_ids: &seed_ids,
                seed_models: &displaced_models,
                vertex_ids: &vertex_ids,
                vertex_points: &vertex_points,
                sampled: &BTreeMap::new(),
                overlay_nodes: None,
                hints: None,
                at_vertex: None,
            },
        );
        assert!(
            displaced_lists.points(mer_key).is_empty(),
            "displaced multi-member seed must not be listed on straight own meridian: {:?}",
            displaced_lists.points(mer_key)
        );

        // When the class representative sits on the straight meridian, listing stays intact.
        let exact_models = BTreeMap::from([(mer_seed_id, mer_pt)]);
        let exact_lists = EdgeLists::build(
            &incidence,
            &leaves,
            &EdgeListsBuildInput {
                seeds: &seeds,
                seed_ids: &seed_ids,
                seed_models: &exact_models,
                vertex_ids: &vertex_ids,
                vertex_points: &vertex_points,
                sampled: &BTreeMap::new(),
                overlay_nodes: None,
                hints: None,
                at_vertex: None,
            },
        );
        assert_eq!(exact_lists.points(mer_key).len(), 1);

        // A seed class promoted to a shared vertex by the identity table (`at_vertex`)
        // keeps construction provenance on its own edge even with a displaced model.
        let promoted_class = 0x7600_0000_0000_0099_u64;
        let at_vertex = BTreeMap::from([(seed_class, promoted_class)]);
        let promoted_lists = EdgeLists::build(
            &incidence,
            &leaves,
            &EdgeListsBuildInput {
                seeds: &seeds,
                seed_ids: &seed_ids,
                seed_models: &displaced_models,
                vertex_ids: &vertex_ids,
                vertex_points: &vertex_points,
                sampled: &BTreeMap::new(),
                overlay_nodes: None,
                hints: None,
                at_vertex: Some(&at_vertex),
            },
        );
        assert_eq!(promoted_lists.points(mer_key).len(), 1);
        Ok(())
    }
}
