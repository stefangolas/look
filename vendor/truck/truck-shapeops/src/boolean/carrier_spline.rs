#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Layer-1 authoritative multi-span rational B-spline surface carriers,
//! Layer-2 ephemeral [`ComputationalSpan`] grids (lazy per-span fast FP + lazy
//! outward-rounded `inari::Interval` Böhm extraction), and hierarchical
//! B-spline support-hull Span-BVH with conservative [`FaceSlab`] OBB culling.
//!
//! Implements Milestone M2 + §7/§10/§11 architectural refinements of
//! `docs/MULTI_SPAN_SPLINE_CARRIERS_BUILD_SPEC.md`:
//! - §2.1 / §4.1: Strict separation of [`ParametricContinuity`],
//!   [`GeometricRegularity`], and [`BoundaryProvenance`] so redundant
//!   multiplicity-`p` knots on smooth splines never mint creases.
//! - §5 / §7: Exact [`NaturalBoundary`] restriction tags and cheap sufficient
//!   [`InjectivityCert`] certificates (projected contraction §7.1 and monotone
//!   loft §7.2) consumable downstream by M3c projection inheritance (P6).
//! - §10: Certified cross-span first-order enclosure [`CrossSpanJet1`]
//!   hulling global `(S, Su, Sv)` across arbitrary span-straddling boxes, while
//!   keeping second derivatives ([`SpanIntervalJet`]) strictly span-scoped.
//! - §11: Lazy hierarchical numerical representation — the Span-BVH is built
//!   directly from local `(du+1) x (dv+1)` B-spline control-point support
//!   hulls with **zero** eager Bézier extraction; both `fp_grid` and
//!   outward-rounded `inari::Interval` `interval_grid` ($P_{\text{exact}} \in [P]$)
//!   are extracted lazily per span on first demand via local Böhm insertion.

use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::{Arc, OnceLock};

use super::interval::{DirCone, Interval};
use truck_base::cgmath64::{InnerSpace, Matrix3, Point3, Vector3, Vector4};
use truck_base::newton::{self, CalcOutput};
use truck_certified::formal::quotient::DeckRank;
use truck_epistemics::realize::{Cause, LocalCause};
use truck_geometry::prelude::NurbsSurface;

use super::enclosure::ROUNDING_PAD;
use super::nary::carrier_bspline::RationalPatch;
use super::nary::{CarrierId, FaceSlab, RationalNet};

/// Outward-rounded 3D axis-aligned bounding box `(lo, hi)`.
pub type Aabb3 = ([f64; 3], [f64; 3]);

/// Interval homogeneous control net `[iu_local][iv_local] -> [X, Y, Z, W]`.
pub type IntervalGrid = Vec<Vec<[Interval; 4]>>;

/// Floating-point homogeneous control net `[iu_local][iv_local] -> [X, Y, Z, W]`.
pub type HomControlGrid = Vec<Vec<[f64; 4]>>;

/// Axis-aligned UV parameter rectangle `((u0, u1), (v0, v1))`.
pub type UvBox = ((f64, f64), (f64, f64));

/// Pair of span indices `((iu, iv), (js, jt))`.
pub type SpanIdxPair = ((usize, usize), (usize, usize));

/// Second-order surface jet `(S, ∂S/∂u, ∂S/∂v, ∂²S/∂u², ∂²S/∂u∂v, ∂²S/∂v²)`.
pub type SurfDerivs2 = (Point3, Vector3, Vector3, Vector3, Vector3, Vector3);

/// Extracted span bounds together with its Layer-2 [`RationalPatch`].
pub type SpanPatchEntry = ((f64, f64), (f64, f64), RationalPatch);

/// Exact natural iso-parameter boundary restriction of an authoritative
/// clamped tensor-product carrier (§5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NaturalBoundary {
    /// Boundary curve `S(u_min, v)`.
    UMin(CarrierId),
    /// Boundary curve `S(u_max, v)`.
    UMax(CarrierId),
    /// Boundary curve `S(u, v_min)`.
    VMin(CarrierId),
    /// Boundary curve `S(u, v_max)`.
    VMax(CarrierId),
}

/// Cheap sufficient carrier injectivity & regularity certificate (§7) over a
/// convex carrier parameter domain `D`, consumable by M3c projection
/// inheritance (P6).
///
/// Failure to obtain a sufficient certificate produces [`Self::Unverified`]
/// (never blocks construction and never implies the carrier is invalid).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InjectivityCert {
    /// §7.1 Projected contraction: fixed linear projection `P: R^3 -> R^2` and
    /// invertible 2x2 preconditioner `C` satisfy
    /// `sup_{x in D} ||I - C * P * DS(x)||_inf <= q_upper < 1` over the convex
    /// carrier domain `D`, certifying global injectivity and rank-2 regularity.
    ProjectedContraction {
        /// Two orthonormal projection rows `[e1, e2]`.
        proj: [[f64; 3]; 2],
        /// Preconditioner matrix `C = (P * DS(mid))^{-1}`.
        precond: [[f64; 2]; 2],
        /// Certified upper bound on `||I - C * P * DS||_inf` (`< 1.0`).
        q_upper: f64,
    },
    /// §7.2 Loft-specific injectivity: along unit `axis`, every `v`-row has
    /// exact constant coordinate `z_j` with strictly monotone `h'(v) >= min_slope > 0`,
    /// and every cross-sectional curve `u -> (X, Y)` is certified injective over `D`.
    MonotoneLoft {
        /// Unit longitudinal axis direction.
        axis: [f64; 3],
        /// Certified strictly positive lower bound on longitudinal slope.
        min_slope: f64,
    },
    /// Neither cheap sufficient certificate succeeded (honest unverified state).
    Unverified,
}

impl InjectivityCert {
    /// Whether this certificate establishes global injectivity on the carrier's
    /// convex parameter domain.
    #[inline]
    pub const fn is_certified(&self) -> bool {
        matches!(
            self,
            Self::ProjectedContraction { .. } | Self::MonotoneLoft { .. }
        )
    }
}

/// Basis-guaranteed parametric continuity `C^(degree - mult)` across an
/// interior knot line.
///
/// Governs numerical algorithm admissibility ONLY — never mints B-rep topology.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParametricContinuity {
    /// `mult >= degree`: basis guarantees only `C^0` (first and second
    /// derivatives must be bounded piecewise on each side).
    BasisC0,
    /// `mult < degree`: basis guarantees `C^order` with `order = degree - mult >= 1`.
    /// Note: `order == 1` (`C¹`) still requires piecewise second-derivative bounds!
    BasisCk {
        /// Guaranteed derivative continuity order (`>= 1`).
        order: u8,
    },
}

/// Actual geometric regularity across an interior knot line, determined from
/// left/right limit unit tangents/normals (never from knot multiplicity alone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeometricRegularity {
    /// Left and right tangent planes match (`G¹+`); redundant high-multiplicity
    /// knots on a smooth spline classify here, not as creases.
    SmoothG1,
    /// Genuine geometric angle/normal jump (physical feature crease).
    CreaseC0,
    /// Degenerate tangent or inconclusive numeric check (handled conservatively).
    Unresolved,
}

/// Authoritative B-rep boundary provenance of an interior knot line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundaryProvenance {
    /// Computational subdivision seam only; NEVER creates output B-rep topology.
    VirtualComputationalSeam,
    /// Authoritative feature boundary (physical profile edge or genuine `C⁰` crease).
    PhysicalBoundary,
}

/// Certified cross-span first-order interval jet `(S, S_u, S_v)` over any
/// global parameter box `[u_lo, u_hi] x [v_lo, v_hi]` (§10), computed by
/// taking the componentwise convex hull over all overlapped spans' lazy
/// outward-rounded `IntervalGrid` restrictions with global chain-rule scaling.
#[derive(Clone, Copy, Debug)]
pub struct CrossSpanJet1 {
    /// Position enclosure `[S_x, S_y, S_z]`.
    pub value: [Interval; 3],
    /// Global first `u`-derivative enclosure.
    pub du: [Interval; 3],
    /// Global first `v`-derivative enclosure.
    pub dv: [Interval; 3],
}

/// Certified span-scoped interval jet `(S, S_u, S_v, S_uu, S_uv, S_vv)` in
/// global carrier parameter derivatives over one sub-box inside a single
/// [`ComputationalSpan`].
///
/// Strictly scoped to a single span cell so second derivatives remain sound
/// even across `C¹`-only interior knot seams where `∂²S` may jump.
#[derive(Clone, Copy, Debug)]
pub struct SpanIntervalJet {
    /// Position enclosure `[S_x, S_y, S_z]`.
    pub value: [Interval; 3],
    /// Global first `u`-derivative enclosure.
    pub du: [Interval; 3],
    /// Global first `v`-derivative enclosure.
    pub dv: [Interval; 3],
    /// Global second `uu`-derivative enclosure (piecewise valid on this span).
    pub duu: [Interval; 3],
    /// Global mixed `uv`-derivative enclosure (piecewise valid on this span).
    pub duv: [Interval; 3],
    /// Global second `vv`-derivative enclosure (piecewise valid on this span).
    pub dvv: [Interval; 3],
}

/// Stack-allocated, origin-shifted rational Bézier evaluator over span-local
/// `[0, 1]^2` for degrees `1..=3 x 1..=3` (zero heap allocations).
#[derive(Clone, Copy, Debug)]
pub struct FastBezier3x3 {
    du: u8,
    dv: u8,
    origin: [f64; 3],
    cp: [[[f64; 4]; 4]; 4],
}

impl FastBezier3x3 {
    /// Builds a stack-allocated span evaluator if `du, dv in 1..=3` and the
    /// homogeneous grid has matching shape.
    pub fn from_grid(du: usize, dv: usize, grid: &[Vec<[f64; 4]>]) -> Option<Self> {
        if du == 0 || dv == 0 || du > 3 || dv > 3 {
            return None;
        }
        if grid.len() != du + 1 || grid.iter().any(|r| r.len() != dv + 1) {
            return None;
        }
        let h00 = *grid.first().and_then(|r| r.first())?;
        let origin = if h00[3] != 0.0 && h00[3].is_finite() {
            [h00[0] / h00[3], h00[1] / h00[3], h00[2] / h00[3]]
        } else {
            [0.0, 0.0, 0.0]
        };
        let mut cp = [[[0.0_f64; 4]; 4]; 4];
        for (cp_row, row) in cp.iter_mut().zip(grid.iter()) {
            for (dst, &h) in cp_row.iter_mut().zip(row.iter()) {
                *dst = [
                    h[0] - h[3] * origin[0],
                    h[1] - h[3] * origin[1],
                    h[2] - h[3] * origin[2],
                    h[3],
                ];
            }
        }
        Some(Self {
            du: du as u8,
            dv: dv as u8,
            origin,
            cp,
        })
    }

    /// Evaluates the surface position at span-local `(xi, eta)`.
    #[inline(always)]
    pub fn eval_subs(&self, xi: f64, eta: f64) -> Point3 {
        let nu = (self.du as usize) + 1;
        let mut rows = [[0.0_f64; 4]; 4];
        for (slot, row_cp) in rows.iter_mut().zip(self.cp.iter()).take(nu) {
            *slot = dc0_3(self.dv, row_cp, eta);
        }
        let h = dc0_3(self.du, &rows, xi);
        let inv_w = 1.0 / h[3];
        Point3::new(
            self.origin[0] + h[0] * inv_w,
            self.origin[1] + h[1] * inv_w,
            self.origin[2] + h[2] * inv_w,
        )
    }

    /// Evaluates `(S, ∂S/∂ξ, ∂S/∂η)` in span-local coordinates.
    #[inline(always)]
    pub fn eval_ders1_local(&self, xi: f64, eta: f64) -> (Point3, Vector3, Vector3) {
        let nu = (self.du as usize) + 1;
        let mut r0 = [[0.0_f64; 4]; 4];
        let mut r1 = [[0.0_f64; 4]; 4];
        for ((r0_slot, r1_slot), row_cp) in r0
            .iter_mut()
            .zip(r1.iter_mut())
            .zip(self.cp.iter())
            .take(nu)
        {
            let (p, pv) = dc1_3(self.dv, row_cp, eta);
            *r0_slot = p;
            *r1_slot = pv;
        }
        let (h, hu) = dc1_3(self.du, &r0, xi);
        let hv = dc0_3(self.du, &r1, xi);
        let inv_w = 1.0 / h[3];
        let dx = h[0] * inv_w;
        let dy = h[1] * inv_w;
        let dz = h[2] * inv_w;
        let su = Vector3::new(
            (hu[0] - hu[3] * dx) * inv_w,
            (hu[1] - hu[3] * dy) * inv_w,
            (hu[2] - hu[3] * dz) * inv_w,
        );
        let sv = Vector3::new(
            (hv[0] - hv[3] * dx) * inv_w,
            (hv[1] - hv[3] * dy) * inv_w,
            (hv[2] - hv[3] * dz) * inv_w,
        );
        (
            Point3::new(
                self.origin[0] + dx,
                self.origin[1] + dy,
                self.origin[2] + dz,
            ),
            su,
            sv,
        )
    }

    /// Evaluates `(S, ∂S/∂ξ, ∂S/∂η, ∂²S/∂ξ², ∂²S/∂ξ∂η, ∂²S/∂η²)` in span-local coordinates.
    #[inline(always)]
    pub fn eval_ders2_local(&self, xi: f64, eta: f64) -> SurfDerivs2 {
        let nu = (self.du as usize) + 1;
        let mut r0 = [[0.0_f64; 4]; 4];
        let mut r1 = [[0.0_f64; 4]; 4];
        let mut r2 = [[0.0_f64; 4]; 4];
        for (((r0_slot, r1_slot), r2_slot), row_cp) in r0
            .iter_mut()
            .zip(r1.iter_mut())
            .zip(r2.iter_mut())
            .zip(self.cp.iter())
            .take(nu)
        {
            let (p, pv, pvv) = dc2_3(self.dv, row_cp, eta);
            *r0_slot = p;
            *r1_slot = pv;
            *r2_slot = pvv;
        }
        let (h, hu, huu) = dc2_3(self.du, &r0, xi);
        let (hv, huv) = dc1_3(self.du, &r1, xi);
        let hvv = dc0_3(self.du, &r2, xi);
        rational_ders2_from_hom(self.origin, h, hu, hv, huu, huv, hvv)
    }
}

/// Lazily extracted floating-point Bézier payload of one [`ComputationalSpan`].
#[derive(Clone, Debug)]
pub struct ExtractedFpSpan {
    /// Fast floating-point homogeneous Bézier control net `[a][b] = [wx, wy, wz, w]`.
    pub fp_grid: Vec<Vec<[f64; 4]>>,
    /// Tighter projected Bézier control points (present iff every Bézier weight > 0).
    pub proj_points: Vec<[f64; 3]>,
    /// Whether every extracted Bézier weight is strictly positive and finite.
    pub all_weights_positive: bool,
    /// Tighter outward-rounded Bézier AABB.
    pub bezier_aabb: Aabb3,
    /// Tighter conservative Bézier oriented slab.
    pub(crate) bezier_slab: Option<FaceSlab>,
    /// Optional stack-allocated fast evaluator when `du, dv in 1..=3`.
    pub fast_bezier: Option<FastBezier3x3>,
    /// Outward-rounded normal cone over this span (when non-degenerate).
    pub normal_cone: Option<DirCone>,
}

/// One computational span of a [`SplineCarrier`].
///
/// Built initially from the local `(du+1) x (dv+1)` B-spline support control
/// hull (zero Bézier extraction per §11). Both [`ExtractedFpSpan`] and the
/// outward-rounded `inari::Interval` [`IntervalGrid`] are extracted lazily on
/// first demand for this span only.
#[derive(Clone, Debug)]
pub struct ComputationalSpan {
    /// Owning carrier identity.
    pub carrier: CarrierId,
    /// Span index along `u`.
    pub iu: usize,
    /// Span index along `v`.
    pub iv: usize,
    /// Last knot index `k` in `knots_u` with `knots_u[k] == u_range.0`.
    ku_idx: usize,
    /// Last knot index `l` in `knots_v` with `knots_v[l] == v_range.0`.
    kv_idx: usize,
    /// Global carrier parameter range along `u`: `(u0, u1)`.
    pub u_range: (f64, f64),
    /// Global carrier parameter range along `v`: `(v0, v1)`.
    pub v_range: (f64, f64),
    /// Polynomial degree along `u`.
    pub du: usize,
    /// Polynomial degree along `v`.
    pub dv: usize,
    /// Local B-spline support projected Euclidean points (`<= (du+1)*(dv+1)`).
    support_points: Vec<[f64; 3]>,
    /// Outward-rounded 3D AABB of the local B-spline support hull.
    pub aabb: Aabb3,
    /// Whether every local B-spline support control weight is strictly positive.
    pub all_weights_positive: bool,
    /// Conservative separating oriented slab from the local B-spline support hull.
    pub(crate) slab: Option<FaceSlab>,
    /// Lazily extracted FP Bézier grid + stack evaluator for this span only.
    fp_cache: LazyFpSpanCache,
    /// Lazily extracted outward-rounded `inari::Interval` Bézier grid (`P_exact ∈ [P]`).
    iv_cache: LazyIvGridCache,
}

impl ComputationalSpan {
    /// Maps global `(u, v)` to span-local `(xi, eta)` clamped to `[0, 1]^2`.
    #[inline]
    pub fn to_local(&self, u: f64, v: f64) -> (f64, f64) {
        let (xi, eta) = self.to_local_unclamped(u, v);
        (xi.clamp(0.0, 1.0), eta.clamp(0.0, 1.0))
    }

    /// Maps global `(u, v)` to unclamped span-local `(xi, eta)`.
    ///
    /// Used by floating-point evaluation and derivative queries so Newton
    /// correctors stepping slightly past the outer carrier boundary see smooth,
    /// derivative-consistent polynomial extrapolation rather than a flat wall.
    #[inline]
    pub fn to_local_unclamped(&self, u: f64, v: f64) -> (f64, f64) {
        let du = self.u_range.1 - self.u_range.0;
        let dv = self.v_range.1 - self.v_range.0;
        let xi = if du > 0.0 {
            (u - self.u_range.0) / du
        } else {
            0.0
        };
        let eta = if dv > 0.0 {
            (v - self.v_range.0) / dv
        } else {
            0.0
        };
        (xi, eta)
    }

    /// Maps span-local `(xi, eta)` to global `(u, v)`.
    #[inline]
    pub fn to_global(&self, xi: f64, eta: f64) -> (f64, f64) {
        (
            self.u_range.0 + xi * (self.u_range.1 - self.u_range.0),
            self.v_range.0 + eta * (self.v_range.1 - self.v_range.0),
        )
    }

    /// Whether the FP Bézier grid for this span has already been extracted.
    #[inline]
    pub fn is_fp_extracted(&self) -> bool {
        self.fp_cache.get().is_some()
    }

    /// Whether the interval Bézier grid for this span has already been extracted.
    #[inline]
    pub fn is_interval_extracted(&self) -> bool {
        self.iv_cache.get().is_some()
    }

    /// Local B-spline support projected Euclidean control points.
    #[inline]
    pub fn support_control_points(&self) -> &[[f64; 3]] {
        &self.support_points
    }
}

/// Kind of a node in [`SpanIndex`]'s hierarchical Span-BVH.
#[derive(Clone, Copy, Debug)]
enum SpanBvhKind {
    Leaf(usize),
    Internal { left: usize, right: usize },
}

/// Node in a hierarchical binary BVH over a carrier's [`ComputationalSpan`] grid.
#[derive(Clone, Debug)]
struct SpanBvhNode {
    aabb: Aabb3,
    all_weights_positive: bool,
    slab: Option<FaceSlab>,
    u_range: (f64, f64),
    v_range: (f64, f64),
    kind: SpanBvhKind,
}

/// Univariate B-spline-to-Bernstein extraction matrix `E` of shape
/// `(degree + 1) x (degree + 1)` stored row-major (`E[a * (d + 1) + r]`),
/// mapping local B-spline support control points `P_r` to Bézier control
/// points `B_a = sum_r E[a, r] * P_r` (Proposition 1.4).
#[derive(Clone, Debug)]
pub struct ExtractionOpFp {
    /// Polynomial degree `d`.
    pub degree: usize,
    /// Row-major `(d + 1) x (d + 1)` extraction weights.
    pub weights: Vec<f64>,
}

/// Outward-rounded interval univariate extraction matrix `E_iv` of shape
/// `(degree + 1) x (degree + 1)` stored row-major (`E[a * (d + 1) + r]`).
#[derive(Clone, Debug)]
pub struct ExtractionOpIv {
    /// Polynomial degree `d`.
    pub degree: usize,
    /// Row-major `(d + 1) x (d + 1)` outward-rounded interval weights.
    pub weights: Vec<Interval>,
}

type LazyFpSpanCache = Arc<OnceLock<Option<ExtractedFpSpan>>>;
type LazyIvGridCache = Arc<OnceLock<Option<IntervalGrid>>>;
type ExtractionOpFpList = Arc<Vec<OnceLock<Option<ExtractionOpFp>>>>;
type ExtractionOpIvList = Arc<Vec<OnceLock<Option<ExtractionOpIv>>>>;
type LazySpanIndexCache = Arc<OnceLock<Option<Arc<SpanIndex>>>>;

/// Reusable lazy separable Bézier extractor (`B = E_u P E_v^T`, Prop. 1.4)
/// caching univariate extraction operators `E_u[iu]` and `E_v[iv]` separately
/// from materialized 2-D patches.
#[derive(Clone, Debug)]
pub struct SeparableExtractor {
    du: usize,
    dv: usize,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    u_spans: Vec<(usize, f64, f64)>,
    v_spans: Vec<(usize, f64, f64)>,
    u_ops_fp: ExtractionOpFpList,
    v_ops_fp: ExtractionOpFpList,
    u_ops_iv: ExtractionOpIvList,
    v_ops_iv: ExtractionOpIvList,
}

impl SeparableExtractor {
    /// Builds a lazy separable extractor for clamped knot vectors `(knots_u, knots_v)`
    /// and degrees `(du, dv)` with zero upfront operator computation.
    pub fn new(du: usize, dv: usize, knots_u: Vec<f64>, knots_v: Vec<f64>) -> Option<Self> {
        let u_spans = knot_span_table(&knots_u, du)?;
        let v_spans = knot_span_table(&knots_v, dv)?;
        let nu = u_spans.len();
        let nv = v_spans.len();
        if nu == 0 || nv == 0 {
            return None;
        }
        let mk_fp = |n: usize| Arc::new((0..n).map(|_| OnceLock::new()).collect::<Vec<_>>());
        let mk_iv = |n: usize| Arc::new((0..n).map(|_| OnceLock::new()).collect::<Vec<_>>());
        Some(Self {
            du,
            dv,
            knots_u,
            knots_v,
            u_spans,
            v_spans,
            u_ops_fp: mk_fp(nu),
            v_ops_fp: mk_fp(nv),
            u_ops_iv: mk_iv(nu),
            v_ops_iv: mk_iv(nv),
        })
    }

    /// Builds a lazy separable extractor directly from a [`RationalNet`].
    pub fn from_net(net: &RationalNet) -> Option<Self> {
        let (du, dv) = net.degrees();
        Self::new(du, dv, net.knots_u().to_vec(), net.knots_v().to_vec())
    }

    /// Number of non-empty spans `(nu, nv)`.
    #[inline]
    pub fn span_counts(&self) -> (usize, usize) {
        (self.u_spans.len(), self.v_spans.len())
    }

    /// Parameter range `(u_range, v_range)` of span `(iu, iv)`.
    #[inline]
    pub fn span_bounds(&self, iu: usize, iv: usize) -> Option<UvBox> {
        let &(_, u0, u1) = self.u_spans.get(iu)?;
        let &(_, v0, v1) = self.v_spans.get(iv)?;
        Some(((u0, u1), (v0, v1)))
    }

    /// Lazily computes or retrieves the cached FP extraction operator `E_u[iu]`.
    pub fn op_u_fp(&self, iu: usize) -> Option<&ExtractionOpFp> {
        let &(ku_idx, _, _) = self.u_spans.get(iu)?;
        let slot = self.u_ops_fp.get(iu)?;
        if let Some(cached) = slot.get() {
            super::witness::event("m3", "extraction_cache_hits");
            return cached.as_ref();
        }
        slot.get_or_init(|| {
            super::witness::event("m3", "extraction_ops_computed");
            compute_1d_extraction_op_fp(&self.knots_u, ku_idx, self.du)
        })
        .as_ref()
    }

    /// Lazily computes or retrieves the cached FP extraction operator `E_v[iv]`.
    pub fn op_v_fp(&self, iv: usize) -> Option<&ExtractionOpFp> {
        let &(kv_idx, _, _) = self.v_spans.get(iv)?;
        let slot = self.v_ops_fp.get(iv)?;
        if let Some(cached) = slot.get() {
            super::witness::event("m3", "extraction_cache_hits");
            return cached.as_ref();
        }
        slot.get_or_init(|| {
            super::witness::event("m3", "extraction_ops_computed");
            compute_1d_extraction_op_fp(&self.knots_v, kv_idx, self.dv)
        })
        .as_ref()
    }

    /// Lazily computes or retrieves the cached outward-rounded interval operator `E_u[iu]`.
    pub fn op_u_iv(&self, iu: usize) -> Option<&ExtractionOpIv> {
        let &(ku_idx, _, _) = self.u_spans.get(iu)?;
        let slot = self.u_ops_iv.get(iu)?;
        if let Some(cached) = slot.get() {
            super::witness::event("m3", "extraction_cache_hits");
            return cached.as_ref();
        }
        slot.get_or_init(|| {
            super::witness::event("m3", "extraction_ops_computed");
            compute_1d_extraction_op_iv(&self.knots_u, ku_idx, self.du)
        })
        .as_ref()
    }

    /// Lazily computes or retrieves the cached outward-rounded interval operator `E_v[iv]`.
    pub fn op_v_iv(&self, iv: usize) -> Option<&ExtractionOpIv> {
        let &(kv_idx, _, _) = self.v_spans.get(iv)?;
        let slot = self.v_ops_iv.get(iv)?;
        if let Some(cached) = slot.get() {
            super::witness::event("m3", "extraction_cache_hits");
            return cached.as_ref();
        }
        slot.get_or_init(|| {
            super::witness::event("m3", "extraction_ops_computed");
            compute_1d_extraction_op_iv(&self.knots_v, kv_idx, self.dv)
        })
        .as_ref()
    }

    /// Extracts one span `(iu, iv)` of a [`RationalNet`] via `B = E_u P E_v^T`,
    /// returning `(homogeneous_bezier_grid, all_weights_positive)`.
    pub fn extract_net_span_fp(
        &self,
        net: &RationalNet,
        iu: usize,
        iv: usize,
    ) -> Option<(HomControlGrid, bool)> {
        let &(ku_idx, _, _) = self.u_spans.get(iu)?;
        let &(kv_idx, _, _) = self.v_spans.get(iv)?;
        let eu = self.op_u_fp(iu)?;
        let ev = self.op_v_fp(iv)?;
        let cu = self.knots_u.len().checked_sub(self.du + 1)?;
        let pts = net.points();
        let wts = net.weights();
        let du = self.du;
        let dv = self.dv;
        // Intermediate T[a][s] = sum_r E_u[a, r] * P[ku_idx - du + r, kv_idx - dv + s]
        let mut temp = vec![vec![[0.0_f64; 4]; dv + 1]; du + 1];
        for r in 0..=du {
            let ci = ku_idx - du + r;
            for s in 0..=dv {
                let cj = kv_idx - dv + s;
                let idx = ci + cu * cj;
                let p = *pts.get(idx)?;
                let w = *wts.get(idx)?;
                let h = [p[0] * w, p[1] * w, p[2] * w, w];
                for (temp_row, eu_row) in temp.iter_mut().zip(eu.weights.chunks_exact(du + 1)) {
                    let e = *eu_row.get(r)?;
                    if e != 0.0 {
                        if let Some(slot) = temp_row.get_mut(s) {
                            for (slot_k, &h_k) in slot.iter_mut().zip(h.iter()) {
                                *slot_k += e * h_k;
                            }
                        }
                    }
                }
            }
        }
        let mut grid = Vec::with_capacity(du + 1);
        let mut all_pos = true;
        for temp_row in &temp {
            let mut out_row = Vec::with_capacity(dv + 1);
            for ev_row in ev.weights.chunks_exact(dv + 1) {
                let mut acc = [0.0_f64; 4];
                for (&e, t) in ev_row.iter().zip(temp_row.iter()) {
                    if e != 0.0 {
                        for (acc_k, &t_k) in acc.iter_mut().zip(t.iter()) {
                            *acc_k += e * t_k;
                        }
                    }
                }
                if !acc[3].is_finite() || acc[3] <= 0.0 {
                    all_pos = false;
                }
                out_row.push(acc);
            }
            grid.push(out_row);
        }
        Some((grid, all_pos))
    }

    /// Number of FP univariate operators computed so far `(u_computed, v_computed)`.
    pub fn computed_fp_op_counts(&self) -> (usize, usize) {
        (
            self.u_ops_fp.iter().filter(|c| c.get().is_some()).count(),
            self.v_ops_fp.iter().filter(|c| c.get().is_some()).count(),
        )
    }
}

/// Authoritative input source for lazy outward-rounded `ctrl_iv` materialization.
#[derive(Clone, Debug)]
enum CtrlIvSource {
    /// Already-homogenized FP control points (`from_nurbs`).
    FromHomogeneousFp,
    /// Euclidean `(points, weights)` from `RationalNet` (`from_net`).
    FromEuclideanNet {
        points: Vec<[f64; 3]>,
        weights: Vec<f64>,
    },
}

/// Authoritative B-spline control data stored on [`SpanIndex`] to drive lazy
/// per-span separable Bézier extraction (`B = E_u P E_v^T`) in both FP and
/// outward-rounded `Interval`.
#[derive(Clone, Debug)]
struct BsplineSource {
    du: usize,
    dv: usize,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    /// Homogeneous floating-point control points `[i][j] = [wx, wy, wz, w]`.
    ctrl_fp: Vec<Vec<[f64; 4]>>,
    /// Input representation used to lazily materialize `ctrl_iv`.
    ctrl_iv_source: CtrlIvSource,
    /// Lazily materialized homogeneous outward-rounded interval control points
    /// `[i][j] = [wx, wy, wz, w]` (deferred until interval extraction runs).
    ctrl_iv: OnceLock<Vec<Vec<[Interval; 4]>>>,
    /// Cached univariate extraction operators along `u` and `v` (Proposition 1.4).
    extractor: SeparableExtractor,
}

impl BsplineSource {
    /// Lazily materializes homogeneous outward-rounded interval control points.
    fn ctrl_iv(&self) -> &[Vec<[Interval; 4]>] {
        self.ctrl_iv.get_or_init(|| match &self.ctrl_iv_source {
            CtrlIvSource::FromHomogeneousFp => self
                .ctrl_fp
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|h| {
                            [
                                iv_point(h[0]),
                                iv_point(h[1]),
                                iv_point(h[2]),
                                iv_point(h[3]),
                            ]
                        })
                        .collect()
                })
                .collect(),
            CtrlIvSource::FromEuclideanNet { points, weights } => {
                let cu = self.ctrl_fp.len();
                let cv = self.ctrl_fp.first().map_or(0, Vec::len);
                let mut out = Vec::with_capacity(cu);
                for i in 0..cu {
                    let mut row = Vec::with_capacity(cv);
                    for j in 0..cv {
                        let idx = i + cu * j;
                        if let (Some(p), Some(&wf)) = (points.get(idx), weights.get(idx)) {
                            let wi = iv_point(wf);
                            row.push([
                                iv_point(p[0]) * wi,
                                iv_point(p[1]) * wi,
                                iv_point(p[2]) * wi,
                                wi,
                            ]);
                        }
                    }
                    out.push(row);
                }
                out
            }
        })
    }
}

/// Hierarchical B-spline support-hull Span-BVH + lazy per-span FP and certified
/// `inari::Interval` Bézier extraction (§11).
#[derive(Clone, Debug)]
pub struct SpanIndex {
    carrier: CarrierId,
    du: usize,
    dv: usize,
    /// Unique knot breakpoints along `u` (`len == nu + 1`).
    u_breaks: Vec<f64>,
    /// Unique knot breakpoints along `v` (`len == nv + 1`).
    v_breaks: Vec<f64>,
    nu: usize,
    nv: usize,
    /// Spans in canonical row-major order `iu * nv + iv`.
    spans: Vec<ComputationalSpan>,
    /// Flat binary BVH built directly from local B-spline support hulls (zero eager Bézier extraction).
    nodes: Vec<SpanBvhNode>,
    root: usize,
    /// Authoritative B-spline net for on-demand single-span Böhm extraction.
    source: Arc<BsplineSource>,
}

impl SpanIndex {
    /// Builds a lazy [`SpanIndex`] directly from a [`NurbsSurface<Vector4>`]
    /// with **zero** eager Bézier extraction.
    pub fn from_nurbs(carrier: CarrierId, surface: &NurbsSurface<Vector4>) -> Option<Self> {
        let bsp = surface.non_rationalized();
        let (du, dv) = bsp.degrees();
        let knots_u = bsp.uknot_vec().as_slice().to_vec();
        let knots_v = bsp.vknot_vec().as_slice().to_vec();
        let ctrl_raw = bsp.control_points();
        let ctrl_fp: Vec<Vec<[f64; 4]>> = ctrl_raw
            .iter()
            .map(|row| row.iter().map(|h| [h.x, h.y, h.z, h.w]).collect())
            .collect();
        let extractor = SeparableExtractor::new(du, dv, knots_u.clone(), knots_v.clone())?;
        Self::build_from_source(
            carrier,
            BsplineSource {
                du,
                dv,
                knots_u,
                knots_v,
                ctrl_fp,
                ctrl_iv_source: CtrlIvSource::FromHomogeneousFp,
                ctrl_iv: OnceLock::new(),
                extractor,
            },
        )
    }

    /// Builds a lazy [`SpanIndex`] directly from an authored [`RationalNet`]
    /// with **zero** eager Bézier extraction, deferring outward-rounded
    /// `Interval` homogenization `[P * w, w]` until interval extraction runs.
    pub fn from_net(carrier: CarrierId, net: &RationalNet) -> Option<Self> {
        let (du, dv) = net.degrees();
        let knots_u = net.knots_u().to_vec();
        let knots_v = net.knots_v().to_vec();
        let cu = knots_u.len().checked_sub(du + 1)?;
        let cv = knots_v.len().checked_sub(dv + 1)?;
        let points = net.points();
        let weights = net.weights();
        if points.len() != cu.checked_mul(cv)? || weights.len() != points.len() {
            return None;
        }
        let mut ctrl_fp = Vec::with_capacity(cu);
        for i in 0..cu {
            let mut row_fp = Vec::with_capacity(cv);
            for j in 0..cv {
                let idx = i + cu * j;
                let p = *points.get(idx)?;
                let wf = *weights.get(idx)?;
                row_fp.push([p[0] * wf, p[1] * wf, p[2] * wf, wf]);
            }
            ctrl_fp.push(row_fp);
        }
        let extractor = SeparableExtractor::new(du, dv, knots_u.clone(), knots_v.clone())?;
        Self::build_from_source(
            carrier,
            BsplineSource {
                du,
                dv,
                knots_u,
                knots_v,
                ctrl_fp,
                ctrl_iv_source: CtrlIvSource::FromEuclideanNet {
                    points: points.to_vec(),
                    weights: weights.to_vec(),
                },
                ctrl_iv: OnceLock::new(),
                extractor,
            },
        )
    }

    fn build_from_source(carrier: CarrierId, source: BsplineSource) -> Option<Self> {
        let (du, dv) = (source.du, source.dv);
        if du == 0 || dv == 0 || source.ctrl_fp.first().is_none_or(Vec::is_empty) {
            return None;
        }
        let cu = source.ctrl_fp.len();
        let cv = source.ctrl_fp.first().map_or(0, Vec::len);
        if source.knots_u.len() != cu + du + 1 || source.knots_v.len() != cv + dv + 1 {
            return None;
        }
        let u_spans = knot_span_table(&source.knots_u, du)?;
        let v_spans = knot_span_table(&source.knots_v, dv)?;
        let nu = u_spans.len();
        let nv = v_spans.len();
        if nu == 0 || nv == 0 {
            return None;
        }
        let mut u_breaks = Vec::with_capacity(nu + 1);
        u_breaks.push(u_spans.first()?.1);
        for &(_, _, u1) in &u_spans {
            u_breaks.push(u1);
        }
        let mut v_breaks = Vec::with_capacity(nv + 1);
        v_breaks.push(v_spans.first()?.1);
        for &(_, _, v1) in &v_spans {
            v_breaks.push(v1);
        }

        let mut spans = Vec::with_capacity(nu * nv);
        for (iu, &(ku_idx, u0, u1)) in u_spans.iter().enumerate() {
            for (iv, &(kv_idx, v0, v1)) in v_spans.iter().enumerate() {
                let (all_weights_positive, support_points, aabb) =
                    support_window_hull(&source.ctrl_fp, ku_idx - du, ku_idx, kv_idx - dv, kv_idx);
                let slab = if all_weights_positive {
                    compute_support_slab(du, dv, &support_points)
                } else {
                    None
                };
                spans.push(ComputationalSpan {
                    carrier,
                    iu,
                    iv,
                    ku_idx,
                    kv_idx,
                    u_range: (u0, u1),
                    v_range: (v0, v1),
                    du,
                    dv,
                    support_points,
                    aabb,
                    all_weights_positive,
                    slab,
                    fp_cache: Arc::new(OnceLock::new()),
                    iv_cache: Arc::new(OnceLock::new()),
                });
            }
        }
        let mut nodes = Vec::with_capacity(2 * spans.len());
        let root = build_bvh_recursive(&spans, 0, nu, 0, nv, nv, &mut nodes)?;
        Some(Self {
            carrier,
            du,
            dv,
            u_breaks,
            v_breaks,
            nu,
            nv,
            spans,
            nodes,
            root,
            source: Arc::new(source),
        })
    }

    /// Owning carrier identity.
    #[inline]
    pub fn carrier(&self) -> CarrierId {
        self.carrier
    }

    /// Number of spans `(nu, nv)`.
    #[inline]
    pub fn span_counts(&self) -> (usize, usize) {
        (self.nu, self.nv)
    }

    /// Polynomial degrees `(du, dv)`.
    #[inline]
    pub fn degrees(&self) -> (usize, usize) {
        (self.du, self.dv)
    }

    /// Unique knot breakpoints along `u` (`len == nu + 1`).
    #[inline]
    pub fn u_breaks(&self) -> &[f64] {
        &self.u_breaks
    }

    /// Unique knot breakpoints along `v` (`len == nv + 1`).
    #[inline]
    pub fn v_breaks(&self) -> &[f64] {
        &self.v_breaks
    }

    /// All spans in canonical row-major order `iu * nv + iv`.
    #[inline]
    pub fn spans(&self) -> &[ComputationalSpan] {
        &self.spans
    }

    /// Returns span `(iu, iv)`.
    #[inline]
    pub fn span(&self, iu: usize, iv: usize) -> Option<&ComputationalSpan> {
        if iu < self.nu && iv < self.nv {
            self.spans.get(iu * self.nv + iv)
        } else {
            None
        }
    }

    /// Number of spans whose FP Bézier grid has actually been extracted so far (§43).
    pub fn extracted_fp_span_count(&self) -> usize {
        self.spans.iter().filter(|s| s.is_fp_extracted()).count()
    }

    /// Number of spans whose certified interval Bézier grid has actually been extracted so far (§43).
    pub fn extracted_interval_span_count(&self) -> usize {
        self.spans
            .iter()
            .filter(|s| s.is_interval_extracted())
            .count()
    }

    /// Root outward-rounded AABB enclosing the entire surface (from local B-spline support hulls).
    #[inline]
    pub fn root_aabb(&self) -> Aabb3 {
        self.nodes
            .get(self.root)
            .map_or(([f64::NAN; 3], [f64::NAN; 3]), |node| node.aabb)
    }

    /// Locates span indices `(iu, iv)` containing global `(u, v)` in `O(log nu + log nv)`.
    #[inline]
    pub fn locate_span(&self, u: f64, v: f64) -> (usize, usize) {
        (
            locate_axis_span(&self.u_breaks, self.nu, u),
            locate_axis_span(&self.v_breaks, self.nv, v),
        )
    }

    /// Lazily extracts and returns the FP Bézier payload for span `(iu, iv)` ONLY.
    pub fn fp_span(&self, iu: usize, iv: usize) -> Option<&ExtractedFpSpan> {
        let span = self.span(iu, iv)?;
        span.fp_cache
            .get_or_init(|| {
                super::witness::event("m2", "span_fp_extracted");
                let grid = extract_single_span_fp(&self.source, iu, iv, span.ku_idx, span.kv_idx)?;
                let (all_weights_positive, proj_points, bezier_aabb) = span_hull_and_points(&grid);
                let fast_bezier = FastBezier3x3::from_grid(self.du, self.dv, &grid);
                let bezier_slab = if all_weights_positive {
                    compute_span_slab(self.du, self.dv, &grid, &proj_points)
                } else {
                    None
                };
                let normal_cone = if all_weights_positive {
                    compute_span_normal_cone_fp(&grid, span.u_range, span.v_range)
                } else {
                    None
                };
                Some(ExtractedFpSpan {
                    fp_grid: grid,
                    proj_points,
                    all_weights_positive,
                    bezier_aabb,
                    bezier_slab,
                    fast_bezier,
                    normal_cone,
                })
            })
            .as_ref()
    }

    /// Lazily extracts and returns the outward-rounded `inari::Interval` Bézier
    /// enclosure grid (`P_exact ∈ [P]`) for span `(iu, iv)` ONLY via separable
    /// cached univariate interval extraction (`B = E_u P E_v^T`).
    pub fn interval_grid(&self, iu: usize, iv: usize) -> Option<&IntervalGrid> {
        let span = self.span(iu, iv)?;
        span.iv_cache
            .get_or_init(|| {
                super::witness::event("m2", "span_iv_extracted");
                extract_single_span_interval(&self.source, iu, iv, span.ku_idx, span.kv_idx)
            })
            .as_ref()
    }

    /// Exposes the shared separable extraction cache of this [`SpanIndex`].
    #[inline]
    pub fn separable_extractor(&self) -> &SeparableExtractor {
        &self.source.extractor
    }

    /// Builds a Layer-2 single-span [`RationalPatch`] over `[0, 1]^2` for span `(iu, iv)`.
    pub fn span_rational_patch(&self, iu: usize, iv: usize) -> Result<RationalPatch, Cause> {
        let fp = self.fp_span(iu, iv).ok_or_else(|| {
            Cause::Local(Box::new(LocalCause {
                backing: truck_epistemics::realize::Backing::Inconclusive,
                kind: truck_epistemics::realize::RefusalKind::ChartExhausted,
                leaves: Vec::new(),
                evidence: truck_epistemics::realize::Evidence::default(),
                partial: None,
            }))
        })?;
        rational_patch_from_grid(self.du, self.dv, &fp.fp_grid)
    }

    /// Fast floating-point evaluation of `S(u, v)` via lazy single-span extraction
    /// + stack De Casteljau.
    #[inline]
    pub fn eval_subs(&self, u: f64, v: f64) -> Point3 {
        let (iu, iv) = self.locate_span(u, v);
        if let (Some(span), Some(fp)) = (self.span(iu, iv), self.fp_span(iu, iv)) {
            let (xi, eta) = span.to_local_unclamped(u, v);
            eval_fp_subs(fp, xi, eta)
        } else {
            Point3::new(f64::NAN, f64::NAN, f64::NAN)
        }
    }

    /// Fast floating-point single-pass evaluation of `(S, ∂S/∂u, ∂S/∂v)`.
    #[inline]
    pub fn eval_ders1(&self, u: f64, v: f64) -> (Point3, Vector3, Vector3) {
        let (iu, iv) = self.locate_span(u, v);
        if let (Some(span), Some(fp)) = (self.span(iu, iv), self.fp_span(iu, iv)) {
            let (xi, eta) = span.to_local_unclamped(u, v);
            eval_fp_ders1_global(fp, span.u_range, span.v_range, xi, eta)
        } else {
            let nan = Vector3::new(f64::NAN, f64::NAN, f64::NAN);
            (Point3::new(f64::NAN, f64::NAN, f64::NAN), nan, nan)
        }
    }

    /// Fast floating-point single-pass evaluation of
    /// `(S, ∂S/∂u, ∂S/∂v, ∂²S/∂u², ∂²S/∂u∂v, ∂²S/∂v²)`.
    #[inline]
    pub fn eval_ders2(&self, u: f64, v: f64) -> SurfDerivs2 {
        let (iu, iv) = self.locate_span(u, v);
        if let (Some(span), Some(fp)) = (self.span(iu, iv), self.fp_span(iu, iv)) {
            let (xi, eta) = span.to_local_unclamped(u, v);
            eval_fp_ders2_global(fp, span.u_range, span.v_range, xi, eta)
        } else {
            let nan = Vector3::new(f64::NAN, f64::NAN, f64::NAN);
            (
                Point3::new(f64::NAN, f64::NAN, f64::NAN),
                nan,
                nan,
                nan,
                nan,
                nan,
            )
        }
    }

    /// Fast floating-point unit normal at `(u, v)`.
    #[inline]
    pub fn normal(&self, u: f64, v: f64) -> Vector3 {
        let (_, su, sv) = self.eval_ders1(u, v);
        su.cross(sv).normalize()
    }

    /// Certified outward-rounded 3D AABB enclosure of `S` over global
    /// `[u0, u1] x [v0, v1]`, using lazy per-span `interval_grid` de Casteljau
    /// restriction. Returns `None` if any restricted weight interval contains `<= 0`.
    pub fn enclose_subbox(&self, u: (f64, f64), v: (f64, f64)) -> Option<Aabb3> {
        let (ulo, uhi) = (u.0.min(u.1), u.0.max(u.1));
        let (vlo, vhi) = (v.0.min(v.1), v.0.max(v.1));
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let mut any = false;
        for (iu, u_pair) in self.u_breaks.windows(2).enumerate() {
            let &[su0, su1] = u_pair else {
                continue;
            };
            let su = (su0, su1);
            let a0 = ulo.max(su.0);
            let a1 = uhi.min(su.1);
            if a0 > a1 || (ulo < uhi && a0 == a1) {
                continue;
            }
            for (iv, v_pair) in self.v_breaks.windows(2).enumerate() {
                let &[sv0, sv1] = v_pair else {
                    continue;
                };
                let sv = (sv0, sv1);
                let b0 = vlo.max(sv.0);
                let b1 = vhi.min(sv.1);
                if b0 > b1 || (vlo < vhi && b0 == b1) {
                    continue;
                }
                let igrid = self.interval_grid(iu, iv)?;
                let (s0, s1) = global_to_local_interval_pair(a0, a1, su)?;
                let (t0, t1) = global_to_local_interval_pair(b0, b1, sv)?;
                let restricted = restrict_interval_grid(igrid, s0, s1, t0, t1)?;
                for row in &restricted {
                    for h in row {
                        if h[3].inf().is_nan() || h[3].inf() <= 0.0 || !h[3].sup().is_finite() {
                            return None;
                        }
                        for ((&h_c, lo_ref), hi_ref) in
                            h.iter().zip(lo.iter_mut()).zip(hi.iter_mut())
                        {
                            let coord = h_c / h[3];
                            if coord.is_empty()
                                || !coord.inf().is_finite()
                                || !coord.sup().is_finite()
                            {
                                return None;
                            }
                            *lo_ref = lo_ref.min(coord.inf());
                            *hi_ref = hi_ref.max(coord.sup());
                        }
                    }
                }
                any = true;
            }
        }
        any.then_some((lo, hi))
    }

    /// Whether every control weight across all spans is strictly positive and finite,
    /// guaranteeing the convex-hull property (`S(u,v)` inside each span's `aabb`).
    #[inline]
    pub fn all_weights_positive(&self) -> bool {
        self.nodes
            .get(self.root)
            .is_some_and(|node| node.all_weights_positive)
    }

    /// Fast floating-point conservative bounding box over global sub-box
    /// `u x v` padded by `ROUNDING_PAD`, using precomputed `span.aabb` without
    /// triggering lazy outward-rounded `inari::Interval` Böhm extraction.
    ///
    /// Intended for non-certifying broadphase / `EdgeCurve::may_reach` pruning
    /// on the graded hot path; certified enclosure paths must use [`Self::enclose_subbox`].
    pub fn enclose_subbox_fp(&self, u: (f64, f64), v: (f64, f64)) -> Option<Aabb3> {
        if !self.all_weights_positive() {
            return None;
        }
        let (ulo, uhi) = (u.0.min(u.1), u.0.max(u.1));
        let (vlo, vhi) = (v.0.min(v.1), v.0.max(v.1));
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let mut any = false;
        for (iu, u_pair) in self.u_breaks.windows(2).enumerate() {
            let &[su0, su1] = u_pair else {
                continue;
            };
            let su = (su0, su1);
            let a0 = ulo.max(su.0);
            let a1 = uhi.min(su.1);
            if a0 > a1 || (ulo < uhi && a0 == a1) {
                continue;
            }
            for (iv, v_pair) in self.v_breaks.windows(2).enumerate() {
                let &[sv0, sv1] = v_pair else {
                    continue;
                };
                let sv = (sv0, sv1);
                let b0 = vlo.max(sv.0);
                let b1 = vhi.min(sv.1);
                if b0 > b1 || (vlo < vhi && b0 == b1) {
                    continue;
                }
                let span = self.span(iu, iv)?;
                for ((lo_k, hi_k), (&sb0, &sb1)) in lo
                    .iter_mut()
                    .zip(hi.iter_mut())
                    .zip(span.aabb.0.iter().zip(span.aabb.1.iter()))
                {
                    *lo_k = lo_k.min(sb0);
                    *hi_k = hi_k.max(sb1);
                }
                any = true;
            }
        }
        any.then_some((lo, hi))
    }

    /// Fast zero-allocation conservative test: does `bbox` (padded by `pad`)
    /// overlap at least one span's outward-rounded B-spline support hull AABB?
    /// Returns `false` only when the BVH proves complete disjointness.
    pub fn aabb_overlaps_any_span(&self, bbox: [[f64; 3]; 2], pad: f64) -> bool {
        if !self.all_weights_positive() {
            return true;
        }
        let target = (
            [bbox[0][0] - pad, bbox[0][1] - pad, bbox[0][2] - pad],
            [bbox[1][0] + pad, bbox[1][1] + pad, bbox[1][2] + pad],
        );
        let overlaps = |a: Aabb3, b: Aabb3| -> bool {
            !(a.1[0] < b.0[0]
                || b.1[0] < a.0[0]
                || a.1[1] < b.0[1]
                || b.1[1] < a.0[1]
                || a.1[2] < b.0[2]
                || b.1[2] < a.0[2])
        };
        if !overlaps(self.root_aabb(), target) {
            return false;
        }
        let mut stack_buf = [0usize; 64];
        let mut sp = 1usize;
        stack_buf[0] = self.root;
        let mut spill: Vec<usize> = Vec::new();
        while sp > 0 || !spill.is_empty() {
            let node_idx = if let Some(idx) = spill.pop() {
                idx
            } else {
                sp -= 1;
                stack_buf[sp]
            };
            let Some(node) = self.nodes.get(node_idx) else {
                continue;
            };
            if !overlaps(node.aabb, target) {
                continue;
            }
            match node.kind {
                SpanBvhKind::Leaf(_) => return true,
                SpanBvhKind::Internal { left, right } => {
                    for child in [left, right] {
                        if sp < stack_buf.len() {
                            stack_buf[sp] = child;
                            sp += 1;
                        } else {
                            spill.push(child);
                        }
                    }
                }
            }
        }
        false
    }

    /// Returns the union `(u_range, v_range)` of spans whose conservative
    /// support-hull AABB overlaps `other_bbox` (`[lo, hi]`), or `None` if zero
    /// spans overlap (instant disjointness pruning for multi-span pairs).
    pub fn overlapping_uv_domain(&self, other_bbox: [[f64; 3]; 2]) -> Option<([f64; 2], [f64; 2])> {
        // Without strictly positive weights, control-point AABBs are not valid
        // convex-hull enclosures: conservatively return the full domain.
        if !self.all_weights_positive() {
            let u0 = self.u_breaks.first().copied().unwrap_or(0.0);
            let u1 = self.u_breaks.last().copied().unwrap_or(1.0);
            let v0 = self.v_breaks.first().copied().unwrap_or(0.0);
            let v1 = self.v_breaks.last().copied().unwrap_or(1.0);
            return Some(([u0, u1], [v0, v1]));
        }
        let pad = crate::boolean::incidence::exact_at(&[other_bbox[0], other_bbox[1]]);
        let overlaps = |a: Aabb3, b: Aabb3| -> bool {
            !(a.1[0] + pad < b.0[0]
                || b.1[0] + pad < a.0[0]
                || a.1[1] + pad < b.0[1]
                || b.1[1] + pad < a.0[1]
                || a.1[2] + pad < b.0[2]
                || b.1[2] + pad < a.0[2])
        };
        let target = (other_bbox[0], other_bbox[1]);
        if !overlaps(self.root_aabb(), target) {
            return None;
        }
        let mut u_lo = f64::INFINITY;
        let mut u_hi = f64::NEG_INFINITY;
        let mut v_lo = f64::INFINITY;
        let mut v_hi = f64::NEG_INFINITY;
        let mut any = false;
        let mut stack = vec![self.root];
        while let Some(node_idx) = stack.pop() {
            let Some(node) = self.nodes.get(node_idx) else {
                continue;
            };
            if !overlaps(node.aabb, target) {
                continue;
            }
            match node.kind {
                SpanBvhKind::Leaf(span_idx) => {
                    if let Some(span) = self.spans.get(span_idx) {
                        u_lo = u_lo.min(span.u_range.0);
                        u_hi = u_hi.max(span.u_range.1);
                        v_lo = v_lo.min(span.v_range.0);
                        v_hi = v_hi.max(span.v_range.1);
                        any = true;
                    }
                }
                SpanBvhKind::Internal { left, right } => {
                    stack.push(left);
                    stack.push(right);
                }
            }
        }
        any.then_some(([u_lo, u_hi], [v_lo, v_hi]))
    }

    /// Certified cross-span first-order enclosure `(S, S_u, S_v)` over an
    /// arbitrary global parameter box `u_iv x v_iv` (§10).
    ///
    /// Restricts and evaluates each overlapped span's lazy `interval_grid` in
    /// global derivatives (scaled by `1 / [Δu]`, `1 / [Δv]`) and takes the
    /// exact componentwise interval convex hull across all overlapped spans.
    /// Does NOT cross-span hull second derivatives (use [`Self::interval_jet`]
    /// on a single span for piecewise `D²S`).
    pub fn enclose_jet1_cross_span(&self, u_iv: Interval, v_iv: Interval) -> Option<CrossSpanJet1> {
        if u_iv.is_empty()
            || v_iv.is_empty()
            || !u_iv.inf().is_finite()
            || !u_iv.sup().is_finite()
            || !v_iv.inf().is_finite()
            || !v_iv.sup().is_finite()
        {
            return None;
        }
        let mut val_acc: Option<[Interval; 3]> = None;
        let mut du_acc: Option<[Interval; 3]> = None;
        let mut dv_acc: Option<[Interval; 3]> = None;

        for (iu, u_pair) in self.u_breaks.windows(2).enumerate() {
            let &[su0, su1] = u_pair else {
                continue;
            };
            let su = (su0, su1);
            let a0 = u_iv.inf().max(su.0);
            let a1 = u_iv.sup().min(su.1);
            if a0 > a1 {
                continue;
            }
            let du_span = iv_point(su.1) - iv_point(su.0);
            if du_span.inf().is_nan() || du_span.inf() <= 0.0 {
                return None;
            }
            let (s0, s1) = global_to_local_interval_pair(a0, a1, su)?;

            for (iv, v_pair) in self.v_breaks.windows(2).enumerate() {
                let &[sv0, sv1] = v_pair else {
                    continue;
                };
                let sv = (sv0, sv1);
                let b0 = v_iv.inf().max(sv.0);
                let b1 = v_iv.sup().min(sv.1);
                if b0 > b1 {
                    continue;
                }
                let dv_span = iv_point(sv.1) - iv_point(sv.0);
                if dv_span.inf().is_nan() || dv_span.inf() <= 0.0 {
                    return None;
                }
                let (t0, t1) = global_to_local_interval_pair(b0, b1, sv)?;

                let igrid = self.interval_grid(iu, iv)?;
                let (v3, du3, dv3) =
                    enclose_interval_jet1_on_grid(igrid, s0, s1, t0, t1, du_span, dv_span)?;
                val_acc = Some(match val_acc {
                    None => v3,
                    Some(prev) => hull3(prev, v3),
                });
                du_acc = Some(match du_acc {
                    None => du3,
                    Some(prev) => hull3(prev, du3),
                });
                dv_acc = Some(match dv_acc {
                    None => dv3,
                    Some(prev) => hull3(prev, dv3),
                });
            }
        }
        Some(CrossSpanJet1 {
            value: val_acc?,
            du: du_acc?,
            dv: dv_acc?,
        })
    }

    /// Certified span-scoped interval jet `(S, Su, Sv, Suu, Suv, Svv)` over a
    /// local parameter box `xi_iv x eta_iv ⊆ [0, 1]^2` inside a single span `(iu, iv)`.
    ///
    /// Returns `None` if the interval denominator can reach zero on the box.
    pub fn interval_jet(
        &self,
        iu: usize,
        iv: usize,
        xi_iv: Interval,
        eta_iv: Interval,
    ) -> Option<SpanIntervalJet> {
        let span = self.span(iu, iv)?;
        let igrid = self.interval_grid(iu, iv)?;
        let du_iv = iv_point(span.u_range.1) - iv_point(span.u_range.0);
        let dv_iv = iv_point(span.v_range.1) - iv_point(span.v_range.0);
        if du_iv.inf().is_nan() || du_iv.inf() <= 0.0 || dv_iv.inf().is_nan() || dv_iv.inf() <= 0.0
        {
            return None;
        }
        eval_interval_jet_on_grid(igrid, xi_iv, eta_iv, du_iv, dv_iv)
    }

    /// Exact branch-and-bound nearest-parameter search over the lazy support-hull
    /// Span-BVH (§9.1, §11).
    ///
    /// Pruned spans never trigger Bézier extraction. Early termination occurs
    /// **only when** the minimum remaining AABB lower-bound distance in the queue
    /// strictly exceeds the best verified surface-point distance.
    pub fn nearest_uv(
        &self,
        point: Point3,
        range: Option<UvBox>,
        trials: usize,
    ) -> Option<(f64, f64)> {
        if !point.x.is_finite() || !point.y.is_finite() || !point.z.is_finite() {
            return None;
        }
        let target = [point.x, point.y, point.z];
        let mut heap: BinaryHeap<BvhQueueEntry> = BinaryHeap::new();
        let root_node = &self.nodes[self.root];
        if let Some(r) = range {
            if !ranges_overlap(root_node.u_range, r.0) || !ranges_overlap(root_node.v_range, r.1) {
                return None;
            }
        }
        let root_lb = if root_node.all_weights_positive {
            aabb_point_dist_sq(&root_node.aabb, target)
        } else {
            0.0
        };
        heap.push(BvhQueueEntry {
            dist_sq: root_lb,
            node_idx: self.root,
        });

        let mut best_dist_sq = f64::INFINITY;
        let mut best_uv: Option<(f64, f64)> = None;

        while let Some(entry) = heap.pop() {
            // Sound branch-and-bound termination: every remaining node in the
            // min-heap has support-AABB lower bound >= entry.dist_sq > best_dist_sq.
            if entry.dist_sq > best_dist_sq {
                break;
            }
            let node = &self.nodes[entry.node_idx];
            match node.kind {
                SpanBvhKind::Internal { left, right } => {
                    for child_idx in [left, right] {
                        let child = &self.nodes[child_idx];
                        if let Some(r) = range {
                            if !ranges_overlap(child.u_range, r.0)
                                || !ranges_overlap(child.v_range, r.1)
                            {
                                continue;
                            }
                        }
                        let lb = if child.all_weights_positive {
                            aabb_point_dist_sq(&child.aabb, target)
                        } else {
                            0.0
                        };
                        if lb <= best_dist_sq {
                            heap.push(BvhQueueEntry {
                                dist_sq: lb,
                                node_idx: child_idx,
                            });
                        }
                    }
                }
                SpanBvhKind::Leaf(span_idx) => {
                    let span = &self.spans[span_idx];
                    let (xi_range, eta_range) = match range {
                        Some((ur, vr)) => {
                            let a0 = ur.0.max(span.u_range.0);
                            let a1 = ur.1.min(span.u_range.1);
                            let b0 = vr.0.max(span.v_range.0);
                            let b1 = vr.1.min(span.v_range.1);
                            if a0 > a1 || b0 > b1 {
                                continue;
                            }
                            let (x0, y0) = span.to_local(a0, b0);
                            let (x1, y1) = span.to_local(a1, b1);
                            ((x0.min(x1), x0.max(x1)), (y0.min(y1), y0.max(y1)))
                        }
                        None => ((0.0, 1.0), (0.0, 1.0)),
                    };
                    let Some(fp) = self.fp_span(span.iu, span.iv) else {
                        continue;
                    };
                    if let Some((uv, d2)) =
                        nearest_on_span(span, fp, point, xi_range, eta_range, trials)
                    {
                        if d2 < best_dist_sq {
                            best_dist_sq = d2;
                            best_uv = Some(uv);
                        }
                    }
                }
            }
        }
        best_uv
    }

    /// Coupled hierarchical Span-BVH traversal against `other` using ONLY local
    /// B-spline support AABBs and support [`FaceSlab`]s (§6.1, §9.2, §11).
    ///
    /// Pruned subtrees and span pairs perform **zero** Bézier extractions.
    /// Returns surviving leaf span pairs `((iu, iv), (js, jt))` in canonical order.
    pub fn active_span_pairs(&self, other: &SpanIndex) -> Vec<SpanIdxPair> {
        let mut active = Vec::new();
        let mut stack = vec![(self.root, other.root)];
        let mut visited = 0u64;
        while let Some((na_idx, nb_idx)) = stack.pop() {
            visited += 1;
            let (Some(na), Some(nb)) = (self.nodes.get(na_idx), other.nodes.get(nb_idx)) else {
                continue;
            };
            if na.all_weights_positive && nb.all_weights_positive {
                if aabb_disjoint(&na.aabb, &nb.aabb) {
                    continue;
                }
                if let Some(slab_a) = na.slab {
                    if slab_separates_aabb(slab_a, &nb.aabb) {
                        continue;
                    }
                }
                if let Some(slab_b) = nb.slab {
                    if slab_separates_aabb(slab_b, &na.aabb) {
                        continue;
                    }
                }
            }
            match (na.kind, nb.kind) {
                (SpanBvhKind::Leaf(sa_idx), SpanBvhKind::Leaf(sb_idx)) => {
                    let (Some(sa), Some(sb)) = (self.spans.get(sa_idx), other.spans.get(sb_idx))
                    else {
                        continue;
                    };
                    if sa.all_weights_positive && sb.all_weights_positive {
                        if let Some(slab_a) = sa.slab {
                            if slab_separates_points(slab_a, &sb.support_points) {
                                continue;
                            }
                        }
                        if let Some(slab_b) = sb.slab {
                            if slab_separates_points(slab_b, &sa.support_points) {
                                continue;
                            }
                        }
                    }
                    active.push(((sa.iu, sa.iv), (sb.iu, sb.iv)));
                }
                (
                    SpanBvhKind::Internal {
                        left: la,
                        right: ra,
                    },
                    SpanBvhKind::Leaf(_),
                ) => {
                    stack.push((ra, nb_idx));
                    stack.push((la, nb_idx));
                }
                (
                    SpanBvhKind::Leaf(_),
                    SpanBvhKind::Internal {
                        left: lb,
                        right: rb,
                    },
                ) => {
                    stack.push((na_idx, rb));
                    stack.push((na_idx, lb));
                }
                (
                    SpanBvhKind::Internal {
                        left: la,
                        right: ra,
                    },
                    SpanBvhKind::Internal {
                        left: lb,
                        right: rb,
                    },
                ) => {
                    if aabb_diag_sq(&na.aabb) >= aabb_diag_sq(&nb.aabb) {
                        stack.push((ra, nb_idx));
                        stack.push((la, nb_idx));
                    } else {
                        stack.push((na_idx, rb));
                        stack.push((na_idx, lb));
                    }
                }
            }
        }
        active.sort_unstable();
        super::witness::event_by("m0", "span_node_pairs_visited", visited); // @witness(m0.span_node_pairs_visited)
        super::witness::event_by("m0", "span_pairs_active", active.len() as u64); // @witness(m0.span_pairs_active)
        active
    }

    /// Returns `true` iff hierarchical support-hull Span-BVH + lazy Bézier
    /// [`FaceSlab`] refinement (up to [`THIN_SHELL_SUBDIV_DEPTH`] on surviving
    /// leaf pairs per §9.2 & §11) proves that `self` and `other` are strictly
    /// disjoint.
    ///
    /// Notice the progressive hierarchy:
    /// 1. Root & internal B-spline support AABBs + support slabs (zero Bézier extraction).
    /// 2. Surviving leaf pairs lazily extract ONLY those spans' FP Bézier nets
    ///    and run adaptive de Casteljau slab halving.
    pub fn coupled_disjoint(&self, other: &SpanIndex) -> bool {
        let active = self.active_span_pairs(other);
        if active.is_empty() {
            return true;
        }
        for ((iu, iv), (js, jt)) in active {
            let Some(fp_a) = self.fp_span(iu, iv) else {
                return false;
            };
            let Some(fp_b) = other.fp_span(js, jt) else {
                return false;
            };
            if !fp_a.all_weights_positive || !fp_b.all_weights_positive {
                return false;
            }
            if aabb_disjoint(&fp_a.bezier_aabb, &fp_b.bezier_aabb) {
                super::witness::event("m2", "bvh_slab_pruned");
                continue;
            }
            if let Some(sa) = fp_a.bezier_slab {
                if slab_separates_points(sa, &fp_b.proj_points) {
                    super::witness::event("m2", "bvh_slab_pruned");
                    continue;
                }
            }
            if let Some(sb) = fp_b.bezier_slab {
                if slab_separates_points(sb, &fp_a.proj_points) {
                    super::witness::event("m2", "bvh_slab_pruned");
                    continue;
                }
            }
            if !subgrids_disjoint(
                self.du,
                self.dv,
                &fp_a.fp_grid,
                other.du,
                other.dv,
                &fp_b.fp_grid,
                THIN_SHELL_SUBDIV_DEPTH,
            ) {
                return false;
            }
        }
        true
    }
}

/// Authoritative Layer-1 multi-span rational B-spline surface carrier (§4.1).
#[derive(Clone, Debug)]
pub struct SplineCarrier {
    /// Stable carrier identity within its owning `LeafBoundary`.
    pub id: CarrierId,
    /// Exact input rational B-spline net (never refitted or approximated).
    pub net: RationalNet,
    /// Unique interior knot values along `u`.
    pub u_knots: Vec<f64>,
    /// Unique interior knot values along `v`.
    pub v_knots: Vec<f64>,
    /// Basis-guaranteed parametric continuity at each interior `u` knot.
    pub u_parametric: Vec<ParametricContinuity>,
    /// Basis-guaranteed parametric continuity at each interior `v` knot.
    pub v_parametric: Vec<ParametricContinuity>,
    /// Actual geometric regularity (`SmoothG1` vs `CreaseC0`) at each interior `u` knot.
    pub u_geometric: Vec<GeometricRegularity>,
    /// Actual geometric regularity (`SmoothG1` vs `CreaseC0`) at each interior `v` knot.
    pub v_geometric: Vec<GeometricRegularity>,
    /// Authoritative boundary provenance at each interior `u` knot.
    pub u_provenance: Vec<BoundaryProvenance>,
    /// Authoritative boundary provenance at each interior `v` knot.
    pub v_provenance: Vec<BoundaryProvenance>,
    /// Periodic quotient rank (`Rank0` for open lofts; `Rank1`/`Rank2` in M4).
    pub deck_rank: DeckRank,
    /// Lazily built B-spline support-hull Span-BVH + lazy per-span Bézier cache.
    span_index: LazySpanIndexCache,
    /// Lazily evaluated cheap carrier injectivity certificate (§7).
    injectivity: Arc<OnceLock<InjectivityCert>>,
}

impl PartialEq for SplineCarrier {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.net == other.net
            && self.u_knots == other.u_knots
            && self.v_knots == other.v_knots
            && self.u_parametric == other.u_parametric
            && self.v_parametric == other.v_parametric
            && self.u_geometric == other.u_geometric
            && self.v_geometric == other.v_geometric
            && self.u_provenance == other.u_provenance
            && self.v_provenance == other.v_provenance
            && self.deck_rank == other.deck_rank
    }
}

impl SplineCarrier {
    /// Constructs an authoritative [`SplineCarrier`] from a validated [`RationalNet`].
    ///
    /// Separates parametric continuity (from `(degree, mult)`), actual geometric
    /// regularity (from left/right limit normals across each interior knot line),
    /// and boundary provenance (never minting creases from redundant knot
    /// multiplicity alone).
    pub fn from_net(id: CarrierId, net: RationalNet, deck_rank: DeckRank) -> Option<Self> {
        let index = Arc::new(SpanIndex::from_net(id, &net)?);
        let (du, dv) = net.degrees();
        let (u_knots, u_parametric) = interior_knot_continuities(net.knots_u(), du);
        let (v_knots, v_parametric) = interior_knot_continuities(net.knots_v(), dv);
        let u_geometric = classify_u_seam_regularity(&index);
        let v_geometric = classify_v_seam_regularity(&index);
        let u_provenance = u_geometric.iter().copied().map(provenance_of).collect();
        let v_provenance = v_geometric.iter().copied().map(provenance_of).collect();
        let lock = Arc::new(OnceLock::new());
        let _ = lock.set(Some(index));
        Some(Self {
            id,
            net,
            u_knots,
            v_knots,
            u_parametric,
            v_parametric,
            u_geometric,
            v_geometric,
            u_provenance,
            v_provenance,
            deck_rank,
            span_index: lock,
            injectivity: Arc::new(OnceLock::new()),
        })
    }

    /// Returns the cached [`SpanIndex`] (lazy support-hull Span-BVH + lazy per-span Bézier).
    pub fn span_index(&self) -> Option<&Arc<SpanIndex>> {
        self.span_index
            .get_or_init(|| SpanIndex::from_net(self.id, &self.net).map(Arc::new))
            .as_ref()
    }

    /// Cheap sufficient carrier injectivity & regularity certificate over the
    /// carrier's full convex parameter domain (§7.1 Projected Contraction and
    /// §7.2 Monotone Loft), cached lazily.
    ///
    /// Returns [`InjectivityCert::Unverified`] on periodic carriers (`deck_rank != Rank0`)
    /// or whenever neither sufficient test succeeds.
    pub fn certify_injectivity(&self) -> InjectivityCert {
        *self.injectivity.get_or_init(|| {
            if self.deck_rank != DeckRank::Rank0 {
                return InjectivityCert::Unverified;
            }
            let Some(index) = self.span_index() else {
                return InjectivityCert::Unverified;
            };
            if let Some(cert) = try_projected_contraction_cert(index) {
                return cert;
            }
            if let Some(cert) = try_monotone_loft_cert(&self.net, index) {
                return cert;
            }
            InjectivityCert::Unverified
        })
    }

    /// Evaluates `S(u, v)` in global carrier coordinates.
    pub fn eval(&self, u: f64, v: f64) -> Option<Point3> {
        Some(self.span_index()?.eval_subs(u, v))
    }

    /// Evaluates `(S, ∂S/∂u, ∂S/∂v)` in global carrier coordinates.
    pub fn eval_ders1(&self, u: f64, v: f64) -> Option<(Point3, Vector3, Vector3)> {
        Some(self.span_index()?.eval_ders1(u, v))
    }

    /// Evaluates `(S, ∂S/∂u, ∂S/∂v, ∂²S/∂u², ∂²S/∂u∂v, ∂²S/∂v²)` in global carrier coordinates.
    pub fn eval_ders2(&self, u: f64, v: f64) -> Option<SurfDerivs2> {
        Some(self.span_index()?.eval_ders2(u, v))
    }

    /// Certified outward-rounded 3D enclosure over global `[u0, u1] x [v0, v1]`.
    pub fn enclose_subbox(&self, u: (f64, f64), v: (f64, f64)) -> Option<Aabb3> {
        self.span_index()?.enclose_subbox(u, v)
    }

    /// Certified cross-span first-order enclosure `(S, S_u, S_v)` over any
    /// global box `u_iv x v_iv` (§10).
    pub fn enclose_jet1_cross_span(&self, u_iv: Interval, v_iv: Interval) -> Option<CrossSpanJet1> {
        self.span_index()?.enclose_jet1_cross_span(u_iv, v_iv)
    }

    /// Certified span-scoped interval jet over local `xi_iv x eta_iv ⊆ [0, 1]^2`.
    pub fn interval_jet(
        &self,
        iu: usize,
        iv: usize,
        xi_iv: Interval,
        eta_iv: Interval,
    ) -> Option<SpanIntervalJet> {
        self.span_index()?.interval_jet(iu, iv, xi_iv, eta_iv)
    }

    /// Exact branch-and-bound nearest-parameter query over the carrier's Span-BVH.
    pub fn nearest_uv(&self, point: Point3, trials: usize) -> Option<(f64, f64)> {
        self.span_index()?.nearest_uv(point, None, trials)
    }

    /// Delegates each span cell to a Layer-2 [`RationalPatch`] over `[0, 1]^2`.
    pub fn span_patches(&self) -> Result<Vec<SpanPatchEntry>, Cause> {
        let Some(index) = self.span_index() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(index.spans.len());
        for span in &index.spans {
            out.push((
                span.u_range,
                span.v_range,
                index.span_rational_patch(span.iu, span.iv)?,
            ));
        }
        Ok(out)
    }
}

// ===========================================================================
// §7 Cheap Carrier Injectivity Certificates
// ===========================================================================

/// §7.1 Projected contraction certificate over the carrier's full convex domain
/// `D = [u_min, u_max] x [v_min, v_max]`.
fn try_projected_contraction_cert(index: &SpanIndex) -> Option<InjectivityCert> {
    let u0 = *index.u_breaks.first()?;
    let u1 = *index.u_breaks.last()?;
    let v0 = *index.v_breaks.first()?;
    let v1 = *index.v_breaks.last()?;
    let u_mid = 0.5 * (u0 + u1);
    let v_mid = 0.5 * (v0 + v1);
    let (_, su_m, sv_m) = index.eval_ders1(u_mid, v_mid);
    const MIN_DERIV_LEN: f64 = 1.0e-12; // H-3: minimum tangent norm for orthonormal basis
    const MIN_JACOBIAN_DET: f64 = 1.0e-15; // H-3: minimum 2x2 projected Jacobian determinant
    let e1_len = su_m.magnitude();
    if !e1_len.is_finite() || e1_len <= MIN_DERIV_LEN {
        return None;
    }
    let e1 = su_m / e1_len;
    let sv_perp = sv_m - e1 * sv_m.dot(e1);
    let e2_len = sv_perp.magnitude();
    if !e2_len.is_finite() || e2_len <= MIN_DERIV_LEN {
        return None;
    }
    let e2 = sv_perp / e2_len;
    let proj = [[e1.x, e1.y, e1.z], [e2.x, e2.y, e2.z]];

    // Certified outward-rounded derivative enclosure over the ENTIRE convex domain D.
    let jet = index.enclose_jet1_cross_span(iv_pair(u0, u1), iv_pair(v0, v1))?;
    let p_iv = |row: [f64; 3], v: [Interval; 3]| {
        iv_point(row[0]) * v[0] + iv_point(row[1]) * v[1] + iv_point(row[2]) * v[2]
    };
    let a00 = p_iv(proj[0], jet.du);
    let a01 = p_iv(proj[0], jet.dv);
    let a10 = p_iv(proj[1], jet.du);
    let a11 = p_iv(proj[1], jet.dv);

    // Precondition with the inverse of the interval-midpoint projected Jacobian
    // J_mid = mid(P * [DS]). Any invertible constant C is mathematically valid;
    // centering on mid([A]) minimizes ||I - C * [A]||_inf even under non-uniform
    // parametric speed variation across D.
    let j00 = a00.mid();
    let j01 = a01.mid();
    let j10 = a10.mid();
    let j11 = a11.mid();
    let det = j00 * j11 - j01 * j10;
    if !det.is_finite() || det.abs() <= MIN_JACOBIAN_DET {
        return None;
    }
    let precond = [[j11 / det, -j01 / det], [-j10 / det, j00 / det]];

    let c00 = iv_point(precond[0][0]);
    let c01 = iv_point(precond[0][1]);
    let c10 = iv_point(precond[1][0]);
    let c11 = iv_point(precond[1][1]);
    let one = iv_point(1.0);

    // M = I - C * (P * DS)
    let m00 = one - (c00 * a00 + c01 * a10);
    let m01 = -(c00 * a01 + c01 * a11);
    let m10 = -(c10 * a00 + c11 * a10);
    let m11 = one - (c10 * a01 + c11 * a11);

    let row0 = (iv_point(m00.mag()) + iv_point(m01.mag())).sup();
    let row1 = (iv_point(m10.mag()) + iv_point(m11.mag())).sup();
    let q_upper = row0.max(row1);
    if q_upper.is_finite() && q_upper < 1.0 {
        Some(InjectivityCert::ProjectedContraction {
            proj,
            precond,
            q_upper,
        })
    } else {
        None
    }
}

/// §7.2 Monotone-loft injectivity certificate: checks exact `u`-invariance and
/// strict monotonicity along a coordinate axis `k` (or its negation) across `v`,
/// plus certified 1D cross-section injectivity along `u` over the entire domain.
fn try_monotone_loft_cert(net: &RationalNet, index: &SpanIndex) -> Option<InjectivityCert> {
    let (du, dv) = net.degrees();
    let cu = net.knots_u().len().checked_sub(du + 1)?;
    let cv = net.knots_v().len().checked_sub(dv + 1)?;
    let pts = net.points();
    let wts = net.weights();
    if cv < 2 || cu < 2 || pts.len() != cu * cv || wts.iter().any(|&w| !w.is_finite() || w <= 0.0) {
        return None;
    }
    let u0 = *index.u_breaks.first()?;
    let u1 = *index.u_breaks.last()?;
    let v0 = *index.v_breaks.first()?;
    let v1 = *index.v_breaks.last()?;
    let jet = index.enclose_jet1_cross_span(iv_pair(u0, u1), iv_pair(v0, v1))?;
    let coord_f = |arr: [f64; 3], idx: usize| match idx {
        0 => arr[0],
        1 => arr[1],
        _ => arr[2],
    };
    let coord_iv = |arr: [Interval; 3], idx: usize| match idx {
        0 => arr[0],
        1 => arr[1],
        _ => arr[2],
    };
    const MIN_SECTION_LEN: f64 = 1.0e-12; // H-3: minimum section derivative magnitude

    for (axis_idx, a1, a2) in [(0usize, 1usize, 2usize), (1, 0, 2), (2, 0, 1)] {
        // Exact u-invariance per v-row guarantees Z(u, v) = h(v) even for non-uniform rational weights!
        let mut row_vals = Vec::with_capacity(cv);
        let mut exact_planar_sections = true;
        for j in 0..cv {
            let row_base = j * cu;
            let Some(&p0) = pts.get(row_base) else {
                exact_planar_sections = false;
                break;
            };
            let z0 = coord_f(p0, axis_idx);
            if !pts
                .get(row_base..row_base + cu)
                .is_some_and(|row| row.iter().all(|&p| coord_f(p, axis_idx) == z0))
            {
                exact_planar_sections = false;
                break;
            }
            row_vals.push(z0);
        }
        if !exact_planar_sections {
            continue;
        }
        let inc = row_vals.windows(2).all(|w| matches!(w, [a, b] if b > a));
        let dec = row_vals.windows(2).all(|w| matches!(w, [a, b] if b < a));
        if !inc && !dec {
            continue;
        }
        // Confirm strict certified monotonicity on [h_v] over the full domain.
        let sign = if inc { 1.0 } else { -1.0 };
        let hv = coord_iv(jet.dv, axis_idx) * iv_point(sign);
        let min_slope = hv.inf();
        if !min_slope.is_finite() || min_slope <= 0.0 {
            continue;
        }
        // Now certify every cross-section u -> (X, Y) in the orthogonal 2D plane is injective:
        // sufficient condition: some fixed unit direction d in the 2D section plane satisfies
        // d · S_u(u, v) > 0 everywhere on D (strict monotonicity of projected section coordinate).
        let (_, su_m, _) = index.eval_ders1(0.5 * (u0 + u1), 0.5 * (v0 + v1));
        let su_arr = [su_m.x, su_m.y, su_m.z];
        let s1 = coord_f(su_arr, a1);
        let s2 = coord_f(su_arr, a2);
        let du1 = coord_iv(jet.du, a1);
        let du2 = coord_iv(jet.du, a2);
        let candidates = [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0], {
            let l = (s1.powi(2) + s2.powi(2)).sqrt();
            if l > MIN_SECTION_LEN && l.is_finite() {
                [s1 / l, s2 / l]
            } else {
                [1.0, 0.0]
            }
        }];
        let section_injective = candidates.iter().any(|&d| {
            let dot_iv = iv_point(d[0]) * du1 + iv_point(d[1]) * du2;
            dot_iv.inf() > 0.0 && dot_iv.inf().is_finite()
        });
        if section_injective {
            let mut axis = [0.0; 3];
            if let Some(slot) = axis.get_mut(axis_idx) {
                *slot = sign;
            }
            return Some(InjectivityCert::MonotoneLoft { axis, min_slope });
        }
    }
    None
}

// ===========================================================================
// Seam classification helpers (§2.1)
// ===========================================================================

fn provenance_of(reg: GeometricRegularity) -> BoundaryProvenance {
    match reg {
        GeometricRegularity::SmoothG1 => BoundaryProvenance::VirtualComputationalSeam,
        GeometricRegularity::CreaseC0 | GeometricRegularity::Unresolved => {
            BoundaryProvenance::PhysicalBoundary
        }
    }
}

/// Extracts unique interior knot values and their basis-guaranteed
/// [`ParametricContinuity`] using exact knot equality (never tolerance merging).
fn interior_knot_continuities(
    knots: &[f64],
    degree: usize,
) -> (Vec<f64>, Vec<ParametricContinuity>) {
    if knots.len() <= 2 * (degree + 1) {
        return (Vec::new(), Vec::new());
    }
    let interior = knots
        .get(degree + 1..knots.len() - degree - 1)
        .unwrap_or(&[]);
    let mut values = Vec::new();
    let mut conts = Vec::new();
    let mut i = 0;
    while let Some(&k) = interior.get(i) {
        let mut mult = 1usize;
        while interior.get(i + mult).is_some_and(|&v| v == k) {
            mult += 1;
        }
        values.push(k);
        let cont = if mult >= degree {
            ParametricContinuity::BasisC0
        } else {
            ParametricContinuity::BasisCk {
                order: (degree - mult).min(u8::MAX as usize) as u8,
            }
        };
        conts.push(cont);
        i += mult;
    }
    (values, conts)
}

/// Builds `(last_knot_index_of_u0, u0, u1)` for every non-empty knot span in a
/// clamped knot vector using exact knot equality.
fn knot_span_table(knots: &[f64], degree: usize) -> Option<Vec<(usize, f64, f64)>> {
    if knots.len() < 2 * (degree + 1) {
        return None;
    }
    let end = knots.len() - degree - 1;
    let mut spans = Vec::new();
    let mut k = degree;
    while k < end {
        let Some(&u0) = knots.get(k) else {
            break;
        };
        while k + 1 < end && knots.get(k + 1).is_some_and(|&v| v == u0) {
            k += 1;
        }
        if k >= end {
            break;
        }
        let u1 = *knots.get(k + 1)?;
        if !u0.is_finite() || !u1.is_finite() || u1 <= u0 {
            return None;
        }
        spans.push((k, u0, u1));
        k += 1;
    }
    Some(spans)
}

/// Cosine threshold for `G¹` smooth tangent-plane agreement across an interior seam.
const G1_SMOOTH_COS: f64 = 1.0 - 1.0e-6;
/// Cosine threshold below which an interior seam is classified as a genuine `C⁰` crease.
const C0_CREASE_COS: f64 = 1.0 - 1.0e-5;

/// Classifies actual geometric regularity across each interior `u` knot line
/// by comparing left (`xi = 1`) and right (`xi = 0`) limit unit normals across
/// every `v` span.
fn classify_u_seam_regularity(index: &SpanIndex) -> Vec<GeometricRegularity> {
    if index.nu <= 1 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(index.nu - 1);
    for seam in 0..index.nu - 1 {
        let mut worst_cos = 1.0_f64;
        let mut unresolved = false;
        for iv in 0..index.nv {
            let (Some(left_fp), Some(right_fp), Some(left), Some(right)) = (
                index.fp_span(seam, iv),
                index.fp_span(seam + 1, iv),
                index.span(seam, iv),
                index.span(seam + 1, iv),
            ) else {
                unresolved = true;
                continue;
            };
            for &eta in &[0.15, 0.5, 0.85] {
                let (_, lu, lv) =
                    eval_fp_ders1_global(left_fp, left.u_range, left.v_range, 1.0, eta);
                let (_, ru, rv) =
                    eval_fp_ders1_global(right_fp, right.u_range, right.v_range, 0.0, eta);
                match pair_regularity_cos(lu, lv, ru, rv) {
                    Some(c) => worst_cos = worst_cos.min(c),
                    None => unresolved = true,
                }
            }
        }
        out.push(regularity_from_cos(worst_cos, unresolved));
    }
    out
}

/// Classifies actual geometric regularity across each interior `v` knot line.
fn classify_v_seam_regularity(index: &SpanIndex) -> Vec<GeometricRegularity> {
    if index.nv <= 1 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(index.nv - 1);
    for seam in 0..index.nv - 1 {
        let mut worst_cos = 1.0_f64;
        let mut unresolved = false;
        for iu in 0..index.nu {
            let (Some(left_fp), Some(right_fp), Some(left), Some(right)) = (
                index.fp_span(iu, seam),
                index.fp_span(iu, seam + 1),
                index.span(iu, seam),
                index.span(iu, seam + 1),
            ) else {
                unresolved = true;
                continue;
            };
            for &xi in &[0.15, 0.5, 0.85] {
                let (_, lu, lv) =
                    eval_fp_ders1_global(left_fp, left.u_range, left.v_range, xi, 1.0);
                let (_, ru, rv) =
                    eval_fp_ders1_global(right_fp, right.u_range, right.v_range, xi, 0.0);
                match pair_regularity_cos(lv, lu, rv, ru) {
                    Some(c) => worst_cos = worst_cos.min(c),
                    None => unresolved = true,
                }
            }
        }
        out.push(regularity_from_cos(worst_cos, unresolved));
    }
    out
}

fn pair_regularity_cos(
    t_cross_l: Vector3,
    t_along_l: Vector3,
    t_cross_r: Vector3,
    t_along_r: Vector3,
) -> Option<f64> {
    let nl = t_cross_l.cross(t_along_l);
    let nr = t_cross_r.cross(t_along_r);
    const MIN_NORM_LEN: f64 = 1.0e-12; // H-3: minimum seam tangent cross-product length
    let nl_len = nl.magnitude();
    let nr_len = nr.magnitude();
    if !nl_len.is_finite()
        || !nr_len.is_finite()
        || nl_len <= MIN_NORM_LEN
        || nr_len <= MIN_NORM_LEN
    {
        return None;
    }
    let n_cos = (nl / nl_len).dot(nr / nr_len);
    n_cos.is_finite().then_some(n_cos)
}

fn regularity_from_cos(worst_cos: f64, unresolved: bool) -> GeometricRegularity {
    if worst_cos < C0_CREASE_COS {
        GeometricRegularity::CreaseC0
    } else if unresolved {
        GeometricRegularity::Unresolved
    } else if worst_cos >= G1_SMOOTH_COS {
        GeometricRegularity::SmoothG1
    } else {
        GeometricRegularity::Unresolved
    }
}

// ===========================================================================
// Local single-span Böhm extraction (FP & outward-rounded Interval) — §11
// ===========================================================================

/// Computes the univariate `(degree + 1) x (degree + 1)` FP B-spline-to-Bernstein
/// extraction matrix `E` for ONE span `[u_a, u_b]` at knot index `k_idx` by
/// applying exact local Böhm knot insertion to the identity basis (Proposition 1.4).
fn compute_1d_extraction_op_fp(
    knots: &[f64],
    k_idx: usize,
    degree: usize,
) -> Option<ExtractionOpFp> {
    if k_idx < degree || k_idx + degree + 1 >= knots.len() {
        return None;
    }
    let m = degree + 1;
    let mut loc_knots = knots.get(k_idx - degree..=k_idx + degree + 1)?.to_vec();
    let u_a = *loc_knots.get(degree)?;
    let u_b = *loc_knots.get(degree + 1)?;
    if !u_a.is_finite() || !u_b.is_finite() || u_b <= u_a {
        return None;
    }
    // Rows of the identity matrix: row i starts as e_i in R^{degree + 1}.
    let mut rows: Vec<Vec<f64>> = (0..m)
        .map(|i| {
            let mut r = vec![0.0_f64; m];
            if let Some(slot) = r.get_mut(i) {
                *slot = 1.0;
            }
            r
        })
        .collect();

    // 1. Insert left endpoint u_a until multiplicity reaches degree.
    let m_a = loc_knots
        .get(1..=degree)?
        .iter()
        .filter(|&&x| x == u_a)
        .count();
    let ins_a = degree.saturating_sub(m_a);
    for step in 0..ins_a {
        let idx_a = degree + step;
        let n = rows.len();
        let mut next_rows = Vec::with_capacity(n + 1);
        let start = idx_a.saturating_sub(degree);
        for i in 0..=n {
            if i <= start {
                next_rows.push(rows.get(i)?.clone());
            } else if i > idx_a {
                next_rows.push(rows.get(i - 1)?.clone());
            } else {
                let k_hi = *loc_knots.get(i + degree)?;
                let k_lo = *loc_knots.get(i)?;
                let denom = k_hi - k_lo;
                if !denom.is_finite() || denom <= 0.0 {
                    return None;
                }
                let alpha = (u_a - k_lo) / denom;
                let omt = 1.0 - alpha;
                let mut row = vec![0.0_f64; m];
                let prev_r = rows.get(i - 1)?;
                let cur_r = rows.get(i)?;
                for (dst_c, (&p_c, &c_c)) in row.iter_mut().zip(prev_r.iter().zip(cur_r.iter())) {
                    *dst_c = omt * p_c + alpha * c_c;
                }
                next_rows.push(row);
            }
        }
        loc_knots.insert(idx_a + 1, u_a);
        rows = next_rows;
    }
    let idx_a = degree + ins_a;

    // 2. Insert right endpoint u_b until multiplicity reaches degree.
    let m_b = loc_knots
        .get(idx_a + 1..=idx_a + degree)?
        .iter()
        .filter(|&&x| x == u_b)
        .count();
    for step in 0..degree.saturating_sub(m_b) {
        let k_ins = idx_a + m_b + step;
        let start_i = k_ins + 1 - degree;
        for i in (start_i..=idx_a).rev() {
            let k_hi = *loc_knots.get(i + degree)?;
            let k_lo = *loc_knots.get(i)?;
            let denom = k_hi - k_lo;
            if !denom.is_finite() || denom <= 0.0 {
                return None;
            }
            let alpha = (u_b - k_lo) / denom;
            let omt = 1.0 - alpha;
            let (left_rows, right_rows) = rows.split_at_mut(i);
            let prev_r = left_rows.get(i - 1)?;
            let cur_r = right_rows.first_mut()?;
            for (cur_c, &prev_c) in cur_r.iter_mut().zip(prev_r.iter()) {
                *cur_c = omt * prev_c + alpha * *cur_c;
            }
        }
        loc_knots.insert(k_ins + 1, u_b);
    }

    let mut weights = Vec::with_capacity(m * m);
    for row in rows.get(idx_a - degree..=idx_a)? {
        weights.extend_from_slice(row);
    }
    Some(ExtractionOpFp { degree, weights })
}

/// Computes the outward-rounded interval univariate `(degree + 1) x (degree + 1)`
/// extraction matrix `E_iv` for ONE span `[u_a, u_b]` at knot index `k_idx`.
fn compute_1d_extraction_op_iv(
    knots: &[f64],
    k_idx: usize,
    degree: usize,
) -> Option<ExtractionOpIv> {
    if k_idx < degree || k_idx + degree + 1 >= knots.len() {
        return None;
    }
    let m = degree + 1;
    let mut loc_knots = knots.get(k_idx - degree..=k_idx + degree + 1)?.to_vec();
    let u_a = *loc_knots.get(degree)?;
    let u_b = *loc_knots.get(degree + 1)?;
    if !u_a.is_finite() || !u_b.is_finite() || u_b <= u_a {
        return None;
    }
    let zero = iv_point(0.0);
    let one = iv_point(1.0);
    let mut rows: Vec<Vec<Interval>> = (0..m)
        .map(|i| {
            let mut r = vec![zero; m];
            if let Some(slot) = r.get_mut(i) {
                *slot = one;
            }
            r
        })
        .collect();

    let m_a = loc_knots
        .get(1..=degree)?
        .iter()
        .filter(|&&x| x == u_a)
        .count();
    let mut idx_a = degree;
    for _ in m_a..degree {
        let n = rows.len();
        let mut next_rows = Vec::with_capacity(n + 1);
        let start = idx_a.saturating_sub(degree);
        for i in 0..=n {
            if i <= start {
                next_rows.push(rows.get(i)?.clone());
            } else if i > idx_a {
                next_rows.push(rows.get(i - 1)?.clone());
            } else {
                let k_hi = *loc_knots.get(i + degree)?;
                let k_lo = *loc_knots.get(i)?;
                let denom = iv_point(k_hi) - iv_point(k_lo);
                if denom.inf().is_nan() || denom.inf() <= 0.0 {
                    return None;
                }
                let alpha = (iv_point(u_a) - iv_point(k_lo)) / denom;
                if alpha.is_empty() {
                    return None;
                }
                let omt = one - alpha;
                let mut row = vec![zero; m];
                let prev_r = rows.get(i - 1)?;
                let cur_r = rows.get(i)?;
                for (dst_c, (&p_c, &c_c)) in row.iter_mut().zip(prev_r.iter().zip(cur_r.iter())) {
                    *dst_c = omt * p_c + alpha * c_c;
                }
                next_rows.push(row);
            }
        }
        loc_knots.insert(idx_a + 1, u_a);
        rows = next_rows;
        idx_a += 1;
    }

    let m_b = loc_knots
        .get(idx_a + 1..=idx_a + degree)?
        .iter()
        .filter(|&&x| x == u_b)
        .count();
    for step in 0..degree.saturating_sub(m_b) {
        let k_ins = idx_a + m_b + step;
        let start_i = k_ins + 1 - degree;
        for i in (start_i..=idx_a).rev() {
            let k_hi = *loc_knots.get(i + degree)?;
            let k_lo = *loc_knots.get(i)?;
            let denom = iv_point(k_hi) - iv_point(k_lo);
            if denom.inf().is_nan() || denom.inf() <= 0.0 {
                return None;
            }
            let alpha = (iv_point(u_b) - iv_point(k_lo)) / denom;
            if alpha.is_empty() {
                return None;
            }
            let omt = one - alpha;
            let (left_rows, right_rows) = rows.split_at_mut(i);
            let prev_r = left_rows.get(i - 1)?;
            let cur_r = right_rows.first_mut()?;
            for (cur_c, &prev_c) in cur_r.iter_mut().zip(prev_r.iter()) {
                *cur_c = omt * prev_c + alpha * *cur_c;
            }
        }
        loc_knots.insert(k_ins + 1, u_b);
    }

    let mut weights = Vec::with_capacity(m * m);
    for row in rows.get(idx_a - degree..=idx_a)? {
        weights.extend_from_slice(row);
    }
    Some(ExtractionOpIv { degree, weights })
}

/// Lazily extracts the `(du+1) x (dv+1)` FP Bézier grid for ONE span `(iu, iv)`
/// via cached separable operators `B = E_u[iu] * P * E_v[iv]^T` (Proposition 1.4).
fn extract_single_span_fp(
    source: &BsplineSource,
    iu: usize,
    iv: usize,
    ku_idx: usize,
    kv_idx: usize,
) -> Option<HomControlGrid> {
    let (du, dv) = (source.du, source.dv);
    if ku_idx < du
        || ku_idx + du + 1 >= source.knots_u.len()
        || kv_idx < dv
        || kv_idx + dv + 1 >= source.knots_v.len()
    {
        return None;
    }
    let eu = source.extractor.op_u_fp(iu)?;
    let ev = source.extractor.op_v_fp(iv)?;
    let mu = du + 1;
    let mv = dv + 1;
    // T[a][s] = sum_r E_u[a, r] * P[ku_idx - du + r][kv_idx - dv + s]
    let mut temp = vec![vec![[0.0_f64; 4]; mv]; mu];
    for (r, row_p) in source.ctrl_fp.iter().skip(ku_idx - du).take(mu).enumerate() {
        let p_win = row_p.get(kv_idx - dv..kv_idx - dv + mv)?;
        for (a, t_row) in temp.iter_mut().take(mu).enumerate() {
            let e = *eu.weights.get(a * mu + r)?;
            if e == 0.0 {
                continue;
            }
            for (slot, &p) in t_row.iter_mut().zip(p_win.iter()) {
                slot[0] += e * p[0];
                slot[1] += e * p[1];
                slot[2] += e * p[2];
                slot[3] += e * p[3];
            }
        }
    }
    // B[a][b] = sum_s T[a][s] * E_v[b, s]
    let mut grid = Vec::with_capacity(mu);
    for t_row in temp.iter().take(mu) {
        let mut out_row = Vec::with_capacity(mv);
        for ev_row in ev.weights.chunks_exact(mv).take(mv) {
            let mut acc = [0.0_f64; 4];
            for (&e, &t) in ev_row.iter().zip(t_row.iter()) {
                if e == 0.0 {
                    continue;
                }
                acc[0] += e * t[0];
                acc[1] += e * t[1];
                acc[2] += e * t[2];
                acc[3] += e * t[3];
            }
            out_row.push(acc);
        }
        grid.push(out_row);
    }
    Some(grid)
}

/// Lazily extracts the outward-rounded `inari::Interval` Bézier enclosure grid
/// (`P_exact ∈ [P]`) for ONE span `(iu, iv)` via cached separable interval
/// extraction `B_iv = E_u_iv[iu] * P_iv * E_v_iv[iv]^T` (Proposition 1.4).
fn extract_single_span_interval(
    source: &BsplineSource,
    iu: usize,
    iv: usize,
    ku_idx: usize,
    kv_idx: usize,
) -> Option<IntervalGrid> {
    let (du, dv) = (source.du, source.dv);
    if ku_idx < du
        || ku_idx + du + 1 >= source.knots_u.len()
        || kv_idx < dv
        || kv_idx + dv + 1 >= source.knots_v.len()
    {
        return None;
    }
    let eu = source.extractor.op_u_iv(iu)?;
    let ev = source.extractor.op_v_iv(iv)?;
    let mu = du + 1;
    let mv = dv + 1;
    let zero = iv_point(0.0);
    let mut temp = vec![vec![[zero; 4]; mv]; mu];
    for (r, row_p) in source
        .ctrl_iv()
        .get(ku_idx - du..ku_idx - du + mu)?
        .iter()
        .enumerate()
    {
        let p_win = row_p.get(kv_idx - dv..kv_idx - dv + mv)?;
        for (a, t_row) in temp.iter_mut().enumerate() {
            let e = *eu.weights.get(a * mu + r)?;
            if e.inf() == 0.0 && e.sup() == 0.0 {
                continue;
            }
            for (slot, &p) in t_row.iter_mut().zip(p_win.iter()) {
                for (slot_k, &p_k) in slot.iter_mut().zip(p.iter()) {
                    *slot_k += e * p_k;
                }
            }
        }
    }
    let mut grid = Vec::with_capacity(mu);
    for t_row in &temp {
        let mut out_row = Vec::with_capacity(mv);
        for ev_row in ev.weights.chunks_exact(mv).take(mv) {
            let mut acc = [zero; 4];
            for (&e, t) in ev_row.iter().zip(t_row.iter()) {
                if e.inf() == 0.0 && e.sup() == 0.0 {
                    continue;
                }
                for (acc_k, &t_k) in acc.iter_mut().zip(t.iter()) {
                    *acc_k += e * t_k;
                }
            }
            out_row.push(acc);
        }
        grid.push(out_row);
    }
    Some(grid)
}

fn rational_patch_from_grid(
    du: usize,
    dv: usize,
    grid: &[Vec<[f64; 4]>],
) -> Result<RationalPatch, Cause> {
    let cu = du + 1;
    let cv = dv + 1;
    let mut points = Vec::with_capacity(cu * cv);
    let mut weights = Vec::with_capacity(cu * cv);
    for j in 0..cv {
        for row in grid.iter().take(cu) {
            if let Some(&h) = row.get(j) {
                let w = h[3];
                if w != 0.0 && w.is_finite() {
                    points.push([h[0] / w, h[1] / w, h[2] / w]);
                } else {
                    points.push([f64::NAN, f64::NAN, f64::NAN]);
                }
                weights.push(w);
            }
        }
    }
    RationalPatch::new(points, weights, du, dv)
}

// ===========================================================================
// Span lookup & fast De Casteljau evaluation (degree <= 3 and general degree)
// ===========================================================================

#[inline]
fn eval_fp_subs(fp: &ExtractedFpSpan, xi: f64, eta: f64) -> Point3 {
    if let Some(fast) = fp.fast_bezier {
        fast.eval_subs(xi, eta)
    } else {
        eval_general_bezier_subs(&fp.fp_grid, xi, eta)
    }
}

#[inline]
fn eval_fp_ders1_global(
    fp: &ExtractedFpSpan,
    u_range: (f64, f64),
    v_range: (f64, f64),
    xi: f64,
    eta: f64,
) -> (Point3, Vector3, Vector3) {
    let (p, s_xi, s_eta) = if let Some(fast) = fp.fast_bezier {
        fast.eval_ders1_local(xi, eta)
    } else {
        eval_general_bezier_ders1(&fp.fp_grid, xi, eta)
    };
    let inv_du = 1.0 / (u_range.1 - u_range.0);
    let inv_dv = 1.0 / (v_range.1 - v_range.0);
    (p, s_xi * inv_du, s_eta * inv_dv)
}

#[inline]
fn eval_fp_ders2_global(
    fp: &ExtractedFpSpan,
    u_range: (f64, f64),
    v_range: (f64, f64),
    xi: f64,
    eta: f64,
) -> SurfDerivs2 {
    let (p, s_xi, s_eta, s_xixi, s_xieta, s_etaeta) = if let Some(fast) = fp.fast_bezier {
        fast.eval_ders2_local(xi, eta)
    } else {
        eval_general_bezier_ders2(&fp.fp_grid, xi, eta)
    };
    let inv_du = 1.0 / (u_range.1 - u_range.0);
    let inv_dv = 1.0 / (v_range.1 - v_range.0);
    (
        p,
        s_xi * inv_du,
        s_eta * inv_dv,
        s_xixi * (inv_du * inv_du),
        s_xieta * (inv_du * inv_dv),
        s_etaeta * (inv_dv * inv_dv),
    )
}

#[inline]
fn locate_axis_span(breaks: &[f64], n_spans: usize, t: f64) -> usize {
    if n_spans <= 1 || breaks.first().is_some_and(|&b0| t <= b0) {
        return 0;
    }
    if breaks.get(n_spans).is_some_and(|&bn| t >= bn) {
        return n_spans - 1;
    }
    let idx = breaks.partition_point(|&k| k <= t);
    idx.saturating_sub(1).min(n_spans - 1)
}

#[inline(always)]
fn lerp4(a: [f64; 4], b: [f64; 4], s: f64, t: f64) -> [f64; 4] {
    [
        s * a[0] + t * b[0],
        s * a[1] + t * b[1],
        s * a[2] + t * b[2],
        s * a[3] + t * b[3],
    ]
}

#[inline(always)]
fn sub4(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

#[inline(always)]
fn scale4(a: [f64; 4], k: f64) -> [f64; 4] {
    [a[0] * k, a[1] * k, a[2] * k, a[3] * k]
}

#[inline(always)]
fn dc0_3(deg: u8, c: &[[f64; 4]; 4], t: f64) -> [f64; 4] {
    let s = 1.0 - t;
    match deg {
        1 => lerp4(c[0], c[1], s, t),
        2 => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            lerp4(a0, a1, s, t)
        }
        _ => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            let a2 = lerp4(c[2], c[3], s, t);
            let b0 = lerp4(a0, a1, s, t);
            let b1 = lerp4(a1, a2, s, t);
            lerp4(b0, b1, s, t)
        }
    }
}

#[inline(always)]
fn dc1_3(deg: u8, c: &[[f64; 4]; 4], t: f64) -> ([f64; 4], [f64; 4]) {
    let s = 1.0 - t;
    match deg {
        1 => (lerp4(c[0], c[1], s, t), sub4(c[1], c[0])),
        2 => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            (lerp4(a0, a1, s, t), scale4(sub4(a1, a0), 2.0))
        }
        _ => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            let a2 = lerp4(c[2], c[3], s, t);
            let b0 = lerp4(a0, a1, s, t);
            let b1 = lerp4(a1, a2, s, t);
            (lerp4(b0, b1, s, t), scale4(sub4(b1, b0), 3.0))
        }
    }
}

#[inline(always)]
fn dc2_3(deg: u8, c: &[[f64; 4]; 4], t: f64) -> ([f64; 4], [f64; 4], [f64; 4]) {
    let s = 1.0 - t;
    match deg {
        1 => (lerp4(c[0], c[1], s, t), sub4(c[1], c[0]), [0.0; 4]),
        2 => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            let d0 = sub4(c[1], c[0]);
            let d1 = sub4(c[2], c[1]);
            (
                lerp4(a0, a1, s, t),
                scale4(sub4(a1, a0), 2.0),
                scale4(sub4(d1, d0), 2.0),
            )
        }
        _ => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            let a2 = lerp4(c[2], c[3], s, t);
            let b0 = lerp4(a0, a1, s, t);
            let b1 = lerp4(a1, a2, s, t);
            let da0 = sub4(a1, a0);
            let da1 = sub4(a2, a1);
            (
                lerp4(b0, b1, s, t),
                scale4(sub4(b1, b0), 3.0),
                scale4(sub4(da1, da0), 6.0),
            )
        }
    }
}

#[inline(always)]
fn rational_ders2_from_hom(
    origin: [f64; 3],
    h: [f64; 4],
    hu: [f64; 4],
    hv: [f64; 4],
    huu: [f64; 4],
    huv: [f64; 4],
    hvv: [f64; 4],
) -> (Point3, Vector3, Vector3, Vector3, Vector3, Vector3) {
    let inv_w = 1.0 / h[3];
    let dx = h[0] * inv_w;
    let dy = h[1] * inv_w;
    let dz = h[2] * inv_w;
    let sux = (hu[0] - hu[3] * dx) * inv_w;
    let suy = (hu[1] - hu[3] * dy) * inv_w;
    let suz = (hu[2] - hu[3] * dz) * inv_w;
    let svx = (hv[0] - hv[3] * dx) * inv_w;
    let svy = (hv[1] - hv[3] * dy) * inv_w;
    let svz = (hv[2] - hv[3] * dz) * inv_w;
    let suux = (huu[0] - 2.0 * hu[3] * sux - huu[3] * dx) * inv_w;
    let suuy = (huu[1] - 2.0 * hu[3] * suy - huu[3] * dy) * inv_w;
    let suuz = (huu[2] - 2.0 * hu[3] * suz - huu[3] * dz) * inv_w;
    let suvx = (huv[0] - hu[3] * svx - hv[3] * sux - huv[3] * dx) * inv_w;
    let suvy = (huv[1] - hu[3] * svy - hv[3] * suy - huv[3] * dy) * inv_w;
    let suvz = (huv[2] - hu[3] * svz - hv[3] * suz - huv[3] * dz) * inv_w;
    let svvx = (hvv[0] - 2.0 * hv[3] * svx - hvv[3] * dx) * inv_w;
    let svvy = (hvv[1] - 2.0 * hv[3] * svy - hvv[3] * dy) * inv_w;
    let svvz = (hvv[2] - 2.0 * hv[3] * svz - hvv[3] * dz) * inv_w;
    (
        Point3::new(origin[0] + dx, origin[1] + dy, origin[2] + dz),
        Vector3::new(sux, suy, suz),
        Vector3::new(svx, svy, svz),
        Vector3::new(suux, suuy, suuz),
        Vector3::new(suvx, suvy, suvz),
        Vector3::new(svvx, svvy, svvz),
    )
}

fn dc_general(coeffs: &[[f64; 4]], t: f64) -> ([f64; 4], [f64; 4], [f64; 4]) {
    let n = coeffs.len();
    if n == 0 {
        return ([0.0; 4], [0.0; 4], [0.0; 4]);
    }
    if n == 1 {
        return (
            coeffs.first().copied().unwrap_or([0.0; 4]),
            [0.0; 4],
            [0.0; 4],
        );
    }
    let deg = n - 1;
    let s = 1.0 - t;
    let mut work = coeffs.to_vec();
    let mut d2 = [0.0; 4];
    for level in (1..=deg).rev() {
        if level == 2 {
            if let Some(&[w0, w1, w2, ..]) = work.get(..3) {
                let dd = sub4(sub4(w2, w1), sub4(w1, w0));
                d2 = scale4(dd, (deg * (deg - 1)) as f64);
            }
        }
        if level == 1 {
            let (w0, w1) = match work.get(..2) {
                Some(&[a, b, ..]) => (a, b),
                _ => ([0.0; 4], [0.0; 4]),
            };
            let d1 = scale4(sub4(w1, w0), deg as f64);
            let val = lerp4(w0, w1, s, t);
            return (val, d1, d2);
        }
        if let Some(sub) = work.get_mut(..=level) {
            let cells = Cell::from_mut(sub).as_slice_of_cells();
            for pair in cells.windows(2) {
                if let [c0, c1] = pair {
                    c0.set(lerp4(c0.get(), c1.get(), s, t));
                }
            }
        }
    }
    (work.first().copied().unwrap_or([0.0; 4]), [0.0; 4], d2)
}

fn eval_general_bezier_subs(grid: &[Vec<[f64; 4]>], xi: f64, eta: f64) -> Point3 {
    let rows: Vec<[f64; 4]> = grid.iter().map(|r| dc_general(r, eta).0).collect();
    let (h, _, _) = dc_general(&rows, xi);
    let inv_w = 1.0 / h[3];
    Point3::new(h[0] * inv_w, h[1] * inv_w, h[2] * inv_w)
}

fn eval_general_bezier_ders1(
    grid: &[Vec<[f64; 4]>],
    xi: f64,
    eta: f64,
) -> (Point3, Vector3, Vector3) {
    let mut r0 = Vec::with_capacity(grid.len());
    let mut r1 = Vec::with_capacity(grid.len());
    for row in grid {
        let (p, pv, _) = dc_general(row, eta);
        r0.push(p);
        r1.push(pv);
    }
    let (h, hu, _) = dc_general(&r0, xi);
    let (hv, _, _) = dc_general(&r1, xi);
    let inv_w = 1.0 / h[3];
    let dx = h[0] * inv_w;
    let dy = h[1] * inv_w;
    let dz = h[2] * inv_w;
    (
        Point3::new(dx, dy, dz),
        Vector3::new(
            (hu[0] - hu[3] * dx) * inv_w,
            (hu[1] - hu[3] * dy) * inv_w,
            (hu[2] - hu[3] * dz) * inv_w,
        ),
        Vector3::new(
            (hv[0] - hv[3] * dx) * inv_w,
            (hv[1] - hv[3] * dy) * inv_w,
            (hv[2] - hv[3] * dz) * inv_w,
        ),
    )
}

fn eval_general_bezier_ders2(
    grid: &[Vec<[f64; 4]>],
    xi: f64,
    eta: f64,
) -> (Point3, Vector3, Vector3, Vector3, Vector3, Vector3) {
    let mut r0 = Vec::with_capacity(grid.len());
    let mut r1 = Vec::with_capacity(grid.len());
    let mut r2 = Vec::with_capacity(grid.len());
    for row in grid {
        let (p, pv, pvv) = dc_general(row, eta);
        r0.push(p);
        r1.push(pv);
        r2.push(pvv);
    }
    let (h, hu, huu) = dc_general(&r0, xi);
    let (hv, huv, _) = dc_general(&r1, xi);
    let (hvv, _, _) = dc_general(&r2, xi);
    rational_ders2_from_hom([0.0, 0.0, 0.0], h, hu, hv, huu, huv, hvv)
}

// ===========================================================================
// Outward-rounded `inari::Interval` helpers & span-scoped / cross-span jets
// ===========================================================================

#[inline]
fn iv_point(x: f64) -> Interval {
    Interval::try_from((x, x)).unwrap_or(Interval::EMPTY)
}

#[inline]
fn iv_pair(lo: f64, hi: f64) -> Interval {
    Interval::try_from((lo.min(hi), lo.max(hi))).unwrap_or(Interval::EMPTY)
}

#[inline]
fn hull3(a: [Interval; 3], b: [Interval; 3]) -> [Interval; 3] {
    [
        a[0].convex_hull(b[0]),
        a[1].convex_hull(b[1]),
        a[2].convex_hull(b[2]),
    ]
}

#[inline]
fn iv_lerp4(a: [Interval; 4], b: [Interval; 4], t: Interval) -> [Interval; 4] {
    let one = iv_point(1.0);
    let s = one - t;
    [
        s * a[0] + t * b[0],
        s * a[1] + t * b[1],
        s * a[2] + t * b[2],
        s * a[3] + t * b[3],
    ]
}

#[inline]
fn iv_sub4(a: [Interval; 4], b: [Interval; 4]) -> [Interval; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

#[inline]
fn iv_scale4(a: [Interval; 4], k: Interval) -> [Interval; 4] {
    [a[0] * k, a[1] * k, a[2] * k, a[3] * k]
}

fn global_to_local_interval_pair(
    a0: f64,
    a1: f64,
    span_range: (f64, f64),
) -> Option<(Interval, Interval)> {
    let denom = iv_point(span_range.1) - iv_point(span_range.0);
    if denom.inf().is_nan() || denom.inf() <= 0.0 {
        return None;
    }
    let unit = iv_pair(0.0, 1.0);
    let s0 = ((iv_point(a0) - iv_point(span_range.0)) / denom).intersection(unit);
    let s1 = ((iv_point(a1) - iv_point(span_range.0)) / denom).intersection(unit);
    if s0.is_empty() || s1.is_empty() {
        return None;
    }
    Some((s0, s1))
}

fn split_interval_keep_left(coeffs: &mut [[Interval; 4]], t: Interval) {
    let n = coeffs.len();
    let mut work = coeffs.to_vec();
    let cells = Cell::from_mut(work.as_mut_slice()).as_slice_of_cells();
    for level in 1..n {
        for i in (level..n).rev() {
            if let (Some(prev_c), Some(cur_c)) = (cells.get(i - 1), cells.get(i)) {
                cur_c.set(iv_lerp4(prev_c.get(), cur_c.get(), t));
            }
        }
        if let (Some(dst), Some(src)) = (coeffs.get_mut(level), cells.get(level)) {
            *dst = src.get();
        }
    }
}

fn split_interval_keep_right(coeffs: &mut [[Interval; 4]], t: Interval) {
    let n = coeffs.len();
    let cells = Cell::from_mut(coeffs).as_slice_of_cells();
    for level in 1..n {
        if let Some(sub) = cells.get(..=n - level) {
            for pair in sub.windows(2) {
                if let [c0, c1] = pair {
                    c0.set(iv_lerp4(c0.get(), c1.get(), t));
                }
            }
        }
    }
}

fn restrict_interval_1d(coeffs: &mut [[Interval; 4]], t0: Interval, t1: Interval) -> Option<()> {
    let n = coeffs.len();
    if n < 2 {
        return Some(());
    }
    if t1.sup() <= 0.0 {
        let Some(&first) = coeffs.first() else {
            return Some(());
        };
        coeffs.iter_mut().for_each(|c| *c = first);
        return Some(());
    }
    if t1.inf() < 1.0 {
        split_interval_keep_left(coeffs, t1);
    }
    if t0.sup() > 0.0 && t1.inf() > 0.0 {
        let s = (t0 / t1).intersection(iv_pair(0.0, 1.0));
        if s.is_empty() {
            return None;
        }
        split_interval_keep_right(coeffs, s);
    }
    Some(())
}

fn bernstein_diff_u(grid: &IntervalGrid) -> IntervalGrid {
    let nu = grid.len();
    let nv = grid.first().map_or(0, Vec::len);
    if nu <= 1 || nv == 0 {
        return vec![vec![[iv_point(0.0); 4]; nv.max(1)]];
    }
    let scale = iv_point((nu - 1) as f64);
    grid.windows(2)
        .filter_map(|pair| match pair {
            [r0, r1] => Some(
                r1.iter()
                    .zip(r0.iter())
                    .map(|(&a, &b)| iv_scale4(iv_sub4(a, b), scale))
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

fn bernstein_diff_v(grid: &IntervalGrid) -> IntervalGrid {
    let nu = grid.len();
    let nv = grid.first().map_or(0, Vec::len);
    if nu == 0 || nv <= 1 {
        return vec![vec![[iv_point(0.0); 4]]; nu.max(1)];
    }
    let scale = iv_point((nv - 1) as f64);
    grid.iter()
        .map(|row| {
            row.windows(2)
                .filter_map(|pair| match pair {
                    [c0, c1] => Some(iv_scale4(iv_sub4(*c1, *c0), scale)),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

fn hull_interval_grid4(grid: &IntervalGrid) -> Option<[Interval; 4]> {
    let mut acc: Option<[Interval; 4]> = None;
    for row in grid {
        for &c in row {
            acc = Some(match acc {
                None => c,
                Some(prev) => [
                    prev[0].convex_hull(c[0]),
                    prev[1].convex_hull(c[1]),
                    prev[2].convex_hull(c[2]),
                    prev[3].convex_hull(c[3]),
                ],
            });
        }
    }
    acc
}

/// Rational Bernstein convex hull of projected coordinates `S = P / W` and
/// weight `W` over `[0, 1]^2`. Strictly tighter than `hull(P) / hull(W)` and
/// completely free of interval-evaluation dependency blowup.
fn hull_rational_grid(grid: &IntervalGrid) -> Option<([Interval; 3], Interval)> {
    let mut s_acc: Option<[Interval; 3]> = None;
    let mut w_acc: Option<Interval> = None;
    for row in grid {
        for &c in row {
            let w = c[3];
            if w.inf().is_nan() || w.inf() <= 0.0 || !w.sup().is_finite() {
                return None;
            }
            let p = [c[0] / w, c[1] / w, c[2] / w];
            if p.iter()
                .any(|x| x.is_empty() || !x.inf().is_finite() || !x.sup().is_finite())
            {
                return None;
            }
            s_acc = Some(match s_acc {
                None => p,
                Some(prev) => hull3(prev, p),
            });
            w_acc = Some(match w_acc {
                None => w,
                Some(prev) => prev.convex_hull(w),
            });
        }
    }
    Some((s_acc?, w_acc?))
}

fn restrict_interval_grid(
    grid: &IntervalGrid,
    s0: Interval,
    s1: Interval,
    t0: Interval,
    t1: Interval,
) -> Option<IntervalGrid> {
    let mut out = grid.clone();
    let cv = out.first()?.len();
    for b in 0..cv {
        let mut col: Vec<[Interval; 4]> =
            out.iter().filter_map(|row| row.get(b).copied()).collect();
        if col.len() != out.len() {
            return None;
        }
        restrict_interval_1d(&mut col, s0, s1)?;
        for (row, val) in out.iter_mut().zip(col) {
            if let Some(slot) = row.get_mut(b) {
                *slot = val;
            }
        }
    }
    for row in &mut out {
        restrict_interval_1d(row, t0, t1)?;
    }
    Some(out)
}

type IntervalJet1Bounds = ([Interval; 3], [Interval; 3], [Interval; 3]);

/// Dependency-free Bernstein convex-hull enclosure of `(S, ∂S/∂u, ∂S/∂v)` over
/// `[s0, s1] × [t0, t1] ⊆ [0, 1]^2` via exact derivative Bézier nets and
/// endpoint-only de Casteljau restriction.
fn enclose_interval_jet1_on_grid(
    grid: &IntervalGrid,
    s0: Interval,
    s1: Interval,
    t0: Interval,
    t1: Interval,
    du_iv: Interval,
    dv_iv: Interval,
) -> Option<IntervalJet1Bounds> {
    let sub_h = restrict_interval_grid(grid, s0, s1, t0, t1)?;
    let (value, w) = hull_rational_grid(&sub_h)?;

    let du_net = bernstein_diff_u(grid);
    let dv_net = bernstein_diff_v(grid);
    let sub_hu = restrict_interval_grid(&du_net, s0, s1, t0, t1)?;
    let sub_hv = restrict_interval_grid(&dv_net, s0, s1, t0, t1)?;
    let h_xi = hull_interval_grid4(&sub_hu)?;
    let h_eta = hull_interval_grid4(&sub_hv)?;

    let inv_w = iv_point(1.0) / w;
    let inv_du = iv_point(1.0) / du_iv;
    let inv_dv = iv_point(1.0) / dv_iv;

    let mut du = [Interval::EMPTY; 3];
    let mut dv = [Interval::EMPTY; 3];
    for (((&v_k, (&hx_k, &he_k)), du_slot), dv_slot) in value
        .iter()
        .zip(h_xi.iter().zip(h_eta.iter()))
        .zip(du.iter_mut())
        .zip(dv.iter_mut())
    {
        let s_xi = (hx_k - h_xi[3] * v_k) * inv_w;
        let s_eta = (he_k - h_eta[3] * v_k) * inv_w;
        let d_u = s_xi * inv_du;
        let d_v = s_eta * inv_dv;
        if v_k.is_empty() || d_u.is_empty() || d_v.is_empty() {
            return None;
        }
        *du_slot = d_u;
        *dv_slot = d_v;
    }
    Some((value, du, dv))
}

fn eval_interval_jet_on_grid(
    grid: &IntervalGrid,
    xi_iv: Interval,
    eta_iv: Interval,
    du_iv: Interval,
    dv_iv: Interval,
) -> Option<SpanIntervalJet> {
    if xi_iv.is_empty()
        || eta_iv.is_empty()
        || !xi_iv.inf().is_finite()
        || !xi_iv.sup().is_finite()
        || !eta_iv.inf().is_finite()
        || !eta_iv.sup().is_finite()
    {
        return None;
    }
    let s0 = iv_point(xi_iv.inf().clamp(0.0, 1.0));
    let s1 = iv_point(xi_iv.sup().clamp(0.0, 1.0));
    let t0 = iv_point(eta_iv.inf().clamp(0.0, 1.0));
    let t1 = iv_point(eta_iv.sup().clamp(0.0, 1.0));

    let sub_h = restrict_interval_grid(grid, s0, s1, t0, t1)?;
    let (value, w) = hull_rational_grid(&sub_h)?;

    let du_net = bernstein_diff_u(grid);
    let dv_net = bernstein_diff_v(grid);
    let duu_net = bernstein_diff_u(&du_net);
    let duv_net = bernstein_diff_v(&du_net);
    let dvv_net = bernstein_diff_v(&dv_net);

    let h_xi = hull_interval_grid4(&restrict_interval_grid(&du_net, s0, s1, t0, t1)?)?;
    let h_eta = hull_interval_grid4(&restrict_interval_grid(&dv_net, s0, s1, t0, t1)?)?;
    let h_xixi = hull_interval_grid4(&restrict_interval_grid(&duu_net, s0, s1, t0, t1)?)?;
    let h_xieta = hull_interval_grid4(&restrict_interval_grid(&duv_net, s0, s1, t0, t1)?)?;
    let h_etaeta = hull_interval_grid4(&restrict_interval_grid(&dvv_net, s0, s1, t0, t1)?)?;
    let inv_w = iv_point(1.0) / w;
    let inv_du = iv_point(1.0) / du_iv;
    let inv_dv = iv_point(1.0) / dv_iv;
    let inv_du2 = inv_du * inv_du;
    let inv_dudv = inv_du * inv_dv;
    let inv_dv2 = inv_dv * inv_dv;
    let two = iv_point(2.0);

    let mut du = [Interval::EMPTY; 3];
    let mut dv = [Interval::EMPTY; 3];
    let mut duu = [Interval::EMPTY; 3];
    let mut duv = [Interval::EMPTY; 3];
    let mut dvv = [Interval::EMPTY; 3];

    for (k, ((((&s, &hx), &he), (&hxx, &hxe)), &hee)) in value
        .iter()
        .zip(h_xi.iter())
        .zip(h_eta.iter())
        .zip(h_xixi.iter().zip(h_xieta.iter()))
        .zip(h_etaeta.iter())
        .enumerate()
    {
        let s_xi = (hx - h_xi[3] * s) * inv_w;
        let s_eta = (he - h_eta[3] * s) * inv_w;
        let s_xixi = (hxx - two * h_xi[3] * s_xi - h_xixi[3] * s) * inv_w;
        let s_xieta = (hxe - h_xi[3] * s_eta - h_eta[3] * s_xi - h_xieta[3] * s) * inv_w;
        let s_etaeta = (hee - two * h_eta[3] * s_eta - h_etaeta[3] * s) * inv_w;

        let d_u = s_xi * inv_du;
        let d_v = s_eta * inv_dv;
        let d_uu = s_xixi * inv_du2;
        let d_uv = s_xieta * inv_dudv;
        let d_vv = s_etaeta * inv_dv2;
        if s.is_empty()
            || d_u.is_empty()
            || d_v.is_empty()
            || d_uu.is_empty()
            || d_uv.is_empty()
            || d_vv.is_empty()
        {
            return None;
        }
        if let Some(slot) = du.get_mut(k) {
            *slot = d_u;
        }
        if let Some(slot) = dv.get_mut(k) {
            *slot = d_v;
        }
        if let Some(slot) = duu.get_mut(k) {
            *slot = d_uu;
        }
        if let Some(slot) = duv.get_mut(k) {
            *slot = d_uv;
        }
        if let Some(slot) = dvv.get_mut(k) {
            *slot = d_vv;
        }
    }
    Some(SpanIntervalJet {
        value,
        du,
        dv,
        duu,
        duv,
        dvv,
    })
}

// ===========================================================================
// Support Hulls, FaceSlab OBBs, Normal Cones, Span-BVH construction & queries
// ===========================================================================

/// Computes the outward-rounded AABB and projected control points of the local
/// `(du+1) x (dv+1)` B-spline support window (zero Bézier extraction!).
fn support_window_hull(
    ctrl: &[Vec<[f64; 4]>],
    i0: usize,
    i1: usize,
    j0: usize,
    j1: usize,
) -> (bool, Vec<[f64; 3]>, Aabb3) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut pts = Vec::with_capacity((i1 - i0 + 1) * (j1 - j0 + 1));
    let Some(rows) = ctrl.get(i0..=i1) else {
        return (
            false,
            Vec::new(),
            ([f64::NEG_INFINITY; 3], [f64::INFINITY; 3]),
        );
    };
    for row in rows {
        let Some(win) = row.get(j0..=j1) else {
            return (
                false,
                Vec::new(),
                ([f64::NEG_INFINITY; 3], [f64::INFINITY; 3]),
            );
        };
        for &h in win {
            if !h[3].is_finite() || h[3] <= 0.0 {
                return (
                    false,
                    Vec::new(),
                    ([f64::NEG_INFINITY; 3], [f64::INFINITY; 3]),
                );
            }
            let p = [h[0] / h[3], h[1] / h[3], h[2] / h[3]];
            if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
                return (
                    false,
                    Vec::new(),
                    ([f64::NEG_INFINITY; 3], [f64::INFINITY; 3]),
                );
            }
            pts.push(p);
            for ((lo_k, hi_k), &p_k) in lo.iter_mut().zip(hi.iter_mut()).zip(p.iter()) {
                *lo_k = lo_k.min(p_k);
                *hi_k = hi_k.max(p_k);
            }
        }
    }
    let scale = 1.0
        + lo.iter()
            .chain(hi.iter())
            .fold(0.0_f64, |m, &v| m.max(v.abs()));
    let pad = ROUNDING_PAD * scale;
    let aabb = (
        [
            (lo[0] - pad).next_down(),
            (lo[1] - pad).next_down(),
            (lo[2] - pad).next_down(),
        ],
        [
            (hi[0] + pad).next_up(),
            (hi[1] + pad).next_up(),
            (hi[2] + pad).next_up(),
        ],
    );
    (true, pts, aabb)
}

/// Computes a conservative oriented slab from a `(du+1) x (dv+1)` support point
/// window using its diagonal cross product as the candidate normal (zero Bézier extraction).
fn compute_support_slab(du: usize, dv: usize, pts: &[[f64; 3]]) -> Option<FaceSlab> {
    const MIN_SLAB_CROSS: f64 = 1.0e-12; // H-3: minimum diagonal cross length for slab normal
    const MIN_SLAB_LEN: f64 = 1.0e-15; // H-3: minimum fallback slab normal length
    let cv = dv + 1;
    if pts.len() != (du + 1) * cv {
        return None;
    }
    let p00 = *pts.first()?;
    let p10 = *pts.get(du * cv)?;
    let p01 = *pts.get(dv)?;
    let p11 = *pts.get(du * cv + dv)?;
    let d1 = Vector3::new(p11[0] - p00[0], p11[1] - p00[1], p11[2] - p00[2]);
    let d2 = Vector3::new(p01[0] - p10[0], p01[1] - p10[1], p01[2] - p10[2]);
    let mut n = d1.cross(d2);
    if !n.magnitude().is_finite() || n.magnitude() <= MIN_SLAB_CROSS {
        let e1 = Vector3::new(p10[0] - p00[0], p10[1] - p00[1], p10[2] - p00[2]);
        let e2 = Vector3::new(p01[0] - p00[0], p01[1] - p00[1], p01[2] - p00[2]);
        n = e1.cross(e2);
    }
    let len = n.magnitude();
    if !len.is_finite() || len <= MIN_SLAB_LEN {
        return None;
    }
    let normal = [n.x / len, n.y / len, n.z / len];
    slab_from_normal_and_points(normal, pts.iter().copied())
}

fn span_hull_and_points(grid: &[Vec<[f64; 4]>]) -> (bool, Vec<[f64; 3]>, Aabb3) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut pts = Vec::new();
    for row in grid {
        for &h in row {
            if !h[3].is_finite() || h[3] <= 0.0 {
                return (
                    false,
                    Vec::new(),
                    ([f64::NEG_INFINITY; 3], [f64::INFINITY; 3]),
                );
            }
            let p = [h[0] / h[3], h[1] / h[3], h[2] / h[3]];
            if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
                return (
                    false,
                    Vec::new(),
                    ([f64::NEG_INFINITY; 3], [f64::INFINITY; 3]),
                );
            }
            pts.push(p);
            for ((lo_k, hi_k), &p_k) in lo.iter_mut().zip(hi.iter_mut()).zip(p.iter()) {
                *lo_k = lo_k.min(p_k);
                *hi_k = hi_k.max(p_k);
            }
        }
    }
    let scale = 1.0
        + lo.iter()
            .chain(hi.iter())
            .fold(0.0_f64, |m, &v| m.max(v.abs()));
    let pad = ROUNDING_PAD * scale;
    let aabb = (
        [
            (lo[0] - pad).next_down(),
            (lo[1] - pad).next_down(),
            (lo[2] - pad).next_down(),
        ],
        [
            (hi[0] + pad).next_up(),
            (hi[1] + pad).next_up(),
            (hi[2] + pad).next_up(),
        ],
    );
    (true, pts, aabb)
}

fn compute_span_slab(
    du: usize,
    dv: usize,
    grid: &[Vec<[f64; 4]>],
    proj_points: &[[f64; 3]],
) -> Option<FaceSlab> {
    if proj_points.is_empty() {
        return None;
    }
    let (_, su, sv) = eval_general_bezier_ders1(grid, 0.5, 0.5);
    let mut n = su.cross(sv);
    if !(n.magnitude().is_finite() && n.magnitude() > 1.0e-12) {
        let p00 = proj_points[0];
        let p10 = proj_points[du * (dv + 1)];
        let p01 = proj_points[dv];
        let e1 = Vector3::new(p10[0] - p00[0], p10[1] - p00[1], p10[2] - p00[2]);
        let e2 = Vector3::new(p01[0] - p00[0], p01[1] - p00[1], p01[2] - p00[2]);
        n = e1.cross(e2);
    }
    let len = n.magnitude();
    if !(len.is_finite() && len > 1.0e-15) {
        return None;
    }
    let normal = [n.x / len, n.y / len, n.z / len];
    slab_from_normal_and_points(normal, proj_points.iter().copied())
}

fn slab_from_normal_and_points(
    normal: [f64; 3],
    points: impl Iterator<Item = [f64; 3]>,
) -> Option<FaceSlab> {
    let mut min_d = f64::INFINITY;
    let mut max_d = f64::NEG_INFINITY;
    let mut scale = 0.0_f64;
    let mut any = false;
    for p in points {
        any = true;
        let d = p[0] * normal[0] + p[1] * normal[1] + p[2] * normal[2];
        min_d = min_d.min(d);
        max_d = max_d.max(d);
        scale = scale.max(p[0].abs()).max(p[1].abs()).max(p[2].abs());
    }
    if !any || !min_d.is_finite() || !max_d.is_finite() {
        return None;
    }
    let pad = ROUNDING_PAD * (1.0 + scale);
    Some(FaceSlab {
        normal,
        min_d: (min_d - pad).next_down(),
        max_d: (max_d + pad).next_up(),
        scale,
    })
}

fn compute_span_normal_cone_fp(
    grid: &[Vec<[f64; 4]>],
    u_range: (f64, f64),
    v_range: (f64, f64),
) -> Option<DirCone> {
    let igrid: IntervalGrid = grid
        .iter()
        .map(|row| {
            row.iter()
                .map(|h| {
                    let pad = ROUNDING_PAD
                        * (1.0 + h[0].abs().max(h[1].abs()).max(h[2].abs()).max(h[3].abs()));
                    [
                        iv_pair(h[0] - pad, h[0] + pad),
                        iv_pair(h[1] - pad, h[1] + pad),
                        iv_pair(h[2] - pad, h[2] + pad),
                        iv_pair(h[3] - pad, h[3] + pad),
                    ]
                })
                .collect()
        })
        .collect();
    let zero = iv_point(0.0);
    let one = iv_point(1.0);
    let du_iv = iv_point(u_range.1) - iv_point(u_range.0);
    let dv_iv = iv_point(v_range.1) - iv_point(v_range.0);
    if du_iv.inf().is_nan() || du_iv.inf() <= 0.0 || dv_iv.inf().is_nan() || dv_iv.inf() <= 0.0 {
        return None;
    }
    let (_, du, dv) = enclose_interval_jet1_on_grid(&igrid, zero, one, zero, one, du_iv, dv_iv)?;
    let nx = du[1] * dv[2] - du[2] * dv[1];
    let ny = du[2] * dv[0] - du[0] * dv[2];
    let nz = du[0] * dv[1] - du[1] * dv[0];
    midpoint_cone_from_intervals([nx, ny, nz])
}

fn midpoint_cone_from_intervals(n: [Interval; 3]) -> Option<DirCone> {
    let c = Vector3::new(n[0].mid(), n[1].mid(), n[2].mid());
    let h = Vector3::new(n[0].wid() * 0.5, n[1].wid() * 0.5, n[2].wid() * 0.5);
    let norm_iv =
        |x: f64, y: f64, z: f64| (iv_point(x).sqr() + iv_point(y).sqr() + iv_point(z).sqr()).sqrt();
    let rho = norm_iv(h.x, h.y, h.z).sup();
    let cn = norm_iv(c.x, c.y, c.z).inf();
    if !cn.is_finite() || !rho.is_finite() || cn <= rho {
        return None;
    }
    let axis = c.normalize();
    let half_angle = ((rho / cn).asin() * (1.0 + 8.0 * f64::EPSILON) + 8.0 * f64::EPSILON)
        .min(std::f64::consts::PI);
    Some(DirCone { axis, half_angle })
}

fn merge_aabb(a: &Aabb3, b: &Aabb3) -> Aabb3 {
    (
        [a.0[0].min(b.0[0]), a.0[1].min(b.0[1]), a.0[2].min(b.0[2])],
        [a.1[0].max(b.1[0]), a.1[1].max(b.1[1]), a.1[2].max(b.1[2])],
    )
}

fn build_bvh_recursive(
    spans: &[ComputationalSpan],
    u0: usize,
    u1: usize,
    v0: usize,
    v1: usize,
    nv_total: usize,
    nodes: &mut Vec<SpanBvhNode>,
) -> Option<usize> {
    let du = u1 - u0;
    let dv = v1 - v0;
    if du == 1 && dv == 1 {
        let span_idx = u0 * nv_total + v0;
        let span = spans.get(span_idx)?;
        let idx = nodes.len();
        nodes.push(SpanBvhNode {
            aabb: span.aabb,
            all_weights_positive: span.all_weights_positive,
            slab: span.slab,
            u_range: span.u_range,
            v_range: span.v_range,
            kind: SpanBvhKind::Leaf(span_idx),
        });
        return Some(idx);
    }
    let (left, right) = if du >= dv {
        let mid = u0 + du / 2;
        let l = build_bvh_recursive(spans, u0, mid, v0, v1, nv_total, nodes)?;
        let r = build_bvh_recursive(spans, mid, u1, v0, v1, nv_total, nodes)?;
        (l, r)
    } else {
        let mid = v0 + dv / 2;
        let l = build_bvh_recursive(spans, u0, u1, v0, mid, nv_total, nodes)?;
        let r = build_bvh_recursive(spans, u0, u1, mid, v1, nv_total, nodes)?;
        (l, r)
    };
    let nl = nodes.get(left)?;
    let nr = nodes.get(right)?;
    let all_weights_positive = nl.all_weights_positive && nr.all_weights_positive;
    let aabb = merge_aabb(&nl.aabb, &nr.aabb);
    let u_range = (
        nl.u_range.0.min(nr.u_range.0),
        nl.u_range.1.max(nr.u_range.1),
    );
    let v_range = (
        nl.v_range.0.min(nr.v_range.0),
        nl.v_range.1.max(nr.v_range.1),
    );
    let slab = if all_weights_positive {
        let avg_n = match (nl.slab, nr.slab) {
            (Some(sa), Some(sb)) => {
                let s = [
                    sa.normal[0] + sb.normal[0],
                    sa.normal[1] + sb.normal[1],
                    sa.normal[2] + sb.normal[2],
                ];
                let len = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
                (len > 1.0e-12 && len.is_finite()).then_some([s[0] / len, s[1] / len, s[2] / len])
            }
            (Some(sa), None) => Some(sa.normal),
            (None, Some(sb)) => Some(sb.normal),
            (None, None) => None,
        };
        avg_n.and_then(|n| {
            let pts = (u0..u1).flat_map(|iu| {
                (v0..v1).flat_map(move |iv| {
                    spans
                        .get(iu * nv_total + iv)
                        .into_iter()
                        .flat_map(|s| s.support_points.iter().copied())
                })
            });
            slab_from_normal_and_points(n, pts)
        })
    } else {
        None
    };
    let idx = nodes.len();
    nodes.push(SpanBvhNode {
        aabb,
        all_weights_positive,
        slab,
        u_range,
        v_range,
        kind: SpanBvhKind::Internal { left, right },
    });
    Some(idx)
}

/// Maximum recursive homogeneous de Casteljau halving depth for thin-shell
/// slab refinement on surviving leaf span pairs (§9.2).
const THIN_SHELL_SUBDIV_DEPTH: u8 = 4;

fn split_half_1d(coeffs: &[[f64; 4]]) -> (Vec<[f64; 4]>, Vec<[f64; 4]>) {
    let n = coeffs.len();
    if n == 0 {
        return (Vec::new(), Vec::new());
    }
    let mut work = coeffs.to_vec();
    let mut left = Vec::with_capacity(n);
    let mut right = vec![[0.0; 4]; n];
    if let Some(&first) = work.first() {
        left.push(first);
    }
    if let (Some(dst), Some(&last)) = (right.last_mut(), work.last()) {
        *dst = last;
    }
    let cells = Cell::from_mut(work.as_mut_slice()).as_slice_of_cells();
    for level in 1..n {
        if let Some(sub) = cells.get(..=n - level) {
            for pair in sub.windows(2) {
                if let [c0, c1] = pair {
                    c0.set(lerp4(c0.get(), c1.get(), 0.5, 0.5));
                }
            }
        }
        if let Some(first) = cells.first() {
            left.push(first.get());
        }
        if let (Some(dst), Some(src)) = (right.get_mut(n - 1 - level), cells.get(n - 1 - level)) {
            *dst = src.get();
        }
    }
    (left, right)
}

fn split_grid_u(grid: &[Vec<[f64; 4]>]) -> (Vec<Vec<[f64; 4]>>, Vec<Vec<[f64; 4]>>) {
    let cu = grid.len();
    let cv = grid.first().map_or(0, Vec::len);
    let mut left = vec![vec![[0.0; 4]; cv]; cu];
    let mut right = vec![vec![[0.0; 4]; cv]; cu];
    for j in 0..cv {
        let col: Vec<[f64; 4]> = grid.iter().filter_map(|row| row.get(j).copied()).collect();
        let (l, r) = split_half_1d(&col);
        for ((l_row, r_row), (&lv, &rv)) in left
            .iter_mut()
            .zip(right.iter_mut())
            .zip(l.iter().zip(r.iter()))
        {
            if let Some(slot) = l_row.get_mut(j) {
                *slot = lv;
            }
            if let Some(slot) = r_row.get_mut(j) {
                *slot = rv;
            }
        }
    }
    (left, right)
}

fn split_grid_v(grid: &[Vec<[f64; 4]>]) -> (Vec<Vec<[f64; 4]>>, Vec<Vec<[f64; 4]>>) {
    let mut left = Vec::with_capacity(grid.len());
    let mut right = Vec::with_capacity(grid.len());
    for row in grid {
        let (l, r) = split_half_1d(row);
        left.push(l);
        right.push(r);
    }
    (left, right)
}

fn grid_split_axis_u(grid: &[Vec<[f64; 4]>]) -> bool {
    let cu = grid.len();
    let cv = grid.first().map_or(0, Vec::len);
    if cu <= 2 && cv > 2 {
        return false;
    }
    if cv <= 2 && cu > 2 {
        return true;
    }
    let proj = |h: [f64; 4]| [h[0] / h[3], h[1] / h[3], h[2] / h[3]];
    let d2 = |a: [f64; 3], b: [f64; 3]| {
        (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
    };
    let (Some(&g00), Some(&g10), Some(&g01), Some(&g11)) = (
        grid.first().and_then(|r| r.first()),
        grid.get(cu - 1).and_then(|r| r.first()),
        grid.first().and_then(|r| r.get(cv - 1)),
        grid.get(cu - 1).and_then(|r| r.get(cv - 1)),
    ) else {
        return true;
    };
    let u_span = d2(proj(g00), proj(g10)).max(d2(proj(g01), proj(g11)));
    let v_span = d2(proj(g00), proj(g01)).max(d2(proj(g10), proj(g11)));
    u_span >= v_span
}

fn subgrids_disjoint(
    du_a: usize,
    dv_a: usize,
    ga: &[Vec<[f64; 4]>],
    du_b: usize,
    dv_b: usize,
    gb: &[Vec<[f64; 4]>],
    depth: u8,
) -> bool {
    let (pos_a, pts_a, aabb_a) = span_hull_and_points(ga);
    let (pos_b, pts_b, aabb_b) = span_hull_and_points(gb);
    if !pos_a || !pos_b {
        return false;
    }
    if aabb_disjoint(&aabb_a, &aabb_b) {
        return true;
    }
    if let Some(slab_a) = compute_span_slab(du_a, dv_a, ga, &pts_a) {
        if slab_separates_points(slab_a, &pts_b) {
            return true;
        }
    }
    if let Some(slab_b) = compute_span_slab(du_b, dv_b, gb, &pts_b) {
        if slab_separates_points(slab_b, &pts_a) {
            return true;
        }
    }
    if depth == 0 {
        return false;
    }
    let (a0, a1) = if grid_split_axis_u(ga) {
        split_grid_u(ga)
    } else {
        split_grid_v(ga)
    };
    let (b0, b1) = if grid_split_axis_u(gb) {
        split_grid_u(gb)
    } else {
        split_grid_v(gb)
    };
    for sub_a in [&a0, &a1] {
        for sub_b in [&b0, &b1] {
            if !subgrids_disjoint(du_a, dv_a, sub_a, du_b, dv_b, sub_b, depth - 1) {
                return false;
            }
        }
    }
    true
}

#[inline]
fn aabb_disjoint(a: &Aabb3, b: &Aabb3) -> bool {
    a.1[0] < b.0[0]
        || b.1[0] < a.0[0]
        || a.1[1] < b.0[1]
        || b.1[1] < a.0[1]
        || a.1[2] < b.0[2]
        || b.1[2] < a.0[2]
}

#[inline]
fn aabb_diag_sq(a: &Aabb3) -> f64 {
    let dx = a.1[0] - a.0[0];
    let dy = a.1[1] - a.0[1];
    let dz = a.1[2] - a.0[2];
    dx * dx + dy * dy + dz * dz
}

#[inline]
fn aabb_point_dist_sq(a: &Aabb3, p: [f64; 3]) -> f64 {
    let mut s = 0.0;
    for ((&lo_k, &hi_k), &p_k) in a.0.iter().zip(a.1.iter()).zip(p.iter()) {
        let d = (lo_k - p_k).max(0.0).max(p_k - hi_k);
        s += d * d;
    }
    s
}

#[inline]
fn slab_separates_aabb(slab: FaceSlab, other: &Aabb3) -> bool {
    let n = slab.normal;
    let c = [
        0.5 * (other.0[0] + other.1[0]),
        0.5 * (other.0[1] + other.1[1]),
        0.5 * (other.0[2] + other.1[2]),
    ];
    let e = [
        0.5 * (other.1[0] - other.0[0]),
        0.5 * (other.1[1] - other.0[1]),
        0.5 * (other.1[2] - other.0[2]),
    ];
    let center_d = c[0] * n[0] + c[1] * n[1] + c[2] * n[2];
    let radius = e[0] * n[0].abs() + e[1] * n[1].abs() + e[2] * n[2].abs();
    let other_scale = other
        .0
        .iter()
        .chain(other.1.iter())
        .fold(0.0_f64, |m, &v| m.max(v.abs()));
    let tol = 1.0e-9 * (1.0 + slab.scale.max(other_scale));
    (center_d + radius) < slab.min_d - tol || (center_d - radius) > slab.max_d + tol
}

#[inline]
fn slab_separates_points(slab: FaceSlab, other_pts: &[[f64; 3]]) -> bool {
    if other_pts.is_empty() {
        return false;
    }
    let n = slab.normal;
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut other_scale = 0.0_f64;
    for p in other_pts {
        let d = p[0] * n[0] + p[1] * n[1] + p[2] * n[2];
        lo = lo.min(d);
        hi = hi.max(d);
        other_scale = other_scale.max(p[0].abs()).max(p[1].abs()).max(p[2].abs());
    }
    let tol = 1.0e-9 * (1.0 + slab.scale.max(other_scale));
    hi < slab.min_d - tol || lo > slab.max_d + tol
}

#[inline]
fn ranges_overlap(a: (f64, f64), b: (f64, f64)) -> bool {
    let (a0, a1) = (a.0.min(a.1), a.0.max(a.1));
    let (b0, b1) = (b.0.min(b.1), b.0.max(b.1));
    a0 <= b1 && b0 <= a1
}

#[derive(Clone, Copy, Debug)]
struct BvhQueueEntry {
    dist_sq: f64,
    node_idx: usize,
}

impl PartialEq for BvhQueueEntry {
    fn eq(&self, other: &Self) -> bool {
        self.dist_sq.to_bits() == other.dist_sq.to_bits() && self.node_idx == other.node_idx
    }
}
impl Eq for BvhQueueEntry {}

impl PartialOrd for BvhQueueEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BvhQueueEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .dist_sq
            .total_cmp(&self.dist_sq)
            .then_with(|| other.node_idx.cmp(&self.node_idx))
    }
}

fn nearest_on_span(
    span: &ComputationalSpan,
    fp: &ExtractedFpSpan,
    point: Point3,
    xi_range: (f64, f64),
    eta_range: (f64, f64),
    trials: usize,
) -> Option<((f64, f64), f64)> {
    const DIV: usize = 6;
    let mut best_xi = 0.5 * (xi_range.0 + xi_range.1);
    let mut best_eta = 0.5 * (eta_range.0 + eta_range.1);
    let mut best_d2 = f64::INFINITY;
    for i in 0..=DIV {
        let xi = xi_range.0 + (xi_range.1 - xi_range.0) * (i as f64 / DIV as f64);
        for j in 0..=DIV {
            let eta = eta_range.0 + (eta_range.1 - eta_range.0) * (j as f64 / DIV as f64);
            let p = eval_fp_subs(fp, xi, eta);
            let d2 = (p - point).magnitude2();
            if d2.is_finite() && d2 < best_d2 {
                best_d2 = d2;
                best_xi = xi;
                best_eta = eta;
            }
        }
    }
    if !best_d2.is_finite() {
        return None;
    }

    let function = |param: Vector3| {
        let (xi, eta, w) = (param.x, param.y, param.z);
        let (s, s_xi, s_eta, s_xixi, s_xieta, s_etaeta) = if let Some(fast) = fp.fast_bezier {
            fast.eval_ders2_local(xi, eta)
        } else {
            eval_general_bezier_ders2(&fp.fp_grid, xi, eta)
        };
        let cross = s_xi.cross(s_eta);
        CalcOutput {
            value: (s - point) + cross * w,
            derivation: Matrix3::from_cols(
                s_xi + (s_xixi.cross(s_eta) + s_xi.cross(s_xieta)) * w,
                s_eta + (s_xieta.cross(s_eta) + s_xi.cross(s_etaeta)) * w,
                cross,
            ),
        }
    };
    if let Ok(sol) = newton::solve(
        function,
        Vector3::new(best_xi, best_eta, 0.0),
        trials.max(8),
    ) {
        if sol.x.is_finite() && sol.y.is_finite() {
            let xi_c = sol.x.clamp(xi_range.0, xi_range.1);
            let eta_c = sol.y.clamp(eta_range.0, eta_range.1);
            let p = eval_fp_subs(fp, xi_c, eta_c);
            let d2 = (p - point).magnitude2();
            if d2.is_finite() && d2 < best_d2 {
                best_d2 = d2;
                best_xi = xi_c;
                best_eta = eta_c;
            }
        }
    }

    let edge_starts = [
        (best_xi, eta_range.0, true),
        (best_xi, eta_range.1, true),
        (xi_range.0, best_eta, false),
        (xi_range.1, best_eta, false),
    ];
    for (s_xi, s_eta, vary_xi) in edge_starts {
        let mut t = if vary_xi { s_xi } else { s_eta };
        let (lo, hi) = if vary_xi { xi_range } else { eta_range };
        for _ in 0..8 {
            let (xi, eta) = if vary_xi { (t, s_eta) } else { (s_xi, t) };
            let (s, s_xi_v, s_eta_v, s_xixi, _, s_etaeta) = if let Some(fast) = fp.fast_bezier {
                fast.eval_ders2_local(xi, eta)
            } else {
                eval_general_bezier_ders2(&fp.fp_grid, xi, eta)
            };
            let (d1, d2_v) = if vary_xi {
                (s_xi_v, s_xixi)
            } else {
                (s_eta_v, s_etaeta)
            };
            const MIN_EDGE_HESSIAN: f64 = 1.0e-15; // H-3: minimum Newton edge-projection Hessian
            let diff = s - point;
            let g = diff.dot(d1);
            let h = d1.dot(d1) + diff.dot(d2_v);
            if !h.is_finite() || !g.is_finite() || h <= MIN_EDGE_HESSIAN {
                break;
            }
            let next_t = (t - g / h).clamp(lo, hi);
            if (next_t - t).abs() <= 1.0e-13 {
                t = next_t;
                break;
            }
            t = next_t;
        }
        let (xi, eta) = if vary_xi { (t, s_eta) } else { (s_xi, t) };
        let p = eval_fp_subs(fp, xi, eta);
        let d2 = (p - point).magnitude2();
        if d2.is_finite() && d2 < best_d2 {
            best_d2 = d2;
            best_xi = xi;
            best_eta = eta;
        }
    }

    Some((span.to_global(best_xi, best_eta), best_d2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use truck_geometry::prelude::{
        BSplineCurve, BSplineSurface, KnotVec, ParametricSurface, ParametricSurface3D,
    };

    fn net_from_nurbs(nurbs: &NurbsSurface<Vector4>) -> Result<RationalNet, String> {
        let bsp = nurbs.non_rationalized();
        let (du, dv) = bsp.degrees();
        let ku = bsp.uknot_vec().as_slice().to_vec();
        let kv = bsp.vknot_vec().as_slice().to_vec();
        let rows = bsp.control_points();
        let cu = rows.len();
        let cv = rows
            .first()
            .ok_or_else(|| "NURBS surface has no control rows".to_string())?
            .len();
        let mut points = Vec::with_capacity(cu * cv);
        let mut weights = Vec::with_capacity(cu * cv);
        for j in 0..cv {
            for row in rows {
                let h = *row
                    .get(j)
                    .ok_or_else(|| "NURBS control row index in bounds".to_string())?;
                points.push([h.x / h.w, h.y / h.w, h.z / h.w]);
                weights.push(h.w);
            }
        }
        let u0 = *ku.first().ok_or_else(|| "empty ku".to_string())?;
        let u1 = *ku.last().ok_or_else(|| "empty ku".to_string())?;
        let v0 = *kv.first().ok_or_else(|| "empty kv".to_string())?;
        let v1 = *kv.last().ok_or_else(|| "empty kv".to_string())?;
        let loop_uv = vec![
            [u0.clamp(0.0, 1.0), v0.clamp(0.0, 1.0)],
            [u1.clamp(0.0, 1.0), v0.clamp(0.0, 1.0)],
            [u1.clamp(0.0, 1.0), v1.clamp(0.0, 1.0)],
            [u0.clamp(0.0, 1.0), v1.clamp(0.0, 1.0)],
        ];
        RationalNet::from_parts(du, dv, ku, kv, points, weights, loop_uv)
            .ok_or_else(|| "valid test rational net".to_string())
    }

    fn refine_nurbs_knots(
        nurbs: &NurbsSurface<Vector4>,
        extra_u: &[f64],
        extra_v: &[f64],
    ) -> NurbsSurface<Vector4> {
        let mut bsp = nurbs.non_rationalized().clone();
        for &u in extra_u {
            bsp.add_uknot(u);
        }
        for &v in extra_v {
            bsp.add_vknot(v);
        }
        NurbsSurface::new(bsp)
    }

    fn make_smooth_multispan_surface(ku: Vec<f64>, kv: Vec<f64>) -> NurbsSurface<Vector4> {
        let du = 3usize;
        let dv = 3usize;
        let cu = ku.len() - du - 1;
        let cv = kv.len() - dv - 1;
        let mut grid = Vec::with_capacity(cu);
        for i in 0..cu {
            let mut row = Vec::with_capacity(cv);
            let u = i as f64 / (cu - 1) as f64;
            for j in 0..cv {
                let v = j as f64 / (cv - 1) as f64;
                let x = -1500.0 + 40.0 * u + 2.0 * (v * std::f64::consts::PI).sin();
                let y = 320.0 + 30.0 * v + 1.5 * (u * std::f64::consts::PI).cos();
                let z = 600.0 + 5.0 * (u * 2.0).sin() * (v * 2.0).cos() + 0.8 * u * v;
                let w = 1.0 + 0.15 * ((i + 2 * j) as f64 / (cu + 2 * cv) as f64);
                row.push(Vector4::new(x * w, y * w, z * w, w));
            }
            grid.push(row);
        }
        NurbsSurface::new(BSplineSurface::new(
            (KnotVec::from(ku), KnotVec::from(kv)),
            grid,
        ))
    }

    #[test]
    fn m2_lazy_support_bvh_extracts_zero_bezier_spans_on_pruned_pairs_and_localized_queries(
    ) -> Result<(), String> {
        // 16 x 4 = 64 spans
        let ku = KnotVec::uniform_knot(3, 16).as_slice().to_vec();
        let kv = KnotVec::uniform_knot(3, 4).as_slice().to_vec();
        let surf_a = make_smooth_multispan_surface(ku.clone(), kv.clone());
        let mut bsp_b = surf_a.non_rationalized().clone();
        for pt in bsp_b.control_points_mut() {
            pt.z += 50.0 * pt.w; // shifted +50 mm in Z -> completely disjoint!
        }
        let surf_b = NurbsSurface::new(bsp_b);

        let idx_a = SpanIndex::from_nurbs(CarrierId(100), &surf_a)
            .ok_or_else(|| "span index a builds".to_string())?;
        let idx_b = SpanIndex::from_nurbs(CarrierId(101), &surf_b)
            .ok_or_else(|| "span index b builds".to_string())?;
        assert_eq!(idx_a.span_counts(), (16, 4));
        assert_eq!(idx_a.extracted_fp_span_count(), 0);
        assert_eq!(idx_a.extracted_interval_span_count(), 0);

        // Disjoint pair is proved disjoint at support-hull level with ZERO Bézier extraction!
        assert!(idx_a.coupled_disjoint(&idx_b));
        assert_eq!(idx_a.extracted_fp_span_count(), 0);
        assert_eq!(idx_b.extracted_fp_span_count(), 0);
        assert_eq!(idx_a.extracted_interval_span_count(), 0);

        // Localized nearest_uv near corner (0.02, 0.05) touches only a small fraction of 64 spans.
        let p = surf_a.subs(0.02, 0.05);
        let q = p + surf_a.normal(0.02, 0.05) * 0.05;
        let (u_got, v_got) = idx_a
            .nearest_uv(q, None, 24)
            .ok_or_else(|| "nearest_uv resolves".to_string())?;
        assert!((u_got - 0.02).abs() < 1.0e-7 && (v_got - 0.05).abs() < 1.0e-7);
        assert!(
            idx_a.extracted_fp_span_count() < 10,
            "localized nearest_uv extracted too many spans: {}/64",
            idx_a.extracted_fp_span_count()
        );
        assert_eq!(idx_a.extracted_interval_span_count(), 0);
        Ok(())
    }

    #[test]
    fn m2_cross_span_jet1_encloses_values_and_derivatives_across_knot_grid_corner(
    ) -> Result<(), String> {
        let ku = vec![0.0, 0.0, 0.0, 0.0, 0.4, 1.0, 1.0, 1.0, 1.0];
        let kv = vec![0.0, 0.0, 0.0, 0.0, 0.6, 1.0, 1.0, 1.0, 1.0];
        let surf = make_smooth_multispan_surface(ku, kv);
        let carrier =
            SplineCarrier::from_net(CarrierId(102), net_from_nurbs(&surf)?, DeckRank::Rank0)
                .ok_or_else(|| "carrier 102 builds".to_string())?;

        // Box straddling the 4-span knot-grid corner (0.4, 0.6)!
        let u_box = iv_pair(0.35, 0.45);
        let v_box = iv_pair(0.55, 0.65);
        let jet = carrier
            .enclose_jet1_cross_span(u_box, v_box)
            .ok_or_else(|| "cross-span jet1 encloses".to_string())?;
        for &u in &[0.35, 0.39, 0.40, 0.41, 0.45] {
            for &v in &[0.55, 0.59, 0.60, 0.61, 0.65] {
                let p = surf.subs(u, v);
                let su = surf.uder(u, v);
                let sv = surf.vder(u, v);
                for (k, ((val_iv, du_iv), dv_iv)) in jet
                    .value
                    .iter()
                    .zip(jet.du.iter())
                    .zip(jet.dv.iter())
                    .enumerate()
                {
                    let [px, py, pz] = [p.x, p.y, p.z];
                    let [sux, suy, suz] = [su.x, su.y, su.z];
                    let [svx, svy, svz] = [sv.x, sv.y, sv.z];
                    let p_coord = [px, py, pz]
                        .get(k)
                        .copied()
                        .ok_or_else(|| "axis in bounds".to_string())?;
                    let su_coord = [sux, suy, suz]
                        .get(k)
                        .copied()
                        .ok_or_else(|| "axis in bounds".to_string())?;
                    let sv_coord = [svx, svy, svz]
                        .get(k)
                        .copied()
                        .ok_or_else(|| "axis in bounds".to_string())?;
                    assert!(val_iv.contains(p_coord), "value[{k}] missed at ({u},{v})");
                    assert!(du_iv.contains(su_coord), "du[{k}] missed at ({u},{v})");
                    assert!(dv_iv.contains(sv_coord), "dv[{k}] missed at ({u},{v})");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn m2_injectivity_certificates_positive_and_negative_n6() -> Result<(), String> {
        // 1. Moderately curved multi-span panel -> ProjectedContraction certified.
        let ku = vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0];
        let kv = vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0];
        let cu = ku.len() - 4;
        let cv = kv.len() - 4;
        let mut grid = Vec::new();
        for i in 0..cu {
            let mut row = Vec::new();
            for j in 0..cv {
                let u = i as f64 / (cu - 1) as f64;
                let v = j as f64 / (cv - 1) as f64;
                let z = 0.05 * u * u + 0.04 * v * v;
                row.push(Vector4::new(10.0 * u, 10.0 * v, z, 1.0));
            }
            grid.push(row);
        }
        let gentle = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::from(ku), KnotVec::from(kv)),
            grid,
        ));
        let c_gentle =
            SplineCarrier::from_net(CarrierId(200), net_from_nurbs(&gentle)?, DeckRank::Rank0)
                .ok_or_else(|| "carrier 200 builds".to_string())?;
        assert!(matches!(
            c_gentle.certify_injectivity(),
            InjectivityCert::ProjectedContraction { q_upper, .. } if q_upper < 1.0
        ));

        // 2. Strongly flared/sheared monotone-Z multi-span loft: large u-varying
        //    lateral shear X_v ∈ [-10, +10] defeats ProjectedContraction (q >= 1),
        //    while exact u-invariant Z_j = 0, 5, 10 (h_v > 0) + monotone X_u > 0
        //    certifies global injectivity via MonotoneLoft!
        let ku_loft = KnotVec::from(vec![0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0]);
        let kv_z = KnotVec::from(vec![0.0, 0.0, 0.5, 1.0, 1.0]);
        let u_vals = [0.0, 0.25, 0.75, 1.0];
        let v_vals = [0.0, 0.5, 1.0];
        let loft_grid: Vec<Vec<Vector4>> = u_vals
            .iter()
            .map(|&u| {
                v_vals
                    .iter()
                    .map(|&v| {
                        let x = 2.0 * u + 20.0 * v * (u - 0.5) + 4.0 * u;
                        let y = 1.5 * (std::f64::consts::PI * u).sin() + 6.0 * v;
                        let z = 10.0 * v;
                        Vector4::new(x, y, z, 1.0)
                    })
                    .collect()
            })
            .collect();
        let flared = NurbsSurface::new(BSplineSurface::new((ku_loft, kv_z), loft_grid));
        let c_semi =
            SplineCarrier::from_net(CarrierId(201), net_from_nurbs(&flared)?, DeckRank::Rank0)
                .ok_or_else(|| "carrier 201 builds".to_string())?;
        assert!(matches!(
            c_semi.certify_injectivity(),
            InjectivityCert::MonotoneLoft { min_slope, .. } if min_slope > 0.0
        ));

        // 3. Negative certification test N6: 270-degree cylinder wraps back on both X and Y,
        //    so neither ProjectedContraction nor MonotoneLoft may falsely certify global injectivity.
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let ku_270 = KnotVec::from(vec![
            0.0,
            0.0,
            0.0,
            1.0 / 3.0,
            1.0 / 3.0,
            2.0 / 3.0,
            2.0 / 3.0,
            1.0,
            1.0,
            1.0,
        ]);
        let arc_270 = [
            (5.0, 0.0, 1.0),
            (5.0 * w, 5.0 * w, w),
            (0.0, 5.0, 1.0),
            (-5.0 * w, 5.0 * w, w),
            (-5.0, 0.0, 1.0),
            (-5.0 * w, -5.0 * w, w),
            (0.0, -5.0, 1.0),
        ];
        let grid_270: Vec<Vec<Vector4>> = arc_270
            .iter()
            .map(|&(x, y, wt)| {
                vec![
                    Vector4::new(x, y, 0.0, wt),
                    Vector4::new(x, y, 10.0 * wt, wt),
                ]
            })
            .collect();
        let cyl_270 = NurbsSurface::new(BSplineSurface::new(
            (ku_270, KnotVec::bezier_knot(1)),
            grid_270,
        ));
        let c_270 =
            SplineCarrier::from_net(CarrierId(202), net_from_nurbs(&cyl_270)?, DeckRank::Rank0)
                .ok_or_else(|| "carrier 202 builds".to_string())?;
        assert_eq!(c_270.certify_injectivity(), InjectivityCert::Unverified);
        Ok(())
    }

    #[test]
    fn m2_bounded_agreement_skewed_knots_and_high_degree_rational() -> Result<(), String> {
        let ku = vec![0.0, 0.0, 0.0, 0.0, 0.0001, 0.01, 0.5, 1.0, 1.0, 1.0, 1.0];
        let kv = vec![0.0, 0.0, 0.0, 0.0, 0.0002, 0.7, 1.0, 1.0, 1.0, 1.0];
        let skewed = make_smooth_multispan_surface(ku, kv);
        let carrier =
            SplineCarrier::from_net(CarrierId(1), net_from_nurbs(&skewed)?, DeckRank::Rank0)
                .ok_or_else(|| "carrier 1 builds".to_string())?;
        let idx = carrier
            .span_index()
            .ok_or_else(|| "carrier 1 span index".to_string())?;
        assert_eq!(idx.span_counts(), (4, 3));

        for &u in &[0.0, 0.00005, 0.0001, 0.005, 0.25, 0.73, 1.0] {
            for &v in &[0.0, 0.0001, 0.0002, 0.35, 0.85, 1.0] {
                let p0 = skewed.subs(u, v);
                let (p1, su1, sv1, suu1, suv1, svv1) = idx.eval_ders2(u, v);
                let scale = 1.0 + p0.x.abs().max(p0.y.abs()).max(p0.z.abs());
                assert!(
                    (p0 - p1).magnitude() <= 1.0e-11 * scale,
                    "subs mismatch at ({u},{v}): {}",
                    (p0 - p1).magnitude()
                );
                let su0 = skewed.uder(u, v);
                let sv0 = skewed.vder(u, v);
                let d1_scale = 1.0 + su0.magnitude().max(sv0.magnitude());
                assert!((su0 - su1).magnitude() <= 1.0e-8 * d1_scale);
                assert!((sv0 - sv1).magnitude() <= 1.0e-8 * d1_scale);
                if u > 0.0002 && u < 0.99 && (u - 0.01).abs() > 1e-6 && (u - 0.5).abs() > 1e-6 {
                    let suu0 = skewed.uuder(u, v);
                    let suv0 = skewed.uvder(u, v);
                    let svv0 = skewed.vvder(u, v);
                    let d2_scale =
                        1.0 + suu0.magnitude().max(suv0.magnitude()).max(svv0.magnitude());
                    assert!((suu0 - suu1).magnitude() <= 1.0e-6 * d2_scale);
                    assert!((suv0 - suv1).magnitude() <= 1.0e-6 * d2_scale);
                    assert!((svv0 - svv1).magnitude() <= 1.0e-6 * d2_scale);
                }
            }
        }

        // Case #16: High-degree rational NURBS (degree 5 x 4, 2 x 2 spans).
        let ku5 = vec![
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.4, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
        ];
        let kv4 = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.6, 1.0, 1.0, 1.0, 1.0, 1.0];
        let cu = ku5.len() - 6;
        let cv = kv4.len() - 5;
        let mut grid = Vec::new();
        for i in 0..cu {
            let mut row = Vec::new();
            for j in 0..cv {
                let u = i as f64 / (cu - 1) as f64;
                let v = j as f64 / (cv - 1) as f64;
                let w = 0.8 + 0.4 * ((i + j) as f64 / (cu + cv) as f64);
                row.push(Vector4::new(
                    (10.0 * u) * w,
                    (8.0 * v) * w,
                    (2.0 * u * u - 1.5 * v * v + u * v) * w,
                    w,
                ));
            }
            grid.push(row);
        }
        let hi = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::from(ku5), KnotVec::from(kv4)),
            grid,
        ));
        let hi_idx = SpanIndex::from_nurbs(CarrierId(2), &hi)
            .ok_or_else(|| "hi span index builds".to_string())?;
        assert_eq!(hi_idx.span_counts(), (2, 2));
        for &(u, v) in &[(0.12, 0.23), (0.39, 0.59), (0.71, 0.82)] {
            let p0 = hi.subs(u, v);
            let (p1, su1, sv1, suu1, suv1, svv1) = hi_idx.eval_ders2(u, v);
            assert!((p0 - p1).magnitude() < 1.0e-11);
            assert!((hi.uder(u, v) - su1).magnitude() < 1.0e-10);
            assert!((hi.vder(u, v) - sv1).magnitude() < 1.0e-10);
            assert!((hi.uuder(u, v) - suu1).magnitude() < 1.0e-9);
            assert!((hi.uvder(u, v) - suv1).magnitude() < 1.0e-9);
            assert!((hi.vvder(u, v) - svv1).magnitude() < 1.0e-9);
        }
        Ok(())
    }

    #[test]
    fn m2_certified_interval_enclosure_against_exact_analytical_cylinder_oracle(
    ) -> Result<(), String> {
        let r = 5.0_f64;
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let ku = KnotVec::from(vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0]);
        let kv = KnotVec::from(vec![0.0, 0.0, 1.0, 1.0]);
        let row_pts = [
            (r, 0.0, 1.0),
            (r * w, r * w, w),
            (0.0, r, 1.0),
            (-r * w, r * w, w),
            (-r, 0.0, 1.0),
        ];
        let mut grid = Vec::new();
        for &(x, y, wt) in &row_pts {
            grid.push(vec![
                Vector4::new(x, y, 0.0, wt),
                Vector4::new(x, y, 10.0 * wt, wt),
            ]);
        }
        let cyl = NurbsSurface::new(BSplineSurface::new((ku, kv), grid));
        let refined = refine_nurbs_knots(&cyl, &[0.13, 0.25, 0.77], &[0.31]);
        let carrier =
            SplineCarrier::from_net(CarrierId(3), net_from_nurbs(&refined)?, DeckRank::Rank0)
                .ok_or_else(|| "carrier 3 builds".to_string())?;
        let idx = carrier
            .span_index()
            .ok_or_else(|| "carrier 3 span index".to_string())?;

        for iu in 0..idx.span_counts().0 {
            for iv in 0..idx.span_counts().1 {
                let span = idx
                    .span(iu, iv)
                    .ok_or_else(|| format!("span ({iu},{iv}) present"))?;
                let xi_box = iv_pair(0.2, 0.45);
                let eta_box = iv_pair(0.1, 0.6);
                let jet = idx
                    .interval_jet(iu, iv, xi_box, eta_box)
                    .ok_or_else(|| format!("interval jet ({iu},{iv}) builds"))?;
                let [r_x, r_y, _] = jet.value;
                let r2_iv = r_x.sqr() + r_y.sqr();
                assert!(
                    r2_iv.contains(r * r),
                    "exact R^2=25 not in {r2_iv:?} on span ({iu},{iv})"
                );
                for &xi in &[0.2, 0.325, 0.45] {
                    for &eta in &[0.1, 0.35, 0.6] {
                        let (u, v) = span.to_global(xi, eta);
                        let p = cyl.subs(u, v);
                        let su = cyl.uder(u, v);
                        let sv = cyl.vder(u, v);
                        let suu = cyl.uuder(u, v);
                        let suv = cyl.uvder(u, v);
                        let svv = cyl.vvder(u, v);
                        for (k, ((val_iv, du_iv), dv_iv)) in jet
                            .value
                            .iter()
                            .zip(jet.du.iter())
                            .zip(jet.dv.iter())
                            .enumerate()
                        {
                            let p_coord = [p.x, p.y, p.z]
                                .get(k)
                                .copied()
                                .ok_or_else(|| "axis in bounds".to_string())?;
                            let su_coord = [su.x, su.y, su.z]
                                .get(k)
                                .copied()
                                .ok_or_else(|| "axis in bounds".to_string())?;
                            let sv_coord = [sv.x, sv.y, sv.z]
                                .get(k)
                                .copied()
                                .ok_or_else(|| "axis in bounds".to_string())?;
                            let duu_coord = [suu.x, suu.y, suu.z]
                                .get(k)
                                .copied()
                                .ok_or_else(|| "axis in bounds".to_string())?;
                            let duv_coord = [suv.x, suv.y, suv.z]
                                .get(k)
                                .copied()
                                .ok_or_else(|| "axis in bounds".to_string())?;
                            let dvv_coord = [svv.x, svv.y, svv.z]
                                .get(k)
                                .copied()
                                .ok_or_else(|| "axis in bounds".to_string())?;
                            assert!(val_iv.contains(p_coord));
                            assert!(du_iv.contains(su_coord));
                            assert!(dv_iv.contains(sv_coord));
                            let duu_iv = jet
                                .duu
                                .get(k)
                                .ok_or_else(|| "duu axis in bounds".to_string())?;
                            let duv_iv = jet
                                .duv
                                .get(k)
                                .ok_or_else(|| "duv axis in bounds".to_string())?;
                            let dvv_iv = jet
                                .dvv
                                .get(k)
                                .ok_or_else(|| "dvv axis in bounds".to_string())?;
                            assert!(duu_iv.contains(duu_coord));
                            assert!(duv_iv.contains(duv_coord));
                            assert!(dvv_iv.contains(dvv_coord));
                        }
                    }
                }
                let (u0, v0) = span.to_global(0.2, 0.1);
                let (u1, v1) = span.to_global(0.45, 0.6);
                let bx = idx
                    .enclose_subbox((u0, u1), (v0, v1))
                    .ok_or_else(|| "subbox encloses".to_string())?;
                let mid = cyl.subs(0.5 * (u0 + u1), 0.5 * (v0 + v1));
                let ([x0, y0, z0], [x1, y1, z1]) = bx;
                assert!(x0 <= mid.x && mid.x <= x1);
                assert!(y0 <= mid.y && mid.y <= y1);
                assert!(z0 <= mid.z && mid.z <= z1);
            }
        }
        Ok(())
    }

    #[test]
    fn m2_seam_classification_separates_multiplicity_from_creases_and_handles_c1_piecewise_d2(
    ) -> Result<(), String> {
        let ku = KnotVec::bezier_knot(3);
        let kv = KnotVec::bezier_knot(1);
        let pts = vec![
            vec![
                Vector4::new(0.0, 0.0, 0.0, 1.0),
                Vector4::new(0.0, 0.0, 5.0, 1.0),
            ],
            vec![
                Vector4::new(1.0, 2.0, 0.0, 1.0),
                Vector4::new(1.0, 2.0, 5.0, 1.0),
            ],
            vec![
                Vector4::new(2.0, 2.0, 0.0, 1.0),
                Vector4::new(2.0, 2.0, 5.0, 1.0),
            ],
            vec![
                Vector4::new(3.0, 0.0, 0.0, 1.0),
                Vector4::new(3.0, 0.0, 5.0, 1.0),
            ],
        ];
        let smooth = NurbsSurface::new(BSplineSurface::new((ku, kv), pts));
        let multi = refine_nurbs_knots(&smooth, &[0.25, 0.5, 0.5, 0.75, 0.75, 0.75], &[]);
        let carrier =
            SplineCarrier::from_net(CarrierId(4), net_from_nurbs(&multi)?, DeckRank::Rank0)
                .ok_or_else(|| "carrier 4 builds".to_string())?;
        assert_eq!(carrier.u_knots, [0.25, 0.5, 0.75]);
        assert_eq!(
            carrier.u_parametric,
            [
                ParametricContinuity::BasisCk { order: 2 },
                ParametricContinuity::BasisCk { order: 1 },
                ParametricContinuity::BasisC0,
            ]
        );
        assert_eq!(
            carrier.u_geometric,
            [
                GeometricRegularity::SmoothG1,
                GeometricRegularity::SmoothG1,
                GeometricRegularity::SmoothG1,
            ]
        );
        assert_eq!(
            carrier.u_provenance,
            [
                BoundaryProvenance::VirtualComputationalSeam,
                BoundaryProvenance::VirtualComputationalSeam,
                BoundaryProvenance::VirtualComputationalSeam,
            ]
        );

        // C1-only cubic spline where S_uu jumps cleanly from 0 to 8 at u = 0.5.
        let ku_c1_full = KnotVec::from(vec![0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0]);
        let pts_c1: Vec<Vec<Vector4>> = [
            (0.0, 0.0),
            (1.0 / 6.0, 0.0),
            (1.0 / 3.0, 0.0),
            (0.5, 0.0),
            (2.0 / 3.0, 0.0),
            (5.0 / 6.0, 1.0 / 3.0),
            (1.0, 1.0),
        ]
        .iter()
        .map(|&(x, z)| vec![Vector4::new(x, 0.0, z, 1.0), Vector4::new(x, 2.0, z, 1.0)])
        .collect();
        let surf_c1 = NurbsSurface::new(BSplineSurface::new(
            (ku_c1_full, KnotVec::bezier_knot(1)),
            pts_c1,
        ));
        let carrier_c1 =
            SplineCarrier::from_net(CarrierId(5), net_from_nurbs(&surf_c1)?, DeckRank::Rank0)
                .ok_or_else(|| "carrier 5 builds".to_string())?;
        assert_eq!(carrier_c1.u_geometric, [GeometricRegularity::SmoothG1]);
        let idx_c1 = carrier_c1
            .span_index()
            .ok_or_else(|| "carrier 5 span index".to_string())?;
        let jet_left = idx_c1
            .interval_jet(0, 0, iv_pair(0.9, 1.0), iv_pair(0.2, 0.8))
            .ok_or_else(|| "left interval jet".to_string())?;
        let jet_right = idx_c1
            .interval_jet(1, 0, iv_pair(0.0, 0.1), iv_pair(0.2, 0.8))
            .ok_or_else(|| "right interval jet".to_string())?;
        let [_, _, left_duu_z] = jet_left.duu;
        let [_, _, right_duu_z] = jet_right.duu;
        assert!(left_duu_z.contains(0.0));
        assert!(!left_duu_z.contains(8.0));
        assert!(right_duu_z.contains(8.0));

        // Genuine 45-degree C0 crease at u = 0.5 -> CreaseC0 + PhysicalBoundary.
        let ku_kink = KnotVec::from(vec![0.0, 0.0, 0.5, 1.0, 1.0]);
        let pts_kink = vec![
            vec![
                Vector4::new(0.0, 0.0, 0.0, 1.0),
                Vector4::new(0.0, 2.0, 0.0, 1.0),
            ],
            vec![
                Vector4::new(1.0, 0.0, 0.0, 1.0),
                Vector4::new(1.0, 2.0, 0.0, 1.0),
            ],
            vec![
                Vector4::new(2.0, 0.0, 1.0, 1.0),
                Vector4::new(2.0, 2.0, 1.0, 1.0),
            ],
        ];
        let kink = NurbsSurface::new(BSplineSurface::new(
            (ku_kink, KnotVec::bezier_knot(1)),
            pts_kink,
        ));
        let carrier_kink =
            SplineCarrier::from_net(CarrierId(6), net_from_nurbs(&kink)?, DeckRank::Rank0)
                .ok_or_else(|| "carrier 6 builds".to_string())?;
        assert_eq!(
            carrier_kink.u_parametric,
            vec![ParametricContinuity::BasisC0]
        );
        assert_eq!(
            carrier_kink.u_geometric,
            vec![GeometricRegularity::CreaseC0]
        );
        assert_eq!(
            carrier_kink.u_provenance,
            vec![BoundaryProvenance::PhysicalBoundary]
        );
        Ok(())
    }

    #[test]
    fn m2_case15_thin_nested_offset_shells_rejected_by_span_bvh_slab_culling() -> Result<(), String>
    {
        let make_arch = |radius: f64| -> NurbsSurface<Vector4> {
            let n_u = 12usize;
            let pts_u: Vec<Vector4> = (0..n_u)
                .map(|i| {
                    let theta = -0.7 + 1.4 * (i as f64 / (n_u - 1) as f64);
                    Vector4::new(radius * theta.sin(), 0.0, radius * theta.cos(), 1.0)
                })
                .collect();
            let ku = KnotVec::uniform_knot(3, n_u - 3);
            let curve = BSplineCurve::new(ku.clone(), pts_u);
            let ctrl: Vec<Vec<Vector4>> = curve
                .control_points()
                .iter()
                .map(|p| vec![*p, Vector4::new(p.x, 40.0, p.z, 1.0)])
                .collect();
            NurbsSurface::new(BSplineSurface::new((ku, KnotVec::bezier_knot(1)), ctrl))
        };
        let outer = make_arch(100.0);
        let inner = make_arch(99.99);
        let idx_outer = SpanIndex::from_nurbs(CarrierId(10), &outer)
            .ok_or_else(|| "outer span index".to_string())?;
        let idx_inner = SpanIndex::from_nurbs(CarrierId(11), &inner)
            .ok_or_else(|| "inner span index".to_string())?;
        assert!(!aabb_disjoint(
            &idx_outer.root_aabb(),
            &idx_inner.root_aabb()
        ));
        assert!(
            idx_outer.coupled_disjoint(&idx_inner),
            "expected disjointness on 0.01 mm offset curved shells"
        );
        let crossing = make_arch(100.0);
        let mut cross_bsp = crossing.non_rationalized().clone();
        for pt in cross_bsp.control_points_mut() {
            pt.z += 0.2 * (pt.x / 100.0);
        }
        let idx_cross = SpanIndex::from_nurbs(CarrierId(12), &NurbsSurface::new(cross_bsp))
            .ok_or_else(|| "cross span index".to_string())?;
        assert!(
            !idx_outer.coupled_disjoint(&idx_cross),
            "genuinely intersecting curved shells must never be culled as disjoint"
        );
        Ok(())
    }

    #[test]
    fn m2_bvh_nearest_uv_finds_global_optimum_on_oscillating_multispan_surface(
    ) -> Result<(), String> {
        let ku = vec![0.0, 0.0, 0.0, 0.0, 0.2, 0.4, 0.6, 0.8, 1.0, 1.0, 1.0, 1.0];
        let kv = vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0];
        let surf = make_smooth_multispan_surface(ku, kv);
        let idx = SpanIndex::from_nurbs(CarrierId(20), &surf)
            .ok_or_else(|| "span index 20".to_string())?;
        for &(u_true, v_true) in &[(0.13, 0.27), (0.51, 0.62), (0.88, 0.91)] {
            let p = surf.subs(u_true, v_true);
            let n = surf.normal(u_true, v_true);
            let query = p + n * 0.25;
            let (u_got, v_got) = idx
                .nearest_uv(query, None, 24)
                .ok_or_else(|| "nearest_uv resolves".to_string())?;
            assert!(
                (u_got - u_true).abs() < 1.0e-7 && (v_got - v_true).abs() < 1.0e-7,
                "nearest_uv mismatch: got ({u_got}, {v_got}), expected ({u_true}, {v_true})"
            );
        }
        Ok(())
    }

    #[test]
    fn m2_eval_net_and_span_patches_agree_with_nurbs_on_multispan() -> Result<(), String> {
        let ku = vec![0.0, 0.0, 0.0, 0.0, 0.3, 0.7, 1.0, 1.0, 1.0, 1.0];
        let kv = vec![0.0, 0.0, 0.0, 0.0, 0.4, 1.0, 1.0, 1.0, 1.0];
        let surf = make_smooth_multispan_surface(ku, kv);
        let net = net_from_nurbs(&surf)?;
        let carrier = SplineCarrier::from_net(CarrierId(30), net.clone(), DeckRank::Rank0)
            .ok_or_else(|| "carrier 30 builds".to_string())?;

        for &(u, v) in &[
            (0.0, 0.0),
            (0.15, 0.2),
            (0.5, 0.6),
            (0.92, 0.85),
            (1.0, 1.0),
        ] {
            let p0 = surf.subs(u, v);
            let p1 = crate::boolean::plane_overlay::eval_net(&net, u, v)
                .ok_or_else(|| format!("eval_net succeeds at ({u},{v})"))?;
            let err =
                ((p0.x - p1[0]).powi(2) + (p0.y - p1[1]).powi(2) + (p0.z - p1[2]).powi(2)).sqrt();
            assert!(err < 1.0e-11, "eval_net mismatch at ({u},{v}): {err}");
        }

        let patches = carrier
            .span_patches()
            .map_err(|err| format!("span_patches builds: {err:?}"))?;
        assert_eq!(patches.len(), 6);
        for (ur, vr, patch) in patches {
            for &(xi, eta) in &[(0.0, 0.0), (0.25, 0.75), (0.5, 0.5), (1.0, 1.0)] {
                let u = ur.0 + xi * (ur.1 - ur.0);
                let v = vr.0 + eta * (vr.1 - vr.0);
                let p0 = surf.subs(u, v);
                let p1 = patch
                    .eval(xi, eta)
                    .map_err(|err| format!("patch eval succeeds: {err:?}"))?;
                let err =
                    ((p0.x - p1[0]).powi(2) + (p0.y - p1[1]).powi(2) + (p0.z - p1[2]).powi(2))
                        .sqrt();
                assert!(err < 1.0e-10, "span patch mismatch at ({u},{v}): {err}");
            }
        }
        Ok(())
    }

    #[test]
    fn m2_multispan_five_span_boehm_extraction_matches_nurbs_and_encloses() -> Result<(), String> {
        // 5 spans along u (cubic) x 4 spans along v (cubic) with non-uniform knots and
        // non-trivial rational weights: exercises multi-insertion right-endpoint Böhm
        // extraction where interior knots have >1 span to their right.
        let ku = vec![
            0.0, 0.0, 0.0, 0.0, 0.12, 0.35, 0.61, 0.84, 1.0, 1.0, 1.0, 1.0,
        ];
        let kv = vec![0.0, 0.0, 0.0, 0.0, 0.2, 0.55, 0.78, 1.0, 1.0, 1.0, 1.0];
        let surf = make_smooth_multispan_surface(ku, kv);
        let index = SpanIndex::from_nurbs(CarrierId(31), &surf)
            .ok_or_else(|| "span index 31 builds".to_string())?;
        assert_eq!(index.spans().len(), 20);
        assert_eq!(index.u_breaks().len(), 6);
        assert_eq!(index.v_breaks().len(), 5);
        assert_eq!(index.extracted_fp_span_count(), 0);
        assert_eq!(index.extracted_interval_span_count(), 0);

        for i in 0..=20 {
            let u = i as f64 / 20.0;
            for j in 0..=16 {
                let v = j as f64 / 16.0;
                let (p, su, sv, suu, suv, svv) = index.eval_ders2(u, v);
                let ref_p = surf.subs(u, v);
                let ref_su = surf.uder(u, v);
                let ref_sv = surf.vder(u, v);
                let ref_suu = surf.uuder(u, v);
                let ref_suv = surf.uvder(u, v);
                let ref_svv = surf.vvder(u, v);
                assert!(
                    (p - ref_p).magnitude() < 1.0e-11,
                    "5x4 subs mismatch at ({u},{v})"
                );
                assert!(
                    (su - ref_su).magnitude() < 1.0e-9,
                    "5x4 uder mismatch at ({u},{v})"
                );
                assert!(
                    (sv - ref_sv).magnitude() < 1.0e-9,
                    "5x4 vder mismatch at ({u},{v})"
                );
                assert!(
                    (suu - ref_suu).magnitude() < 1.0e-7,
                    "5x4 uuder mismatch at ({u},{v})"
                );
                assert!(
                    (suv - ref_suv).magnitude() < 1.0e-7,
                    "5x4 uvder mismatch at ({u},{v})"
                );
                assert!(
                    (svv - ref_svv).magnitude() < 1.0e-7,
                    "5x4 vvder mismatch at ({u},{v})"
                );
            }
        }
        // Cross-span jet1 over interior spans [0.10, 0.65] x [0.18, 0.80]
        let jet = index
            .enclose_jet1_cross_span(iv_pair(0.10, 0.65), iv_pair(0.18, 0.80))
            .ok_or_else(|| "5x4 cross-span jet1 encloses".to_string())?;
        for &u in &[0.10, 0.25, 0.35, 0.50, 0.61, 0.65] {
            for &v in &[0.18, 0.20, 0.40, 0.55, 0.78, 0.80] {
                let p = surf.subs(u, v);
                let su = surf.uder(u, v);
                let sv = surf.vder(u, v);
                for (k, ((val_iv, du_iv), dv_iv)) in jet
                    .value
                    .iter()
                    .zip(jet.du.iter())
                    .zip(jet.dv.iter())
                    .enumerate()
                {
                    let [px, py, pz] = [p.x, p.y, p.z];
                    let [sux, suy, suz] = [su.x, su.y, su.z];
                    let [svx, svy, svz] = [sv.x, sv.y, sv.z];
                    let p_coord = [px, py, pz]
                        .get(k)
                        .copied()
                        .ok_or_else(|| "axis in bounds".to_string())?;
                    let su_coord = [sux, suy, suz]
                        .get(k)
                        .copied()
                        .ok_or_else(|| "axis in bounds".to_string())?;
                    let sv_coord = [svx, svy, svz]
                        .get(k)
                        .copied()
                        .ok_or_else(|| "axis in bounds".to_string())?;
                    assert!(val_iv.contains(p_coord));
                    assert!(du_iv.contains(su_coord));
                    assert!(dv_iv.contains(sv_coord));
                }
            }
        }
        Ok(())
    }
}
