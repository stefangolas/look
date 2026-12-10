//! Clean-room indirect geometric predicates and semi-static floating-point filters.
//!
//! Represents derived 2D (`Ssi2D`) and 3D (`Lpi3D`, `Tpi3D`) intersection points
//! in centered parameter-free homogeneous coordinates `(origin * d + l_shift, d)`
//! over exact `f64` inputs, evaluating sign predicates through a 3-stage escalation:
//!
//! 1. Semi-static IEEE-754 floating-point filter (`FVal`, zero heap allocation),
//! 2. Directed-rounding interval arithmetic (`CertifiedInterval`),
//! 3. Exponent-normalized exact Shewchuk expansion arithmetic (`Expansion`).

#![deny(clippy::unwrap_used)]

use std::cmp::Ordering;

use crate::formal::exact::{CertifiedInterval, CertifiedSign, Expansion};

// Maximum dynamic range `f64` IEEE-754 exponent windows for direct `robust` dispatch.

/// Safe difference magnitude window for direct `robust::orient2d` dispatch.
const ROBUST_O2D_MIN: f64 = 1.0e-140; // H-3: IEEE-754 f64 degree-2 underflow bound (dimensionless exponent guard)
const ROBUST_O2D_MAX: f64 = 1.0e140;
/// Safe difference magnitude window for direct `robust::orient3d` dispatch.
const ROBUST_O3D_MIN: f64 = 1.0e-90; // H-3: IEEE-754 f64 degree-3 underflow bound (dimensionless exponent guard)
const ROBUST_O3D_MAX: f64 = 1.0e90;
/// Safe difference magnitude window for direct `robust::incircle` dispatch.
const ROBUST_INC_MIN: f64 = 1.0e-65; // H-3: IEEE-754 f64 degree-4 underflow bound (dimensionless exponent guard)
const ROBUST_INC_MAX: f64 = 1.0e65;

/// Failure reason when an indirect predicate cannot decide a sign cleanly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PredicateError {
    /// One or more input indirect points has homogeneous denominator `d == 0`.
    UndefinedPoint,
    /// Input coordinates contain non-finite (`NaN` or `Inf`) values.
    OutOfEnvelope,
}

/// Exact combinatorial classification of two 2D segments `[a, b]` and `[c, d]`.
#[derive(Debug, Clone, PartialEq)]
pub enum SegmentCrossing2D {
    /// Segments do not meet.
    Disjoint,
    /// Segments cross at a unique interior or endpoint-interior point.
    Point(IndirectPoint2),
    /// Segments are collinear and overlap on a non-degenerate subsegment.
    CollinearOverlap,
    /// An input indirect point was undefined (`d == 0`) or out of envelope.
    Undefined,
}

/// Exact containment of a 2D point against a simple closed polygon ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointInPolygon {
    /// Point lies strictly inside the polygon.
    Inside,
    /// Point lies exactly on a polygon edge or vertex.
    OnBoundary,
    /// Point lies strictly outside the polygon.
    Outside,
}

// ---------------------------------------------------------------------------
// Stage 1 semi-static floating-point filter arithmetic
// ---------------------------------------------------------------------------

#[inline]
fn up_add(a: f64, b: f64) -> f64 {
    (a + b).next_up()
}

#[inline]
fn up_mul(a: f64, b: f64) -> f64 {
    (a * b).next_up()
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct FVal {
    val: f64,
    max_abs: f64,
    err: f64,
    abstain: bool,
}

impl FVal {
    const ZERO: Self = Self {
        val: 0.0,
        max_abs: 0.0,
        err: 0.0,
        abstain: false,
    };

    const ONE: Self = Self {
        val: 1.0,
        max_abs: 1.0,
        err: 0.0,
        abstain: false,
    };

    #[inline]
    fn diff_exact(a: f64, b: f64) -> Self {
        let val = a - b;
        let round_err = if val == 0.0 {
            0.0
        } else {
            up_mul(f64::EPSILON, val.abs())
        };
        let max_abs = if val == 0.0 {
            0.0
        } else {
            up_add(val.abs(), round_err)
        };
        let abstain = !a.is_finite()
            || !b.is_finite()
            || !val.is_finite()
            || !max_abs.is_finite()
            || !round_err.is_finite()
            || (val != 0.0 && !val.is_normal());
        Self {
            val,
            max_abs,
            err: round_err,
            abstain,
        }
    }

    #[inline]
    fn add(self, other: Self) -> Self {
        let val = self.val + other.val;
        let max_abs = up_add(self.max_abs, other.max_abs);
        let round_err = if val == 0.0 {
            0.0
        } else {
            up_mul(f64::EPSILON, val.abs())
        };
        let err = up_add(up_add(self.err, other.err), round_err);
        let abstain = self.abstain
            || other.abstain
            || !val.is_finite()
            || !max_abs.is_finite()
            || !err.is_finite()
            || (val != 0.0 && !val.is_normal());
        Self {
            val,
            max_abs,
            err,
            abstain,
        }
    }

    #[inline]
    fn sub(self, other: Self) -> Self {
        let val = self.val - other.val;
        let max_abs = up_add(self.max_abs, other.max_abs);
        let round_err = if val == 0.0 {
            0.0
        } else {
            up_mul(f64::EPSILON, val.abs())
        };
        let err = up_add(up_add(self.err, other.err), round_err);
        let abstain = self.abstain
            || other.abstain
            || !val.is_finite()
            || !max_abs.is_finite()
            || !err.is_finite()
            || (val != 0.0 && !val.is_normal());
        Self {
            val,
            max_abs,
            err,
            abstain,
        }
    }

    #[inline]
    fn mul(self, other: Self) -> Self {
        let val = self.val * other.val;
        let max_abs = up_mul(self.max_abs, other.max_abs);
        let t1 = up_mul(self.val.abs(), other.err);
        let t2 = up_mul(other.max_abs, self.err);
        let round_err = if val == 0.0 {
            0.0
        } else {
            up_mul(f64::EPSILON, val.abs())
        };
        let err = up_add(up_add(t1, t2), round_err);
        let underflow = (self.val != 0.0 && other.val != 0.0) && !val.is_normal();
        let abstain = self.abstain
            || other.abstain
            || !val.is_finite()
            || !max_abs.is_finite()
            || !err.is_finite()
            || underflow;
        Self {
            val,
            max_abs,
            err,
            abstain,
        }
    }

    #[inline]
    fn decide(self) -> Option<CertifiedSign> {
        if self.abstain {
            return None;
        }
        if self.val > self.err {
            Some(CertifiedSign::Positive)
        } else if self.val < -self.err {
            Some(CertifiedSign::Negative)
        } else if self.val == 0.0 && self.err == 0.0 {
            Some(CertifiedSign::Zero)
        } else {
            None
        }
    }

    #[inline]
    fn decide_nonzero(self) -> Option<CertifiedSign> {
        match self.decide() {
            Some(CertifiedSign::Positive) => Some(CertifiedSign::Positive),
            Some(CertifiedSign::Negative) => Some(CertifiedSign::Negative),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Filter2Cache {
    lx_shift: FVal,
    ly_shift: FVal,
    d: FVal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Filter3Cache {
    lx_shift: FVal,
    ly_shift: FVal,
    lz_shift: FVal,
    d: FVal,
}

/// Precomputed shifted homogeneous filter data for a 2D line-line intersection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ssi2DData {
    /// First endpoint of first line (reference origin for shifted form).
    pub p1: [f64; 2],
    /// Second endpoint of first line.
    pub p2: [f64; 2],
    /// First endpoint of second line.
    pub q1: [f64; 2],
    /// Second endpoint of second line.
    pub q2: [f64; 2],
    /// Cached Stage-1 floating-point filter estimates and bounds.
    filter: Filter2Cache,
}

/// A 2D point defined either explicitly in `f64` coordinates or implicitly
/// as an exact parameter-free geometric construction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IndirectPoint2 {
    /// Explicit `f64` point `(x, y)`.
    Explicit([f64; 2]),
    /// Intersection of line `p1-p2` and line `q1-q2`, represented implicitly
    /// in centered parameter-free homogeneous form.
    Ssi2D(Ssi2DData),
}

/// Precomputed shifted homogeneous filter data for a 3D line-plane intersection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lpi3DData {
    /// Line start point (also shifted origin).
    pub p: [f64; 3],
    /// Line end point.
    pub q: [f64; 3],
    /// First plane vertex.
    pub r: [f64; 3],
    /// Second plane vertex.
    pub s: [f64; 3],
    /// Third plane vertex.
    pub t: [f64; 3],
    /// Cached Stage-1 floating-point filter estimates and bounds.
    filter: Filter3Cache,
}

/// Precomputed shifted homogeneous filter data for a 3D three-plane intersection.
#[derive(Debug, Clone, PartialEq)]
pub struct Tpi3DData {
    /// Three planes, each defined by three `f64` vertices `[a, b, c]`.
    pub planes: [[[f64; 3]; 3]; 3],
    /// Cached Stage-1 floating-point filter estimates and bounds.
    filter: Filter3Cache,
}

/// A 3D point defined either explicitly in `f64` coordinates or implicitly
/// as an exact parameter-free geometric construction (LPI or TPI).
#[derive(Debug, Clone, PartialEq)]
pub enum IndirectPoint3 {
    /// Explicit `f64` point `(x, y, z)`.
    Explicit([f64; 3]),
    /// Line-plane intersection (`p-q` meeting plane through `r, s, t`).
    Lpi3D(Lpi3DData),
    /// Three-plane intersection (`planes[0..3]`, each defined by 3 points).
    Tpi3D(Box<Tpi3DData>),
}

// ---------------------------------------------------------------------------
// Sign helpers
// ---------------------------------------------------------------------------

#[inline]
fn mul_sign(a: CertifiedSign, b: CertifiedSign) -> CertifiedSign {
    match (a, b) {
        (CertifiedSign::Zero, _) | (_, CertifiedSign::Zero) => CertifiedSign::Zero,
        (CertifiedSign::Positive, CertifiedSign::Positive)
        | (CertifiedSign::Negative, CertifiedSign::Negative) => CertifiedSign::Positive,
        _ => CertifiedSign::Negative,
    }
}

#[inline]
fn neg_sign(s: CertifiedSign) -> CertifiedSign {
    match s {
        CertifiedSign::Positive => CertifiedSign::Negative,
        CertifiedSign::Negative => CertifiedSign::Positive,
        CertifiedSign::Zero => CertifiedSign::Zero,
    }
}

#[inline]
fn sign_of_f64(x: f64) -> CertifiedSign {
    if x > 0.0 {
        CertifiedSign::Positive
    } else if x < 0.0 {
        CertifiedSign::Negative
    } else {
        CertifiedSign::Zero
    }
}

#[inline]
fn all_finite_2(p: [f64; 2]) -> bool {
    p[0].is_finite() && p[1].is_finite()
}

#[inline]
fn all_finite_3(p: [f64; 3]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[2].is_finite()
}

// ---------------------------------------------------------------------------
// Point construction and cached filter computation
// ---------------------------------------------------------------------------

impl IndirectPoint2 {
    /// Constructs an explicit 2D point if finite.
    pub fn explicit(p: [f64; 2]) -> Option<Self> {
        all_finite_2(p).then_some(Self::Explicit(p))
    }

    /// Constructs a 2D line-line intersection point (precomputing Stage-1 filter bounds).
    /// Returns `None` if any coordinate is non-finite.
    pub fn ssi(p1: [f64; 2], p2: [f64; 2], q1: [f64; 2], q2: [f64; 2]) -> Option<Self> {
        if !(all_finite_2(p1) && all_finite_2(p2) && all_finite_2(q1) && all_finite_2(q2)) {
            return None;
        }
        let ux = FVal::diff_exact(p2[0], p1[0]);
        let uy = FVal::diff_exact(p2[1], p1[1]);
        let vx = FVal::diff_exact(q2[0], q1[0]);
        let vy = FVal::diff_exact(q2[1], q1[1]);
        let wx = FVal::diff_exact(q1[0], p1[0]);
        let wy = FVal::diff_exact(q1[1], p1[1]);

        let d = ux.mul(vy).sub(uy.mul(vx));
        let nt = wx.mul(vy).sub(wy.mul(vx));
        let lx_shift = ux.mul(nt);
        let ly_shift = uy.mul(nt);

        Some(Self::Ssi2D(Ssi2DData {
            p1,
            p2,
            q1,
            q2,
            filter: Filter2Cache {
                lx_shift,
                ly_shift,
                d,
            },
        }))
    }

    /// Exact test whether the homogeneous denominator `d != 0`.
    pub fn is_defined(&self) -> bool {
        self.denom_sign() != CertifiedSign::Zero
    }

    /// Exact sign of the denominator `d`.
    pub fn denom_sign(&self) -> CertifiedSign {
        match self {
            Self::Explicit(p) => {
                if all_finite_2(*p) {
                    CertifiedSign::Positive
                } else {
                    CertifiedSign::Zero
                }
            }
            Self::Ssi2D(data) => {
                if let Some(s) = data.filter.d.decide() {
                    return s;
                }
                if let Some(s) = ssi_denom_interval(data) {
                    return s;
                }
                ssi_denom_dyadic(data).unwrap_or(CertifiedSign::Zero)
            }
        }
    }

    /// Exact homogeneous tuple `[lx, ly, d]` as `Expansion`s.
    pub fn homogeneous_exact(&self) -> [Expansion; 3] {
        match self {
            Self::Explicit(p) => [
                Expansion::zero().grow(p[0]),
                Expansion::zero().grow(p[1]),
                Expansion::zero().grow(1.0),
            ],
            Self::Ssi2D(data) => {
                let ux = exp_diff(data.p2[0], data.p1[0]);
                let uy = exp_diff(data.p2[1], data.p1[1]);
                let vx = exp_diff(data.q2[0], data.q1[0]);
                let vy = exp_diff(data.q2[1], data.q1[1]);
                let wx = exp_diff(data.q1[0], data.p1[0]);
                let wy = exp_diff(data.q1[1], data.p1[1]);
                let d = exp_sub(&ux.mul_expansion(&vy), &uy.mul_expansion(&vx));
                let nt = exp_sub(&wx.mul_expansion(&vy), &wy.mul_expansion(&vx));
                let p1x = Expansion::zero().grow(data.p1[0]);
                let p1y = Expansion::zero().grow(data.p1[1]);
                let lx = p1x.mul_expansion(&d).merge(&ux.mul_expansion(&nt));
                let ly = p1y.mul_expansion(&d).merge(&uy.mul_expansion(&nt));
                [lx, ly, d]
            }
        }
    }

    /// Approximate `f64` coordinates (for broadphase / display ONLY; never for decisions).
    pub fn approx(&self) -> Option<[f64; 2]> {
        match self {
            Self::Explicit(p) => all_finite_2(*p).then_some(*p),
            Self::Ssi2D(data) => {
                let d_sign = self.denom_sign();
                if d_sign == CertifiedSign::Zero {
                    return None;
                }
                if !data.filter.d.abstain && data.filter.d.val.abs() > data.filter.d.err {
                    let inv = 1.0 / data.filter.d.val;
                    let x = data.p1[0] + data.filter.lx_shift.val * inv;
                    let y = data.p1[1] + data.filter.ly_shift.val * inv;
                    if x.is_finite() && y.is_finite() {
                        return Some([x, y]);
                    }
                }
                let (l_shift, d) = ssi_normalized_exact(data).ok()?;
                let d_iv = CertifiedInterval::from_expansion(&d);
                let d_mid = 0.5 * (d_iv.lo + d_iv.hi);
                if d_mid == 0.0 || !d_mid.is_finite() {
                    return None;
                }
                let lx_iv = CertifiedInterval::from_expansion(&l_shift[0]);
                let ly_iv = CertifiedInterval::from_expansion(&l_shift[1]);
                let x = data.p1[0] + 0.5 * (lx_iv.lo + lx_iv.hi) / d_mid;
                let y = data.p1[1] + 0.5 * (ly_iv.lo + ly_iv.hi) / d_mid;
                (x.is_finite() && y.is_finite()).then_some([x, y])
            }
        }
    }

    #[inline]
    fn origin(&self) -> [f64; 2] {
        match self {
            Self::Explicit(p) => *p,
            Self::Ssi2D(data) => data.p1,
        }
    }

    #[inline]
    fn filter_shift_and_d(&self) -> ([FVal; 2], FVal, bool) {
        match self {
            Self::Explicit(_) => ([FVal::ZERO, FVal::ZERO], FVal::ONE, true),
            Self::Ssi2D(data) => (
                [data.filter.lx_shift, data.filter.ly_shift],
                data.filter.d,
                false,
            ),
        }
    }
}

impl IndirectPoint3 {
    /// Constructs an explicit 3D point if finite.
    pub fn explicit(p: [f64; 3]) -> Option<Self> {
        all_finite_3(p).then_some(Self::Explicit(p))
    }

    /// Constructs a 3D line-plane intersection point (`None` if non-finite).
    pub fn lpi(p: [f64; 3], q: [f64; 3], r: [f64; 3], s: [f64; 3], t: [f64; 3]) -> Option<Self> {
        if !(all_finite_3(p)
            && all_finite_3(q)
            && all_finite_3(r)
            && all_finite_3(s)
            && all_finite_3(t))
        {
            return None;
        }
        let u = fvec3_diff(q, p);
        let e1 = fvec3_diff(s, r);
        let e2 = fvec3_diff(t, r);
        let w = fvec3_diff(r, p);
        let n = fvec3_cross(e1, e2);
        let d = fvec3_dot(u, n);
        let k = fvec3_dot(w, n);
        Some(Self::Lpi3D(Lpi3DData {
            p,
            q,
            r,
            s,
            t,
            filter: Filter3Cache {
                lx_shift: u[0].mul(k),
                ly_shift: u[1].mul(k),
                lz_shift: u[2].mul(k),
                d,
            },
        }))
    }

    /// Constructs a 3D three-plane intersection point (`None` if non-finite).
    pub fn tpi(planes: [[[f64; 3]; 3]; 3]) -> Option<Self> {
        for plane in &planes {
            for pt in plane {
                if !all_finite_3(*pt) {
                    return None;
                }
            }
        }
        let n0 = fvec3_cross(
            fvec3_diff(planes[0][1], planes[0][0]),
            fvec3_diff(planes[0][2], planes[0][0]),
        );
        let n1 = fvec3_cross(
            fvec3_diff(planes[1][1], planes[1][0]),
            fvec3_diff(planes[1][2], planes[1][0]),
        );
        let n2 = fvec3_cross(
            fvec3_diff(planes[2][1], planes[2][0]),
            fvec3_diff(planes[2][2], planes[2][0]),
        );
        let o1_tilde = fvec3_dot(n1, fvec3_diff(planes[1][0], planes[0][0]));
        let o2_tilde = fvec3_dot(n2, fvec3_diff(planes[2][0], planes[0][0]));
        let m1 = fvec3_cross(n2, n0);
        let m2 = fvec3_cross(n0, n1);
        let d = fvec3_dot(n0, fvec3_cross(n1, n2));
        let lx_shift = o1_tilde.mul(m1[0]).add(o2_tilde.mul(m2[0]));
        let ly_shift = o1_tilde.mul(m1[1]).add(o2_tilde.mul(m2[1]));
        let lz_shift = o1_tilde.mul(m1[2]).add(o2_tilde.mul(m2[2]));
        Some(Self::Tpi3D(Box::new(Tpi3DData {
            planes,
            filter: Filter3Cache {
                lx_shift,
                ly_shift,
                lz_shift,
                d,
            },
        })))
    }

    /// Exact test whether the homogeneous denominator `d != 0`.
    pub fn is_defined(&self) -> bool {
        self.denom_sign() != CertifiedSign::Zero
    }

    /// Exact sign of the denominator `d`.
    pub fn denom_sign(&self) -> CertifiedSign {
        match self {
            Self::Explicit(p) => {
                if all_finite_3(*p) {
                    CertifiedSign::Positive
                } else {
                    CertifiedSign::Zero
                }
            }
            Self::Lpi3D(data) => {
                if let Some(s) = data.filter.d.decide() {
                    return s;
                }
                if let Some(s) = lpi_denom_interval(data) {
                    return s;
                }
                lpi_denom_dyadic(data).unwrap_or(CertifiedSign::Zero)
            }
            Self::Tpi3D(data) => {
                if let Some(s) = data.filter.d.decide() {
                    return s;
                }
                if let Some(s) = tpi_denom_interval(data) {
                    return s;
                }
                tpi_denom_dyadic(data).unwrap_or(CertifiedSign::Zero)
            }
        }
    }

    /// Exact homogeneous tuple `[lx, ly, lz, d]` as `Expansion`s.
    pub fn homogeneous_exact(&self) -> [Expansion; 4] {
        match self {
            Self::Explicit(p) => [
                Expansion::zero().grow(p[0]),
                Expansion::zero().grow(p[1]),
                Expansion::zero().grow(p[2]),
                Expansion::zero().grow(1.0),
            ],
            Self::Lpi3D(data) => {
                let u = evec3_diff(data.q, data.p);
                let e1 = evec3_diff(data.s, data.r);
                let e2 = evec3_diff(data.t, data.r);
                let w = evec3_diff(data.r, data.p);
                let n = evec3_cross(&e1, &e2);
                let d = evec3_dot(&u, &n);
                let k = evec3_dot(&w, &n);
                let ox = Expansion::zero().grow(data.p[0]);
                let oy = Expansion::zero().grow(data.p[1]);
                let oz = Expansion::zero().grow(data.p[2]);
                [
                    ox.mul_expansion(&d).merge(&u[0].mul_expansion(&k)),
                    oy.mul_expansion(&d).merge(&u[1].mul_expansion(&k)),
                    oz.mul_expansion(&d).merge(&u[2].mul_expansion(&k)),
                    d,
                ]
            }
            Self::Tpi3D(data) => {
                let p = &data.planes;
                let n0 = evec3_cross(&evec3_diff(p[0][1], p[0][0]), &evec3_diff(p[0][2], p[0][0]));
                let n1 = evec3_cross(&evec3_diff(p[1][1], p[1][0]), &evec3_diff(p[1][2], p[1][0]));
                let n2 = evec3_cross(&evec3_diff(p[2][1], p[2][0]), &evec3_diff(p[2][2], p[2][0]));
                let o1 = evec3_dot(&n1, &evec3_diff(p[1][0], p[0][0]));
                let o2 = evec3_dot(&n2, &evec3_diff(p[2][0], p[0][0]));
                let m1 = evec3_cross(&n2, &n0);
                let m2 = evec3_cross(&n0, &n1);
                let d = evec3_dot(&n0, &evec3_cross(&n1, &n2));
                let l_shift = [
                    o1.mul_expansion(&m1[0]).merge(&o2.mul_expansion(&m2[0])),
                    o1.mul_expansion(&m1[1]).merge(&o2.mul_expansion(&m2[1])),
                    o1.mul_expansion(&m1[2]).merge(&o2.mul_expansion(&m2[2])),
                ];
                let a0 = p[0][0];
                [
                    Expansion::zero()
                        .grow(a0[0])
                        .mul_expansion(&d)
                        .merge(&l_shift[0]),
                    Expansion::zero()
                        .grow(a0[1])
                        .mul_expansion(&d)
                        .merge(&l_shift[1]),
                    Expansion::zero()
                        .grow(a0[2])
                        .mul_expansion(&d)
                        .merge(&l_shift[2]),
                    d,
                ]
            }
        }
    }

    /// Approximate `f64` coordinates (for broadphase / display ONLY; never for decisions).
    pub fn approx(&self) -> Option<[f64; 3]> {
        match self {
            Self::Explicit(p) => all_finite_3(*p).then_some(*p),
            Self::Lpi3D(data) => {
                if self.denom_sign() == CertifiedSign::Zero {
                    return None;
                }
                if !data.filter.d.abstain && data.filter.d.val.abs() > data.filter.d.err {
                    let inv = 1.0 / data.filter.d.val;
                    let x = data.p[0] + data.filter.lx_shift.val * inv;
                    let y = data.p[1] + data.filter.ly_shift.val * inv;
                    let z = data.p[2] + data.filter.lz_shift.val * inv;
                    if x.is_finite() && y.is_finite() && z.is_finite() {
                        return Some([x, y, z]);
                    }
                }
                let (l_shift, d) = lpi_normalized_exact(data).ok()?;
                let d_iv = CertifiedInterval::from_expansion(&d);
                let d_mid = 0.5 * (d_iv.lo + d_iv.hi);
                if d_mid == 0.0 || !d_mid.is_finite() {
                    return None;
                }
                let mut out = [0.0; 3];
                for axis in 0..3 {
                    let iv = CertifiedInterval::from_expansion(&l_shift[axis]);
                    out[axis] = data.p[axis] + 0.5 * (iv.lo + iv.hi) / d_mid;
                    if !out[axis].is_finite() {
                        return None;
                    }
                }
                Some(out)
            }
            Self::Tpi3D(data) => {
                if self.denom_sign() == CertifiedSign::Zero {
                    return None;
                }
                if !data.filter.d.abstain && data.filter.d.val.abs() > data.filter.d.err {
                    let inv = 1.0 / data.filter.d.val;
                    let a0 = data.planes[0][0];
                    let x = a0[0] + data.filter.lx_shift.val * inv;
                    let y = a0[1] + data.filter.ly_shift.val * inv;
                    let z = a0[2] + data.filter.lz_shift.val * inv;
                    if x.is_finite() && y.is_finite() && z.is_finite() {
                        return Some([x, y, z]);
                    }
                }
                let (l_shift, d) = tpi_normalized_exact(data).ok()?;
                let d_iv = CertifiedInterval::from_expansion(&d);
                let d_mid = 0.5 * (d_iv.lo + d_iv.hi);
                if d_mid == 0.0 || !d_mid.is_finite() {
                    return None;
                }
                let a0 = data.planes[0][0];
                let mut out = [0.0; 3];
                for axis in 0..3 {
                    let iv = CertifiedInterval::from_expansion(&l_shift[axis]);
                    out[axis] = a0[axis] + 0.5 * (iv.lo + iv.hi) / d_mid;
                    if !out[axis].is_finite() {
                        return None;
                    }
                }
                Some(out)
            }
        }
    }

    #[inline]
    fn origin(&self) -> [f64; 3] {
        match self {
            Self::Explicit(p) => *p,
            Self::Lpi3D(data) => data.p,
            Self::Tpi3D(data) => data.planes[0][0],
        }
    }

    #[inline]
    fn degree_rank(&self) -> u8 {
        match self {
            Self::Explicit(_) => 0,
            Self::Lpi3D(_) => 1,
            Self::Tpi3D(_) => 2,
        }
    }

    #[inline]
    fn filter_shift_and_d(&self) -> ([FVal; 3], FVal, bool) {
        match self {
            Self::Explicit(_) => ([FVal::ZERO, FVal::ZERO, FVal::ZERO], FVal::ONE, true),
            Self::Lpi3D(data) => (
                [
                    data.filter.lx_shift,
                    data.filter.ly_shift,
                    data.filter.lz_shift,
                ],
                data.filter.d,
                false,
            ),
            Self::Tpi3D(data) => (
                [
                    data.filter.lx_shift,
                    data.filter.ly_shift,
                    data.filter.lz_shift,
                ],
                data.filter.d,
                false,
            ),
        }
    }
}

// ---------------------------------------------------------------------------
// Vector helpers for Filter (Stage 1), Interval (Stage 2), Expansion (Stage 3)
// ---------------------------------------------------------------------------

#[inline]
fn fvec3_diff(a: [f64; 3], b: [f64; 3]) -> [FVal; 3] {
    [
        FVal::diff_exact(a[0], b[0]),
        FVal::diff_exact(a[1], b[1]),
        FVal::diff_exact(a[2], b[2]),
    ]
}

#[inline]
fn fvec3_cross(u: [FVal; 3], v: [FVal; 3]) -> [FVal; 3] {
    [
        u[1].mul(v[2]).sub(u[2].mul(v[1])),
        u[2].mul(v[0]).sub(u[0].mul(v[2])),
        u[0].mul(v[1]).sub(u[1].mul(v[0])),
    ]
}

#[inline]
fn fvec3_dot(u: [FVal; 3], v: [FVal; 3]) -> FVal {
    u[0].mul(v[0]).add(u[1].mul(v[1])).add(u[2].mul(v[2]))
}

#[inline]
fn shifted_diff_fval_2(a: &IndirectPoint2, b: &IndirectPoint2) -> [FVal; 2] {
    let oa = a.origin();
    let ob = b.origin();
    let (sa, da, a_exp) = a.filter_shift_and_d();
    let (sb, db, b_exp) = b.filter_shift_and_d();
    let do0 = FVal::diff_exact(oa[0], ob[0]);
    let do1 = FVal::diff_exact(oa[1], ob[1]);
    if a_exp && b_exp {
        [do0, do1]
    } else if b_exp {
        [do0.mul(da).add(sa[0]), do1.mul(da).add(sa[1])]
    } else if a_exp {
        [do0.mul(db).sub(sb[0]), do1.mul(db).sub(sb[1])]
    } else {
        let dd = da.mul(db);
        [
            do0.mul(dd).add(sa[0].mul(db).sub(sb[0].mul(da))),
            do1.mul(dd).add(sa[1].mul(db).sub(sb[1].mul(da))),
        ]
    }
}

#[inline]
fn shifted_diff_fval_3(a: &IndirectPoint3, b: &IndirectPoint3) -> [FVal; 3] {
    let oa = a.origin();
    let ob = b.origin();
    let (sa, da, a_exp) = a.filter_shift_and_d();
    let (sb, db, b_exp) = b.filter_shift_and_d();
    let do0 = FVal::diff_exact(oa[0], ob[0]);
    let do1 = FVal::diff_exact(oa[1], ob[1]);
    let do2 = FVal::diff_exact(oa[2], ob[2]);
    if a_exp && b_exp {
        [do0, do1, do2]
    } else if b_exp {
        [
            do0.mul(da).add(sa[0]),
            do1.mul(da).add(sa[1]),
            do2.mul(da).add(sa[2]),
        ]
    } else if a_exp {
        [
            do0.mul(db).sub(sb[0]),
            do1.mul(db).sub(sb[1]),
            do2.mul(db).sub(sb[2]),
        ]
    } else {
        let dd = da.mul(db);
        [
            do0.mul(dd).add(sa[0].mul(db).sub(sb[0].mul(da))),
            do1.mul(dd).add(sa[1].mul(db).sub(sb[1].mul(da))),
            do2.mul(dd).add(sa[2].mul(db).sub(sb[2].mul(da))),
        ]
    }
}

// --- Stage 2: CertifiedInterval helpers ---

#[inline]
fn iv_diff(a: f64, b: f64) -> CertifiedInterval {
    CertifiedInterval::point(a).sub(&CertifiedInterval::point(b))
}

#[inline]
fn iv_vec3_diff(a: [f64; 3], b: [f64; 3]) -> [CertifiedInterval; 3] {
    [
        iv_diff(a[0], b[0]),
        iv_diff(a[1], b[1]),
        iv_diff(a[2], b[2]),
    ]
}

#[inline]
fn iv_vec3_cross(u: &[CertifiedInterval; 3], v: &[CertifiedInterval; 3]) -> [CertifiedInterval; 3] {
    [
        u[1].mul(&v[2]).sub(&u[2].mul(&v[1])),
        u[2].mul(&v[0]).sub(&u[0].mul(&v[2])),
        u[0].mul(&v[1]).sub(&u[1].mul(&v[0])),
    ]
}

#[inline]
fn iv_vec3_dot(u: &[CertifiedInterval; 3], v: &[CertifiedInterval; 3]) -> CertifiedInterval {
    u[0].mul(&v[0]).add(&u[1].mul(&v[1])).add(&u[2].mul(&v[2]))
}

#[inline]
fn iv_decide(iv: CertifiedInterval) -> Option<CertifiedSign> {
    if !iv.is_finite() {
        return None;
    }
    if iv.lo > 0.0 {
        Some(CertifiedSign::Positive)
    } else if iv.hi < 0.0 {
        Some(CertifiedSign::Negative)
    } else if iv.lo == 0.0 && iv.hi == 0.0 {
        Some(CertifiedSign::Zero)
    } else {
        None
    }
}

#[inline]
fn iv_decide_nonzero(iv: CertifiedInterval) -> Option<CertifiedSign> {
    match iv_decide(iv) {
        Some(CertifiedSign::Positive) => Some(CertifiedSign::Positive),
        Some(CertifiedSign::Negative) => Some(CertifiedSign::Negative),
        _ => None,
    }
}

fn ssi_interval(data: &Ssi2DData) -> ([CertifiedInterval; 2], CertifiedInterval) {
    let ux = iv_diff(data.p2[0], data.p1[0]);
    let uy = iv_diff(data.p2[1], data.p1[1]);
    let vx = iv_diff(data.q2[0], data.q1[0]);
    let vy = iv_diff(data.q2[1], data.q1[1]);
    let wx = iv_diff(data.q1[0], data.p1[0]);
    let wy = iv_diff(data.q1[1], data.p1[1]);
    let d = ux.mul(&vy).sub(&uy.mul(&vx));
    let nt = wx.mul(&vy).sub(&wy.mul(&vx));
    ([ux.mul(&nt), uy.mul(&nt)], d)
}

fn ssi_denom_interval(data: &Ssi2DData) -> Option<CertifiedSign> {
    let (_, d) = ssi_interval(data);
    iv_decide(d)
}

fn lpi_interval(data: &Lpi3DData) -> ([CertifiedInterval; 3], CertifiedInterval) {
    let u = iv_vec3_diff(data.q, data.p);
    let e1 = iv_vec3_diff(data.s, data.r);
    let e2 = iv_vec3_diff(data.t, data.r);
    let w = iv_vec3_diff(data.r, data.p);
    let n = iv_vec3_cross(&e1, &e2);
    let d = iv_vec3_dot(&u, &n);
    let k = iv_vec3_dot(&w, &n);
    ([u[0].mul(&k), u[1].mul(&k), u[2].mul(&k)], d)
}

fn lpi_denom_interval(data: &Lpi3DData) -> Option<CertifiedSign> {
    let (_, d) = lpi_interval(data);
    iv_decide(d)
}

fn tpi_interval(data: &Tpi3DData) -> ([CertifiedInterval; 3], CertifiedInterval) {
    let p = &data.planes;
    let n0 = iv_vec3_cross(
        &iv_vec3_diff(p[0][1], p[0][0]),
        &iv_vec3_diff(p[0][2], p[0][0]),
    );
    let n1 = iv_vec3_cross(
        &iv_vec3_diff(p[1][1], p[1][0]),
        &iv_vec3_diff(p[1][2], p[1][0]),
    );
    let n2 = iv_vec3_cross(
        &iv_vec3_diff(p[2][1], p[2][0]),
        &iv_vec3_diff(p[2][2], p[2][0]),
    );
    let o1 = iv_vec3_dot(&n1, &iv_vec3_diff(p[1][0], p[0][0]));
    let o2 = iv_vec3_dot(&n2, &iv_vec3_diff(p[2][0], p[0][0]));
    let m1 = iv_vec3_cross(&n2, &n0);
    let m2 = iv_vec3_cross(&n0, &n1);
    let d = iv_vec3_dot(&n0, &iv_vec3_cross(&n1, &n2));
    let lx = o1.mul(&m1[0]).add(&o2.mul(&m2[0]));
    let ly = o1.mul(&m1[1]).add(&o2.mul(&m2[1]));
    let lz = o1.mul(&m1[2]).add(&o2.mul(&m2[2]));
    ([lx, ly, lz], d)
}

fn tpi_denom_interval(data: &Tpi3DData) -> Option<CertifiedSign> {
    let (_, d) = tpi_interval(data);
    iv_decide(d)
}

fn pt2_interval(pt: &IndirectPoint2) -> ([CertifiedInterval; 2], CertifiedInterval, bool) {
    match pt {
        IndirectPoint2::Explicit(_) => (
            [CertifiedInterval::point(0.0), CertifiedInterval::point(0.0)],
            CertifiedInterval::point(1.0),
            true,
        ),
        IndirectPoint2::Ssi2D(data) => {
            let (s, d) = ssi_interval(data);
            (s, d, false)
        }
    }
}

fn pt3_interval(pt: &IndirectPoint3) -> ([CertifiedInterval; 3], CertifiedInterval, bool) {
    match pt {
        IndirectPoint3::Explicit(_) => (
            [
                CertifiedInterval::point(0.0),
                CertifiedInterval::point(0.0),
                CertifiedInterval::point(0.0),
            ],
            CertifiedInterval::point(1.0),
            true,
        ),
        IndirectPoint3::Lpi3D(data) => {
            let (s, d) = lpi_interval(data);
            (s, d, false)
        }
        IndirectPoint3::Tpi3D(data) => {
            let (s, d) = tpi_interval(data);
            (s, d, false)
        }
    }
}

fn shifted_diff_iv_2(
    a: &IndirectPoint2,
    b: &IndirectPoint2,
    sa: &[CertifiedInterval; 2],
    da: &CertifiedInterval,
    a_exp: bool,
    sb: &[CertifiedInterval; 2],
    db: &CertifiedInterval,
    b_exp: bool,
) -> [CertifiedInterval; 2] {
    let oa = a.origin();
    let ob = b.origin();
    let do0 = iv_diff(oa[0], ob[0]);
    let do1 = iv_diff(oa[1], ob[1]);
    if a_exp && b_exp {
        [do0, do1]
    } else if b_exp {
        [do0.mul(da).add(&sa[0]), do1.mul(da).add(&sa[1])]
    } else if a_exp {
        [do0.mul(db).sub(&sb[0]), do1.mul(db).sub(&sb[1])]
    } else {
        let dd = da.mul(db);
        [
            do0.mul(&dd).add(&sa[0].mul(db).sub(&sb[0].mul(da))),
            do1.mul(&dd).add(&sa[1].mul(db).sub(&sb[1].mul(da))),
        ]
    }
}

fn shifted_diff_iv_3(
    a: &IndirectPoint3,
    b: &IndirectPoint3,
    sa: &[CertifiedInterval; 3],
    da: &CertifiedInterval,
    a_exp: bool,
    sb: &[CertifiedInterval; 3],
    db: &CertifiedInterval,
    b_exp: bool,
) -> [CertifiedInterval; 3] {
    let oa = a.origin();
    let ob = b.origin();
    let do0 = iv_diff(oa[0], ob[0]);
    let do1 = iv_diff(oa[1], ob[1]);
    let do2 = iv_diff(oa[2], ob[2]);
    if a_exp && b_exp {
        [do0, do1, do2]
    } else if b_exp {
        [
            do0.mul(da).add(&sa[0]),
            do1.mul(da).add(&sa[1]),
            do2.mul(da).add(&sa[2]),
        ]
    } else if a_exp {
        [
            do0.mul(db).sub(&sb[0]),
            do1.mul(db).sub(&sb[1]),
            do2.mul(db).sub(&sb[2]),
        ]
    } else {
        let dd = da.mul(db);
        [
            do0.mul(&dd).add(&sa[0].mul(db).sub(&sb[0].mul(da))),
            do1.mul(&dd).add(&sa[1].mul(db).sub(&sb[1].mul(da))),
            do2.mul(&dd).add(&sa[2].mul(db).sub(&sb[2].mul(da))),
        ]
    }
}

// --- Stage 3: Exact arbitrary-exponent Dyadic arithmetic & Expansion helpers ---

#[derive(Debug, Clone, PartialEq, Eq)]
struct Dyadic {
    neg: bool,
    exp: i64,
    mag: Vec<u64>,
}

impl Dyadic {
    #[inline]
    fn zero() -> Self {
        Self {
            neg: false,
            exp: 0,
            mag: Vec::new(),
        }
    }

    #[inline]
    fn one() -> Self {
        Self {
            neg: false,
            exp: 0,
            mag: vec![1],
        }
    }

    #[inline]
    fn from_f64(x: f64) -> Result<Self, PredicateError> {
        if !x.is_finite() {
            return Err(PredicateError::OutOfEnvelope);
        }
        if x == 0.0 {
            return Ok(Self::zero());
        }
        let bits = x.to_bits();
        let neg = (bits >> 63) != 0;
        let biased = ((bits >> 52) & 0x7ff) as i64;
        let frac = bits & ((1u64 << 52) - 1);
        let (mant, exp) = if biased == 0 {
            (frac, 1 - 1023 - 52)
        } else {
            ((1u64 << 52) | frac, biased - 1023 - 52)
        };
        let tz = mant.trailing_zeros() as i64;
        Ok(Self {
            neg,
            exp: exp + tz,
            mag: vec![mant >> tz],
        })
    }

    #[inline]
    fn diff_f64(a: f64, b: f64) -> Result<Self, PredicateError> {
        Ok(Self::from_f64(a)?.sub(&Self::from_f64(b)?))
    }

    fn normalize(&mut self) {
        while self.mag.last() == Some(&0) {
            self.mag.pop();
        }
        if self.mag.is_empty() {
            self.neg = false;
            self.exp = 0;
            return;
        }
        let zero_words = self.mag.iter().take_while(|&&w| w == 0).count();
        if zero_words > 0 {
            self.mag.drain(0..zero_words);
            self.exp += (zero_words as i64) * 64;
        }
        let tz = self.mag[0].trailing_zeros();
        if tz > 0 {
            let r = 64 - tz;
            let len = self.mag.len();
            for i in 0..len {
                let hi = if i + 1 < len { self.mag[i + 1] << r } else { 0 };
                self.mag[i] = (self.mag[i] >> tz) | hi;
            }
            if self.mag.last() == Some(&0) {
                self.mag.pop();
            }
            self.exp += tz as i64;
        }
    }

    #[inline]
    fn sign(&self) -> CertifiedSign {
        if self.mag.is_empty() {
            CertifiedSign::Zero
        } else if self.neg {
            CertifiedSign::Negative
        } else {
            CertifiedSign::Positive
        }
    }

    #[inline]
    fn is_zero(&self) -> bool {
        self.mag.is_empty()
    }

    fn cmp_limbs(a: &[u64], b: &[u64]) -> Ordering {
        a.len().cmp(&b.len()).then_with(|| {
            for i in (0..a.len()).rev() {
                let ord = a[i].cmp(&b[i]);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            Ordering::Equal
        })
    }

    fn add_limbs(a: &[u64], b: &[u64]) -> Vec<u64> {
        let n = a.len().max(b.len());
        let mut out = Vec::with_capacity(n + 1);
        let mut carry: u128 = 0;
        for i in 0..n {
            let av = a.get(i).copied().unwrap_or(0) as u128;
            let bv = b.get(i).copied().unwrap_or(0) as u128;
            let s = av + bv + carry;
            out.push(s as u64);
            carry = s >> 64;
        }
        if carry != 0 {
            out.push(carry as u64);
        }
        out
    }

    fn sub_limbs(hi: &[u64], lo: &[u64]) -> Vec<u64> {
        let mut out = Vec::with_capacity(hi.len());
        let mut borrow: i128 = 0;
        for i in 0..hi.len() {
            let hv = hi[i] as i128;
            let lv = lo.get(i).copied().unwrap_or(0) as i128;
            let mut diff = hv - lv - borrow;
            if diff < 0 {
                diff += 1i128 << 64;
                borrow = 1;
            } else {
                borrow = 0;
            }
            out.push(diff as u64);
        }
        out
    }

    fn shifted_limbs(&self, min_exp: i64) -> Vec<u64> {
        let shift = (self.exp - min_exp) as usize;
        let words = shift / 64;
        let bits = (shift % 64) as u32;
        if bits == 0 {
            let mut out = Vec::with_capacity(words + self.mag.len());
            out.resize(words, 0);
            out.extend_from_slice(&self.mag);
            out
        } else {
            let mut out = vec![0u64; words + self.mag.len() + 1];
            let mut carry = 0u64;
            for (i, &w) in self.mag.iter().enumerate() {
                out[words + i] = (w << bits) | carry;
                carry = w >> (64 - bits);
            }
            out[words + self.mag.len()] = carry;
            if out.last() == Some(&0) {
                out.pop();
            }
            out
        }
    }

    fn add(&self, other: &Self) -> Self {
        if self.mag.is_empty() {
            return other.clone();
        }
        if other.mag.is_empty() {
            return self.clone();
        }
        let min_exp = self.exp.min(other.exp);
        let a = self.shifted_limbs(min_exp);
        let b = other.shifted_limbs(min_exp);
        let (neg, mag) = if self.neg == other.neg {
            (self.neg, Self::add_limbs(&a, &b))
        } else {
            match Self::cmp_limbs(&a, &b) {
                Ordering::Greater => (self.neg, Self::sub_limbs(&a, &b)),
                Ordering::Less => (other.neg, Self::sub_limbs(&b, &a)),
                Ordering::Equal => return Self::zero(),
            }
        };
        let mut out = Self {
            neg,
            exp: min_exp,
            mag,
        };
        out.normalize();
        out
    }

    fn sub(&self, other: &Self) -> Self {
        if other.mag.is_empty() {
            return self.clone();
        }
        let flipped = Self {
            neg: !other.neg,
            exp: other.exp,
            mag: other.mag.clone(),
        };
        self.add(&flipped)
    }

    fn mul(&self, other: &Self) -> Self {
        if self.mag.is_empty() || other.mag.is_empty() {
            return Self::zero();
        }
        let mut prod = vec![0u64; self.mag.len() + other.mag.len()];
        for i in 0..self.mag.len() {
            let av = self.mag[i] as u128;
            let mut carry: u128 = 0;
            for j in 0..other.mag.len() {
                let cur = prod[i + j] as u128 + av * (other.mag[j] as u128) + carry;
                prod[i + j] = cur as u64;
                carry = cur >> 64;
            }
            prod[i + other.mag.len()] = carry as u64;
        }
        let mut out = Self {
            neg: self.neg ^ other.neg,
            exp: self.exp + other.exp,
            mag: prod,
        };
        out.normalize();
        out
    }
}

#[inline]
fn dvec3_diff(a: [f64; 3], b: [f64; 3]) -> Result<[Dyadic; 3], PredicateError> {
    Ok([
        Dyadic::diff_f64(a[0], b[0])?,
        Dyadic::diff_f64(a[1], b[1])?,
        Dyadic::diff_f64(a[2], b[2])?,
    ])
}

#[inline]
fn dvec3_cross(u: &[Dyadic; 3], v: &[Dyadic; 3]) -> [Dyadic; 3] {
    [
        u[1].mul(&v[2]).sub(&u[2].mul(&v[1])),
        u[2].mul(&v[0]).sub(&u[0].mul(&v[2])),
        u[0].mul(&v[1]).sub(&u[1].mul(&v[0])),
    ]
}

#[inline]
fn dvec3_dot(u: &[Dyadic; 3], v: &[Dyadic; 3]) -> Dyadic {
    u[0].mul(&v[0]).add(&u[1].mul(&v[1])).add(&u[2].mul(&v[2]))
}

fn ssi_dyadic(data: &Ssi2DData) -> Result<([Dyadic; 2], Dyadic), PredicateError> {
    let ux = Dyadic::diff_f64(data.p2[0], data.p1[0])?;
    let uy = Dyadic::diff_f64(data.p2[1], data.p1[1])?;
    let vx = Dyadic::diff_f64(data.q2[0], data.q1[0])?;
    let vy = Dyadic::diff_f64(data.q2[1], data.q1[1])?;
    let wx = Dyadic::diff_f64(data.q1[0], data.p1[0])?;
    let wy = Dyadic::diff_f64(data.q1[1], data.p1[1])?;
    let d = ux.mul(&vy).sub(&uy.mul(&vx));
    let nt = wx.mul(&vy).sub(&wy.mul(&vx));
    Ok(([ux.mul(&nt), uy.mul(&nt)], d))
}

fn lpi_dyadic(data: &Lpi3DData) -> Result<([Dyadic; 3], Dyadic), PredicateError> {
    let u = dvec3_diff(data.q, data.p)?;
    let e1 = dvec3_diff(data.s, data.r)?;
    let e2 = dvec3_diff(data.t, data.r)?;
    let w = dvec3_diff(data.r, data.p)?;
    let n = dvec3_cross(&e1, &e2);
    let d = dvec3_dot(&u, &n);
    let k = dvec3_dot(&w, &n);
    Ok(([u[0].mul(&k), u[1].mul(&k), u[2].mul(&k)], d))
}

fn tpi_dyadic(data: &Tpi3DData) -> Result<([Dyadic; 3], Dyadic), PredicateError> {
    let p = &data.planes;
    let n0 = dvec3_cross(
        &dvec3_diff(p[0][1], p[0][0])?,
        &dvec3_diff(p[0][2], p[0][0])?,
    );
    let n1 = dvec3_cross(
        &dvec3_diff(p[1][1], p[1][0])?,
        &dvec3_diff(p[1][2], p[1][0])?,
    );
    let n2 = dvec3_cross(
        &dvec3_diff(p[2][1], p[2][0])?,
        &dvec3_diff(p[2][2], p[2][0])?,
    );
    let o1 = dvec3_dot(&n1, &dvec3_diff(p[1][0], p[0][0])?);
    let o2 = dvec3_dot(&n2, &dvec3_diff(p[2][0], p[0][0])?);
    let m1 = dvec3_cross(&n2, &n0);
    let m2 = dvec3_cross(&n0, &n1);
    let d = dvec3_dot(&n0, &dvec3_cross(&n1, &n2));
    let lx = o1.mul(&m1[0]).add(&o2.mul(&m2[0]));
    let ly = o1.mul(&m1[1]).add(&o2.mul(&m2[1]));
    let lz = o1.mul(&m1[2]).add(&o2.mul(&m2[2]));
    Ok(([lx, ly, lz], d))
}

fn ssi_denom_dyadic(data: &Ssi2DData) -> Result<CertifiedSign, PredicateError> {
    let (_, d) = ssi_dyadic(data)?;
    Ok(d.sign())
}

fn lpi_denom_dyadic(data: &Lpi3DData) -> Result<CertifiedSign, PredicateError> {
    let (_, d) = lpi_dyadic(data)?;
    Ok(d.sign())
}

fn tpi_denom_dyadic(data: &Tpi3DData) -> Result<CertifiedSign, PredicateError> {
    let (_, d) = tpi_dyadic(data)?;
    Ok(d.sign())
}

fn pt2_dyadic(pt: &IndirectPoint2) -> Result<([Dyadic; 2], Dyadic, bool), PredicateError> {
    match pt {
        IndirectPoint2::Explicit(p) => {
            if !all_finite_2(*p) {
                return Err(PredicateError::OutOfEnvelope);
            }
            Ok(([Dyadic::zero(), Dyadic::zero()], Dyadic::one(), true))
        }
        IndirectPoint2::Ssi2D(data) => {
            let (s, d) = ssi_dyadic(data)?;
            Ok((s, d, false))
        }
    }
}

fn pt3_dyadic(pt: &IndirectPoint3) -> Result<([Dyadic; 3], Dyadic, bool), PredicateError> {
    match pt {
        IndirectPoint3::Explicit(p) => {
            if !all_finite_3(*p) {
                return Err(PredicateError::OutOfEnvelope);
            }
            Ok((
                [Dyadic::zero(), Dyadic::zero(), Dyadic::zero()],
                Dyadic::one(),
                true,
            ))
        }
        IndirectPoint3::Lpi3D(data) => {
            let (s, d) = lpi_dyadic(data)?;
            Ok((s, d, false))
        }
        IndirectPoint3::Tpi3D(data) => {
            let (s, d) = tpi_dyadic(data)?;
            Ok((s, d, false))
        }
    }
}

fn shifted_diff_dyadic_2(
    a: &IndirectPoint2,
    sa: &[Dyadic; 2],
    da: &Dyadic,
    a_exp: bool,
    b: &IndirectPoint2,
    sb: &[Dyadic; 2],
    db: &Dyadic,
    b_exp: bool,
) -> Result<[Dyadic; 2], PredicateError> {
    let oa = a.origin();
    let ob = b.origin();
    let do0 = Dyadic::diff_f64(oa[0], ob[0])?;
    let do1 = Dyadic::diff_f64(oa[1], ob[1])?;
    if a_exp && b_exp {
        Ok([do0, do1])
    } else if b_exp {
        Ok([do0.mul(da).add(&sa[0]), do1.mul(da).add(&sa[1])])
    } else if a_exp {
        Ok([do0.mul(db).sub(&sb[0]), do1.mul(db).sub(&sb[1])])
    } else {
        let dd = da.mul(db);
        Ok([
            do0.mul(&dd).add(&sa[0].mul(db).sub(&sb[0].mul(da))),
            do1.mul(&dd).add(&sa[1].mul(db).sub(&sb[1].mul(da))),
        ])
    }
}

fn shifted_diff_dyadic_3(
    a: &IndirectPoint3,
    sa: &[Dyadic; 3],
    da: &Dyadic,
    a_exp: bool,
    b: &IndirectPoint3,
    sb: &[Dyadic; 3],
    db: &Dyadic,
    b_exp: bool,
) -> Result<[Dyadic; 3], PredicateError> {
    let oa = a.origin();
    let ob = b.origin();
    let do0 = Dyadic::diff_f64(oa[0], ob[0])?;
    let do1 = Dyadic::diff_f64(oa[1], ob[1])?;
    let do2 = Dyadic::diff_f64(oa[2], ob[2])?;
    if a_exp && b_exp {
        Ok([do0, do1, do2])
    } else if b_exp {
        Ok([
            do0.mul(da).add(&sa[0]),
            do1.mul(da).add(&sa[1]),
            do2.mul(da).add(&sa[2]),
        ])
    } else if a_exp {
        Ok([
            do0.mul(db).sub(&sb[0]),
            do1.mul(db).sub(&sb[1]),
            do2.mul(db).sub(&sb[2]),
        ])
    } else {
        let dd = da.mul(db);
        Ok([
            do0.mul(&dd).add(&sa[0].mul(db).sub(&sb[0].mul(da))),
            do1.mul(&dd).add(&sa[1].mul(db).sub(&sb[1].mul(da))),
            do2.mul(&dd).add(&sa[2].mul(db).sub(&sb[2].mul(da))),
        ])
    }
}

#[inline]
fn exp_diff(a: f64, b: f64) -> Expansion {
    Expansion::from_sum(a, -b)
}

#[inline]
fn exp_sub(a: &Expansion, b: &Expansion) -> Expansion {
    a.merge(&b.negate())
}

#[inline]
fn evec3_diff(a: [f64; 3], b: [f64; 3]) -> [Expansion; 3] {
    [
        exp_diff(a[0], b[0]),
        exp_diff(a[1], b[1]),
        exp_diff(a[2], b[2]),
    ]
}

#[inline]
fn evec3_cross(u: &[Expansion; 3], v: &[Expansion; 3]) -> [Expansion; 3] {
    [
        exp_sub(&u[1].mul_expansion(&v[2]), &u[2].mul_expansion(&v[1])),
        exp_sub(&u[2].mul_expansion(&v[0]), &u[0].mul_expansion(&v[2])),
        exp_sub(&u[0].mul_expansion(&v[1]), &u[1].mul_expansion(&v[0])),
    ]
}

#[inline]
fn evec3_dot(u: &[Expansion; 3], v: &[Expansion; 3]) -> Expansion {
    u[0].mul_expansion(&v[0])
        .merge(&u[1].mul_expansion(&v[1]))
        .merge(&u[2].mul_expansion(&v[2]))
}

#[inline]
fn check_exp_finite(e: &Expansion) -> Result<(), PredicateError> {
    if CertifiedInterval::from_expansion(e).is_finite() {
        Ok(())
    } else {
        Err(PredicateError::OutOfEnvelope)
    }
}

#[inline]
fn binary_exponent(x: f64) -> i32 {
    let bits = x.abs().to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    if biased == 0 {
        let norm_bits = (x.abs() * 2.0_f64.powi(54)).to_bits();
        let norm_biased = ((norm_bits >> 52) & 0x7ff) as i32;
        norm_biased - 1023 - 54
    } else {
        biased - 1023
    }
}

#[inline]
fn scale_pow2_safe(e: &Expansion, k: i32) -> Result<Expansion, PredicateError> {
    if k == 0 || e.is_zero() {
        return Ok(e.clone());
    }
    let out = if k > 1000 {
        e.scale_expansion_by_pow2(500)
            .scale_expansion_by_pow2(k - 500)
    } else if k < -1000 {
        e.scale_expansion_by_pow2(-500)
            .scale_expansion_by_pow2(k + 500)
    } else {
        e.scale_expansion_by_pow2(k)
    };
    check_exp_finite(&out)?;
    Ok(out)
}

fn coord_prescale_factor(coords: &[f64]) -> Result<f64, PredicateError> {
    let mut max_abs = 0.0_f64;
    for &c in coords {
        if !c.is_finite() {
            return Err(PredicateError::OutOfEnvelope);
        }
        let a = c.abs();
        if a > max_abs {
            max_abs = a;
        }
    }
    if max_abs <= 1.0e270 {
        return Ok(1.0);
    }
    let exp_max = binary_exponent(max_abs);
    Ok(2.0_f64.powi(-exp_max))
}

fn normalize_diff_expansions(diffs: &mut [Expansion]) -> Result<(), PredicateError> {
    let mut max_mag = 0.0_f64;
    for e in diffs.iter() {
        let iv = CertifiedInterval::from_expansion(e);
        if !iv.is_finite() {
            return Err(PredicateError::OutOfEnvelope);
        }
        if e.is_zero() {
            continue;
        }
        let mag = iv.lo.abs().max(iv.hi.abs());
        if mag > max_mag {
            max_mag = mag;
        }
    }
    if max_mag == 0.0 {
        return Ok(());
    }
    let k = -binary_exponent(max_mag);
    for e in diffs.iter_mut() {
        *e = scale_pow2_safe(e, k)?;
    }
    Ok(())
}

fn ssi_normalized_exact(data: &Ssi2DData) -> Result<([Expansion; 2], Expansion), PredicateError> {
    let coords = [
        data.p1[0], data.p1[1], data.p2[0], data.p2[1], data.q1[0], data.q1[1], data.q2[0],
        data.q2[1],
    ];
    let s = coord_prescale_factor(&coords)?;
    let mut diffs = [
        exp_diff(data.p2[0] * s, data.p1[0] * s),
        exp_diff(data.p2[1] * s, data.p1[1] * s),
        exp_diff(data.q2[0] * s, data.q1[0] * s),
        exp_diff(data.q2[1] * s, data.q1[1] * s),
        exp_diff(data.q1[0] * s, data.p1[0] * s),
        exp_diff(data.q1[1] * s, data.p1[1] * s),
    ];
    normalize_diff_expansions(&mut diffs)?;
    let [ux, uy, vx, vy, wx, wy] = diffs;
    let d = exp_sub(&ux.mul_expansion(&vy), &uy.mul_expansion(&vx));
    let nt = exp_sub(&wx.mul_expansion(&vy), &wy.mul_expansion(&vx));
    let lx = ux.mul_expansion(&nt);
    let ly = uy.mul_expansion(&nt);
    check_exp_finite(&d)?;
    check_exp_finite(&lx)?;
    check_exp_finite(&ly)?;
    Ok(([lx, ly], d))
}

fn lpi_normalized_exact(data: &Lpi3DData) -> Result<([Expansion; 3], Expansion), PredicateError> {
    let mut coords = Vec::with_capacity(15);
    coords.extend_from_slice(&data.p);
    coords.extend_from_slice(&data.q);
    coords.extend_from_slice(&data.r);
    coords.extend_from_slice(&data.s);
    coords.extend_from_slice(&data.t);
    let f = coord_prescale_factor(&coords)?;
    let sp = |p: [f64; 3]| [p[0] * f, p[1] * f, p[2] * f];
    let (p, q, r, s, t) = (sp(data.p), sp(data.q), sp(data.r), sp(data.s), sp(data.t));
    let mut diffs = [
        exp_diff(q[0], p[0]),
        exp_diff(q[1], p[1]),
        exp_diff(q[2], p[2]),
        exp_diff(s[0], r[0]),
        exp_diff(s[1], r[1]),
        exp_diff(s[2], r[2]),
        exp_diff(t[0], r[0]),
        exp_diff(t[1], r[1]),
        exp_diff(t[2], r[2]),
        exp_diff(r[0], p[0]),
        exp_diff(r[1], p[1]),
        exp_diff(r[2], p[2]),
    ];
    normalize_diff_expansions(&mut diffs)?;
    let [ux, uy, uz, e1x, e1y, e1z, e2x, e2y, e2z, wx, wy, wz] = diffs;
    let u = [ux, uy, uz];
    let e1 = [e1x, e1y, e1z];
    let e2 = [e2x, e2y, e2z];
    let w = [wx, wy, wz];
    let n = evec3_cross(&e1, &e2);
    let d = evec3_dot(&u, &n);
    let k = evec3_dot(&w, &n);
    let lx = u[0].mul_expansion(&k);
    let ly = u[1].mul_expansion(&k);
    let lz = u[2].mul_expansion(&k);
    check_exp_finite(&d)?;
    check_exp_finite(&lx)?;
    check_exp_finite(&ly)?;
    check_exp_finite(&lz)?;
    Ok(([lx, ly, lz], d))
}

fn tpi_normalized_exact(data: &Tpi3DData) -> Result<([Expansion; 3], Expansion), PredicateError> {
    let mut coords = Vec::with_capacity(27);
    for plane in &data.planes {
        for pt in plane {
            coords.extend_from_slice(pt);
        }
    }
    let f = coord_prescale_factor(&coords)?;
    let sp = |p: [f64; 3]| [p[0] * f, p[1] * f, p[2] * f];
    let p = &data.planes;
    let mut diffs = Vec::with_capacity(24);
    for plane in p {
        let a = sp(plane[0]);
        let b = sp(plane[1]);
        let c = sp(plane[2]);
        for k in 0..3 {
            diffs.push(exp_diff(b[k], a[k]));
        }
        for k in 0..3 {
            diffs.push(exp_diff(c[k], a[k]));
        }
    }
    let a0 = sp(p[0][0]);
    let a1 = sp(p[1][0]);
    let a2 = sp(p[2][0]);
    for k in 0..3 {
        diffs.push(exp_diff(a1[k], a0[k]));
    }
    for k in 0..3 {
        diffs.push(exp_diff(a2[k], a0[k]));
    }
    normalize_diff_expansions(&mut diffs)?;
    let take3 = |idx: usize| {
        [
            diffs[idx].clone(),
            diffs[idx + 1].clone(),
            diffs[idx + 2].clone(),
        ]
    };
    let n0 = evec3_cross(&take3(0), &take3(3));
    let n1 = evec3_cross(&take3(6), &take3(9));
    let n2 = evec3_cross(&take3(12), &take3(15));
    let o1 = evec3_dot(&n1, &take3(18));
    let o2 = evec3_dot(&n2, &take3(21));
    let m1 = evec3_cross(&n2, &n0);
    let m2 = evec3_cross(&n0, &n1);
    let d = evec3_dot(&n0, &evec3_cross(&n1, &n2));
    let lx = o1.mul_expansion(&m1[0]).merge(&o2.mul_expansion(&m2[0]));
    let ly = o1.mul_expansion(&m1[1]).merge(&o2.mul_expansion(&m2[1]));
    let lz = o1.mul_expansion(&m1[2]).merge(&o2.mul_expansion(&m2[2]));
    check_exp_finite(&d)?;
    check_exp_finite(&lx)?;
    check_exp_finite(&ly)?;
    check_exp_finite(&lz)?;
    Ok(([lx, ly, lz], d))
}

// ---------------------------------------------------------------------------
// Direct `robust` convenience wrappers (with safe-envelope Stage 3 fallback)
// ---------------------------------------------------------------------------

#[inline]
fn explicit_diffs_in_window_2(pts: &[[f64; 2]], min_d: f64, max_d: f64) -> bool {
    let p0 = pts[0];
    let mut max_diff = 0.0_f64;
    let mut min_nonzero = f64::INFINITY;
    for &p in pts {
        if !all_finite_2(p) {
            return false;
        }
        for k in 0..2 {
            let d = (p[k] - p0[k]).abs();
            if !d.is_finite() {
                return false;
            }
            if d > max_diff {
                max_diff = d;
            }
            if d > 0.0 && d < min_nonzero {
                min_nonzero = d;
            }
        }
    }
    if max_diff == 0.0 {
        return true;
    }
    max_diff <= max_d && min_nonzero >= min_d
}

#[inline]
fn explicit_diffs_in_window_3(pts: &[[f64; 3]], min_d: f64, max_d: f64) -> bool {
    let p0 = pts[0];
    let mut max_diff = 0.0_f64;
    let mut min_nonzero = f64::INFINITY;
    for &p in pts {
        if !all_finite_3(p) {
            return false;
        }
        for k in 0..3 {
            let d = (p[k] - p0[k]).abs();
            if !d.is_finite() {
                return false;
            }
            if d > max_diff {
                max_diff = d;
            }
            if d > 0.0 && d < min_nonzero {
                min_nonzero = d;
            }
        }
    }
    if max_diff == 0.0 {
        return true;
    }
    max_diff <= max_d && min_nonzero >= min_d
}

/// Exact 2D orientation of explicit `f64` points via `robust::orient2d`.
pub fn orient2d_direct(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> CertifiedSign {
    if explicit_diffs_in_window_2(&[a, b, c], ROBUST_O2D_MIN, ROBUST_O2D_MAX) {
        let det = robust::orient2d(
            robust::Coord { x: a[0], y: a[1] },
            robust::Coord { x: b[0], y: b[1] },
            robust::Coord { x: c[0], y: c[1] },
        );
        if det.is_finite() {
            return sign_of_f64(det);
        }
    }
    orient2d_indirect_exact(
        &IndirectPoint2::Explicit(a),
        &IndirectPoint2::Explicit(b),
        &IndirectPoint2::Explicit(c),
    )
    .unwrap_or(CertifiedSign::Zero)
}

/// Exact 3D orientation of explicit `f64` points via `robust::orient3d`,
/// normalized to the `crate::formal::implicit` convention: `Positive` iff
/// `((b - a) x (c - a)) . (d - a) > 0`.
pub fn orient3d_direct(a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]) -> CertifiedSign {
    if explicit_diffs_in_window_3(&[a, b, c, d], ROBUST_O3D_MIN, ROBUST_O3D_MAX) {
        let det = robust::orient3d(
            robust::Coord3D {
                x: a[0],
                y: a[1],
                z: a[2],
            },
            robust::Coord3D {
                x: b[0],
                y: b[1],
                z: b[2],
            },
            robust::Coord3D {
                x: c[0],
                y: c[1],
                z: c[2],
            },
            robust::Coord3D {
                x: d[0],
                y: d[1],
                z: d[2],
            },
        );
        if det.is_finite() {
            return neg_sign(sign_of_f64(det));
        }
    }
    orient3d_indirect_exact(
        &IndirectPoint3::Explicit(a),
        &IndirectPoint3::Explicit(b),
        &IndirectPoint3::Explicit(c),
        &IndirectPoint3::Explicit(d),
    )
    .unwrap_or(CertifiedSign::Zero)
}

/// Exact 2D in-circle test of explicit `f64` points via `robust::incircle`.
pub fn incircle_direct(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> CertifiedSign {
    if explicit_diffs_in_window_2(&[a, b, c, d], ROBUST_INC_MIN, ROBUST_INC_MAX) {
        let det = robust::incircle(
            robust::Coord { x: a[0], y: a[1] },
            robust::Coord { x: b[0], y: b[1] },
            robust::Coord { x: c[0], y: c[1] },
            robust::Coord { x: d[0], y: d[1] },
        );
        if det.is_finite() {
            return sign_of_f64(det);
        }
    }
    incircle_indirect_exact(
        &IndirectPoint2::Explicit(a),
        &IndirectPoint2::Explicit(b),
        &IndirectPoint2::Explicit(c),
        &IndirectPoint2::Explicit(d),
    )
    .unwrap_or(CertifiedSign::Zero)
}

// ---------------------------------------------------------------------------
// Stage 3: Exact Dyadic Indirect Evaluation (zero underflow/overflow at any degree)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 2D Orientation: orient2d_indirect
// ---------------------------------------------------------------------------

/// Exact 2D orientation of `(a, b, c)` (`Err(UndefinedPoint)` or `Err(OutOfEnvelope)`).
pub fn orient2d_indirect_checked(
    a: &IndirectPoint2,
    b: &IndirectPoint2,
    c: &IndirectPoint2,
) -> Result<CertifiedSign, PredicateError> {
    if let (
        IndirectPoint2::Explicit(pa),
        IndirectPoint2::Explicit(pb),
        IndirectPoint2::Explicit(pc),
    ) = (a, b, c)
    {
        if !(all_finite_2(*pa) && all_finite_2(*pb) && all_finite_2(*pc)) {
            return Err(PredicateError::OutOfEnvelope);
        }
        return Ok(orient2d_direct(*pa, *pb, *pc));
    }

    // Cyclic permutation preserves orientation sign (+1); place an Explicit pivot in slot p2.
    let (p0, p1, p2) = if matches!(c, IndirectPoint2::Explicit(_)) {
        (a, b, c)
    } else if matches!(a, IndirectPoint2::Explicit(_)) {
        (b, c, a)
    } else if matches!(b, IndirectPoint2::Explicit(_)) {
        (c, a, b)
    } else {
        (a, b, c)
    };

    // Stage 1: Semi-static floating-point filter.
    let (_, d0, _) = p0.filter_shift_and_d();
    let (_, d1, _) = p1.filter_shift_and_d();
    let (_, d2, _) = p2.filter_shift_and_d();
    if let (Some(sd0), Some(sd1), Some(_sd2)) = (
        d0.decide_nonzero(),
        d1.decide_nonzero(),
        d2.decide_nonzero(),
    ) {
        let u0 = shifted_diff_fval_2(p0, p2);
        let u1 = shifted_diff_fval_2(p1, p2);
        let poly = u0[0].mul(u1[1]).sub(u0[1].mul(u1[0]));
        if let Some(sp) = poly.decide() {
            return Ok(mul_sign(sp, mul_sign(sd0, sd1)));
        }
    }

    // Stage 2: Outward-rounded interval filter.
    let (s0, iv_d0, e0) = pt2_interval(p0);
    let (s1, iv_d1, e1) = pt2_interval(p1);
    let (s2, iv_d2, e2) = pt2_interval(p2);
    if let (Some(sd0), Some(sd1), Some(_sd2)) = (
        iv_decide_nonzero(iv_d0),
        iv_decide_nonzero(iv_d1),
        iv_decide_nonzero(iv_d2),
    ) {
        let u0 = shifted_diff_iv_2(p0, p2, &s0, &iv_d0, e0, &s2, &iv_d2, e2);
        let u1 = shifted_diff_iv_2(p1, p2, &s1, &iv_d1, e1, &s2, &iv_d2, e2);
        let poly = u0[0].mul(&u1[1]).sub(&u0[1].mul(&u1[0]));
        if let Some(sp) = iv_decide(poly) {
            return Ok(mul_sign(sp, mul_sign(sd0, sd1)));
        }
    }

    // Stage 3: Exact Dyadic fallback.
    orient2d_indirect_exact(p0, p1, p2)
}

fn orient2d_indirect_exact(
    a: &IndirectPoint2,
    b: &IndirectPoint2,
    c: &IndirectPoint2,
) -> Result<CertifiedSign, PredicateError> {
    let (p0, p1, p2) = if matches!(c, IndirectPoint2::Explicit(_)) {
        (a, b, c)
    } else if matches!(a, IndirectPoint2::Explicit(_)) {
        (b, c, a)
    } else if matches!(b, IndirectPoint2::Explicit(_)) {
        (c, a, b)
    } else {
        (a, b, c)
    };
    let (s0, d0, e0) = pt2_dyadic(p0)?;
    let (s1, d1, e1) = pt2_dyadic(p1)?;
    let (s2, d2, e2) = pt2_dyadic(p2)?;
    let (sd0, sd1, sd2) = (d0.sign(), d1.sign(), d2.sign());
    if sd0 == CertifiedSign::Zero || sd1 == CertifiedSign::Zero || sd2 == CertifiedSign::Zero {
        return Err(PredicateError::UndefinedPoint);
    }
    let u0 = shifted_diff_dyadic_2(p0, &s0, &d0, e0, p2, &s2, &d2, e2)?;
    let u1 = shifted_diff_dyadic_2(p1, &s1, &d1, e1, p2, &s2, &d2, e2)?;
    let poly = u0[0].mul(&u1[1]).sub(&u0[1].mul(&u1[0]));
    Ok(mul_sign(poly.sign(), mul_sign(sd0, sd1)))
}

/// Exact 2D orientation of `(a, b, c)` (`None` if undefined or out of envelope).
pub fn orient2d_indirect(
    a: &IndirectPoint2,
    b: &IndirectPoint2,
    c: &IndirectPoint2,
) -> Option<CertifiedSign> {
    orient2d_indirect_checked(a, b, c).ok()
}

// ---------------------------------------------------------------------------
// 3D Orientation: orient3d_indirect
// ---------------------------------------------------------------------------

#[inline]
fn pivot_orient3d_points<'a>(
    a: &'a IndirectPoint3,
    b: &'a IndirectPoint3,
    c: &'a IndirectPoint3,
    d: &'a IndirectPoint3,
) -> (
    &'a IndirectPoint3,
    &'a IndirectPoint3,
    &'a IndirectPoint3,
    &'a IndirectPoint3,
    CertifiedSign,
) {
    let pts = [a, b, c, d];
    let mut best_idx = 3usize;
    let mut best_rank = pts[3].degree_rank();
    for (idx, pt) in pts.iter().enumerate().take(3) {
        let r = pt.degree_rank();
        if r < best_rank {
            best_rank = r;
            best_idx = idx;
        }
    }
    match best_idx {
        0 => (d, b, c, a, CertifiedSign::Negative),
        1 => (a, d, c, b, CertifiedSign::Negative),
        2 => (a, b, d, c, CertifiedSign::Negative),
        _ => (a, b, c, d, CertifiedSign::Positive),
    }
}

/// Exact 3D orientation of `d` against plane `(a, b, c)` (`Err(UndefinedPoint)`
/// or `Err(OutOfEnvelope)`). `Positive` iff `((b - a) x (c - a)) . (d - a) > 0`.
pub fn orient3d_indirect_checked(
    a: &IndirectPoint3,
    b: &IndirectPoint3,
    c: &IndirectPoint3,
    d: &IndirectPoint3,
) -> Result<CertifiedSign, PredicateError> {
    if let (
        IndirectPoint3::Explicit(pa),
        IndirectPoint3::Explicit(pb),
        IndirectPoint3::Explicit(pc),
        IndirectPoint3::Explicit(pd),
    ) = (a, b, c, d)
    {
        if !(all_finite_3(*pa) && all_finite_3(*pb) && all_finite_3(*pc) && all_finite_3(*pd)) {
            return Err(PredicateError::OutOfEnvelope);
        }
        return Ok(orient3d_direct(*pa, *pb, *pc, *pd));
    }

    let (p0, p1, p2, p3, pi) = pivot_orient3d_points(a, b, c, d);

    // Stage 1: Semi-static floating-point filter.
    let (_, d0, _) = p0.filter_shift_and_d();
    let (_, d1, _) = p1.filter_shift_and_d();
    let (_, d2, _) = p2.filter_shift_and_d();
    let (_, d3, _) = p3.filter_shift_and_d();
    if let (Some(sd0), Some(sd1), Some(sd2), Some(sd3)) = (
        d0.decide_nonzero(),
        d1.decide_nonzero(),
        d2.decide_nonzero(),
        d3.decide_nonzero(),
    ) {
        let u0 = shifted_diff_fval_3(p0, p3);
        let u1 = shifted_diff_fval_3(p1, p3);
        let u2 = shifted_diff_fval_3(p2, p3);
        let poly = fvec3_dot(u0, fvec3_cross(u1, u2));
        if let Some(sp) = poly.decide() {
            let d_sign = mul_sign(mul_sign(sd0, sd1), mul_sign(sd2, sd3));
            return Ok(neg_sign(mul_sign(pi, mul_sign(sp, d_sign))));
        }
    }

    // Stage 2: Outward-rounded interval filter.
    let (s0, iv_d0, e0) = pt3_interval(p0);
    let (s1, iv_d1, e1) = pt3_interval(p1);
    let (s2, iv_d2, e2) = pt3_interval(p2);
    let (s3, iv_d3, e3) = pt3_interval(p3);
    if let (Some(sd0), Some(sd1), Some(sd2), Some(sd3)) = (
        iv_decide_nonzero(iv_d0),
        iv_decide_nonzero(iv_d1),
        iv_decide_nonzero(iv_d2),
        iv_decide_nonzero(iv_d3),
    ) {
        let u0 = shifted_diff_iv_3(p0, p3, &s0, &iv_d0, e0, &s3, &iv_d3, e3);
        let u1 = shifted_diff_iv_3(p1, p3, &s1, &iv_d1, e1, &s3, &iv_d3, e3);
        let u2 = shifted_diff_iv_3(p2, p3, &s2, &iv_d2, e2, &s3, &iv_d3, e3);
        let poly = iv_vec3_dot(&u0, &iv_vec3_cross(&u1, &u2));
        if let Some(sp) = iv_decide(poly) {
            let d_sign = mul_sign(mul_sign(sd0, sd1), mul_sign(sd2, sd3));
            return Ok(neg_sign(mul_sign(pi, mul_sign(sp, d_sign))));
        }
    }

    // Stage 3: Exact Dyadic fallback.
    orient3d_indirect_exact(p0, p1, p2, p3).map(|sp| mul_sign(pi, sp))
}

fn orient3d_indirect_exact_unpivoted(
    p0: &IndirectPoint3,
    p1: &IndirectPoint3,
    p2: &IndirectPoint3,
    p3: &IndirectPoint3,
) -> Result<CertifiedSign, PredicateError> {
    let (s0, d0, e0) = pt3_dyadic(p0)?;
    let (s1, d1, e1) = pt3_dyadic(p1)?;
    let (s2, d2, e2) = pt3_dyadic(p2)?;
    let (s3, d3, e3) = pt3_dyadic(p3)?;
    let (sd0, sd1, sd2, sd3) = (d0.sign(), d1.sign(), d2.sign(), d3.sign());
    if sd0 == CertifiedSign::Zero
        || sd1 == CertifiedSign::Zero
        || sd2 == CertifiedSign::Zero
        || sd3 == CertifiedSign::Zero
    {
        return Err(PredicateError::UndefinedPoint);
    }
    let u0 = shifted_diff_dyadic_3(p0, &s0, &d0, e0, p3, &s3, &d3, e3)?;
    let u1 = shifted_diff_dyadic_3(p1, &s1, &d1, e1, p3, &s3, &d3, e3)?;
    let u2 = shifted_diff_dyadic_3(p2, &s2, &d2, e2, p3, &s3, &d3, e3)?;
    let poly = dvec3_dot(&u0, &dvec3_cross(&u1, &u2));
    let d_sign = mul_sign(mul_sign(sd0, sd1), mul_sign(sd2, sd3));
    Ok(neg_sign(mul_sign(poly.sign(), d_sign)))
}

fn orient3d_indirect_exact(
    a: &IndirectPoint3,
    b: &IndirectPoint3,
    c: &IndirectPoint3,
    d: &IndirectPoint3,
) -> Result<CertifiedSign, PredicateError> {
    let (p0, p1, p2, p3, pi) = pivot_orient3d_points(a, b, c, d);
    orient3d_indirect_exact_unpivoted(p0, p1, p2, p3).map(|sp| mul_sign(pi, sp))
}

/// Exact 3D orientation of `d` against plane `(a, b, c)` (`None` if undefined
/// or out of envelope). `Positive` iff `((b - a) x (c - a)) . (d - a) > 0`.
pub fn orient3d_indirect(
    a: &IndirectPoint3,
    b: &IndirectPoint3,
    c: &IndirectPoint3,
    d: &IndirectPoint3,
) -> Option<CertifiedSign> {
    orient3d_indirect_checked(a, b, c, d).ok()
}

// ---------------------------------------------------------------------------
// 2D In-Circle: incircle_indirect
// ---------------------------------------------------------------------------

#[inline]
fn pivot_incircle_points<'a>(
    a: &'a IndirectPoint2,
    b: &'a IndirectPoint2,
    c: &'a IndirectPoint2,
    d: &'a IndirectPoint2,
) -> (
    &'a IndirectPoint2,
    &'a IndirectPoint2,
    &'a IndirectPoint2,
    &'a IndirectPoint2,
    CertifiedSign,
) {
    if matches!(d, IndirectPoint2::Explicit(_)) {
        (a, b, c, d, CertifiedSign::Positive)
    } else if matches!(a, IndirectPoint2::Explicit(_)) {
        (d, b, c, a, CertifiedSign::Negative)
    } else if matches!(b, IndirectPoint2::Explicit(_)) {
        (a, d, c, b, CertifiedSign::Negative)
    } else if matches!(c, IndirectPoint2::Explicit(_)) {
        (a, b, d, c, CertifiedSign::Negative)
    } else {
        (a, b, c, d, CertifiedSign::Positive)
    }
}

/// Exact 2D incircle test (`Positive` iff `d` lies inside CCW circle `(a, b, c)`).
pub fn incircle_indirect(
    a: &IndirectPoint2,
    b: &IndirectPoint2,
    c: &IndirectPoint2,
    d: &IndirectPoint2,
) -> Option<CertifiedSign> {
    if let (
        IndirectPoint2::Explicit(pa),
        IndirectPoint2::Explicit(pb),
        IndirectPoint2::Explicit(pc),
        IndirectPoint2::Explicit(pd),
    ) = (a, b, c, d)
    {
        if !(all_finite_2(*pa) && all_finite_2(*pb) && all_finite_2(*pc) && all_finite_2(*pd)) {
            return None;
        }
        return Some(incircle_direct(*pa, *pb, *pc, *pd));
    }

    let (p0, p1, p2, p3, pi) = pivot_incircle_points(a, b, c, d);

    // Stage 1: Semi-static floating-point filter.
    let (_, d0, _) = p0.filter_shift_and_d();
    let (_, d1, _) = p1.filter_shift_and_d();
    let (_, d2, _) = p2.filter_shift_and_d();
    let (_, d3, _) = p3.filter_shift_and_d();
    if d0.decide_nonzero().is_some()
        && d1.decide_nonzero().is_some()
        && d2.decide_nonzero().is_some()
        && d3.decide_nonzero().is_some()
    {
        let u0 = shifted_diff_fval_2(p0, p3);
        let u1 = shifted_diff_fval_2(p1, p3);
        let u2 = shifted_diff_fval_2(p2, p3);
        let s0 = u0[0].mul(u0[0]).add(u0[1].mul(u0[1]));
        let s1 = u1[0].mul(u1[0]).add(u1[1].mul(u1[1]));
        let s2 = u2[0].mul(u2[0]).add(u2[1].mul(u2[1]));
        let c12 = u1[0].mul(u2[1]).sub(u1[1].mul(u2[0]));
        let c02 = u0[0].mul(u2[1]).sub(u0[1].mul(u2[0]));
        let c01 = u0[0].mul(u1[1]).sub(u0[1].mul(u1[0]));
        let t0 = s0.mul(d1.mul(d2)).mul(c12);
        let t1 = s1.mul(d0.mul(d2)).mul(c02);
        let t2 = s2.mul(d0.mul(d1)).mul(c01);
        let poly = t0.sub(t1).add(t2);
        if let Some(sp) = poly.decide() {
            return Some(mul_sign(pi, sp));
        }
    }

    // Stage 2: Outward-rounded interval filter.
    let (sh0, iv_d0, e0) = pt2_interval(p0);
    let (sh1, iv_d1, e1) = pt2_interval(p1);
    let (sh2, iv_d2, e2) = pt2_interval(p2);
    let (sh3, iv_d3, e3) = pt2_interval(p3);
    if iv_decide_nonzero(iv_d0).is_some()
        && iv_decide_nonzero(iv_d1).is_some()
        && iv_decide_nonzero(iv_d2).is_some()
        && iv_decide_nonzero(iv_d3).is_some()
    {
        let u0 = shifted_diff_iv_2(p0, p3, &sh0, &iv_d0, e0, &sh3, &iv_d3, e3);
        let u1 = shifted_diff_iv_2(p1, p3, &sh1, &iv_d1, e1, &sh3, &iv_d3, e3);
        let u2 = shifted_diff_iv_2(p2, p3, &sh2, &iv_d2, e2, &sh3, &iv_d3, e3);
        let s0 = u0[0].mul(&u0[0]).add(&u0[1].mul(&u0[1]));
        let s1 = u1[0].mul(&u1[0]).add(&u1[1].mul(&u1[1]));
        let s2 = u2[0].mul(&u2[0]).add(&u2[1].mul(&u2[1]));
        let c12 = u1[0].mul(&u2[1]).sub(&u1[1].mul(&u2[0]));
        let c02 = u0[0].mul(&u2[1]).sub(&u0[1].mul(&u2[0]));
        let c01 = u0[0].mul(&u1[1]).sub(&u0[1].mul(&u1[0]));
        let t0 = s0.mul(&iv_d1.mul(&iv_d2)).mul(&c12);
        let t1 = s1.mul(&iv_d0.mul(&iv_d2)).mul(&c02);
        let t2 = s2.mul(&iv_d0.mul(&iv_d1)).mul(&c01);
        let poly = t0.sub(&t1).add(&t2);
        if let Some(sp) = iv_decide(poly) {
            return Some(mul_sign(pi, sp));
        }
    }

    // Stage 3: Exact Dyadic fallback.
    incircle_indirect_exact(p0, p1, p2, p3)
        .ok()
        .map(|s| mul_sign(pi, s))
}

fn incircle_indirect_exact(
    a: &IndirectPoint2,
    b: &IndirectPoint2,
    c: &IndirectPoint2,
    d: &IndirectPoint2,
) -> Result<CertifiedSign, PredicateError> {
    let (p0, p1, p2, p3, pi) = pivot_incircle_points(a, b, c, d);
    let (s0, d0, e0) = pt2_dyadic(p0)?;
    let (s1, d1, e1) = pt2_dyadic(p1)?;
    let (s2, d2, e2) = pt2_dyadic(p2)?;
    let (s3, d3, e3) = pt2_dyadic(p3)?;
    if d0.is_zero() || d1.is_zero() || d2.is_zero() || d3.is_zero() {
        return Err(PredicateError::UndefinedPoint);
    }
    let u0 = shifted_diff_dyadic_2(p0, &s0, &d0, e0, p3, &s3, &d3, e3)?;
    let u1 = shifted_diff_dyadic_2(p1, &s1, &d1, e1, p3, &s3, &d3, e3)?;
    let u2 = shifted_diff_dyadic_2(p2, &s2, &d2, e2, p3, &s3, &d3, e3)?;

    let sq0 = u0[0].mul(&u0[0]).add(&u0[1].mul(&u0[1]));
    let sq1 = u1[0].mul(&u1[0]).add(&u1[1].mul(&u1[1]));
    let sq2 = u2[0].mul(&u2[0]).add(&u2[1].mul(&u2[1]));
    let c12 = u1[0].mul(&u2[1]).sub(&u1[1].mul(&u2[0]));
    let c02 = u0[0].mul(&u2[1]).sub(&u0[1].mul(&u2[0]));
    let c01 = u0[0].mul(&u1[1]).sub(&u0[1].mul(&u1[0]));
    let t0 = sq0.mul(&d1.mul(&d2)).mul(&c12);
    let t1 = sq1.mul(&d0.mul(&d2)).mul(&c02);
    let t2 = sq2.mul(&d0.mul(&d1)).mul(&c01);
    let poly = t0.sub(&t1).add(&t2);
    Ok(mul_sign(pi, poly.sign()))
}

// ---------------------------------------------------------------------------
// Coordinate & Lexicographic Comparisons, Equality, and Dot Sign
// ---------------------------------------------------------------------------

#[inline]
fn ordering_from_sign(s: CertifiedSign) -> Ordering {
    match s {
        CertifiedSign::Negative => Ordering::Less,
        CertifiedSign::Zero => Ordering::Equal,
        CertifiedSign::Positive => Ordering::Greater,
    }
}

/// Exact coordinate comparison `a[axis] <=> b[axis]` (`axis in 0..2`).
pub fn compare_coord_2d(a: &IndirectPoint2, b: &IndirectPoint2, axis: usize) -> Option<Ordering> {
    if axis >= 2 {
        return None;
    }
    if let (IndirectPoint2::Explicit(pa), IndirectPoint2::Explicit(pb)) = (a, b) {
        if !(all_finite_2(*pa) && all_finite_2(*pb)) {
            return None;
        }
        return if pa[axis] < pb[axis] {
            Some(Ordering::Less)
        } else if pa[axis] > pb[axis] {
            Some(Ordering::Greater)
        } else {
            Some(Ordering::Equal)
        };
    }

    // Stage 1: Semi-static floating-point filter.
    let (_, da, _) = a.filter_shift_and_d();
    let (_, db, _) = b.filter_shift_and_d();
    if let (Some(sda), Some(sdb)) = (da.decide_nonzero(), db.decide_nonzero()) {
        let diff = shifted_diff_fval_2(a, b);
        if let Some(sp) = diff[axis].decide() {
            return Some(ordering_from_sign(mul_sign(sp, mul_sign(sda, sdb))));
        }
    }

    // Stage 2: Outward-rounded interval filter.
    let (sa, iv_da, ea) = pt2_interval(a);
    let (sb, iv_db, eb) = pt2_interval(b);
    if let (Some(sda), Some(sdb)) = (iv_decide_nonzero(iv_da), iv_decide_nonzero(iv_db)) {
        let diff = shifted_diff_iv_2(a, b, &sa, &iv_da, ea, &sb, &iv_db, eb);
        if let Some(sp) = iv_decide(diff[axis]) {
            return Some(ordering_from_sign(mul_sign(sp, mul_sign(sda, sdb))));
        }
    }

    // Stage 3: Exact Dyadic fallback.
    let (sa, da, ea) = pt2_dyadic(a).ok()?;
    let (sb, db, eb) = pt2_dyadic(b).ok()?;
    let (sda, sdb) = (da.sign(), db.sign());
    if sda == CertifiedSign::Zero || sdb == CertifiedSign::Zero {
        return None;
    }
    let diff = shifted_diff_dyadic_2(a, &sa, &da, ea, b, &sb, &db, eb).ok()?;
    Some(ordering_from_sign(mul_sign(
        diff[axis].sign(),
        mul_sign(sda, sdb),
    )))
}

/// Exact coordinate comparison `a[axis] <=> b[axis]` (`axis in 0..3`).
pub fn compare_coord_3d(a: &IndirectPoint3, b: &IndirectPoint3, axis: usize) -> Option<Ordering> {
    if axis >= 3 {
        return None;
    }
    if let (IndirectPoint3::Explicit(pa), IndirectPoint3::Explicit(pb)) = (a, b) {
        if !(all_finite_3(*pa) && all_finite_3(*pb)) {
            return None;
        }
        return if pa[axis] < pb[axis] {
            Some(Ordering::Less)
        } else if pa[axis] > pb[axis] {
            Some(Ordering::Greater)
        } else {
            Some(Ordering::Equal)
        };
    }

    // Stage 1: Semi-static floating-point filter.
    let (_, da, _) = a.filter_shift_and_d();
    let (_, db, _) = b.filter_shift_and_d();
    if let (Some(sda), Some(sdb)) = (da.decide_nonzero(), db.decide_nonzero()) {
        let diff = shifted_diff_fval_3(a, b);
        if let Some(sp) = diff[axis].decide() {
            return Some(ordering_from_sign(mul_sign(sp, mul_sign(sda, sdb))));
        }
    }

    // Stage 2: Outward-rounded interval filter.
    let (sa, iv_da, ea) = pt3_interval(a);
    let (sb, iv_db, eb) = pt3_interval(b);
    if let (Some(sda), Some(sdb)) = (iv_decide_nonzero(iv_da), iv_decide_nonzero(iv_db)) {
        let diff = shifted_diff_iv_3(a, b, &sa, &iv_da, ea, &sb, &iv_db, eb);
        if let Some(sp) = iv_decide(diff[axis]) {
            return Some(ordering_from_sign(mul_sign(sp, mul_sign(sda, sdb))));
        }
    }

    // Stage 3: Exact Dyadic fallback.
    let (sa, da, ea) = pt3_dyadic(a).ok()?;
    let (sb, db, eb) = pt3_dyadic(b).ok()?;
    let (sda, sdb) = (da.sign(), db.sign());
    if sda == CertifiedSign::Zero || sdb == CertifiedSign::Zero {
        return None;
    }
    let diff = shifted_diff_dyadic_3(a, &sa, &da, ea, b, &sb, &db, eb).ok()?;
    Some(ordering_from_sign(mul_sign(
        diff[axis].sign(),
        mul_sign(sda, sdb),
    )))
}

/// Exact lexicographic comparison of two 2D points.
pub fn compare_lex_2d(a: &IndirectPoint2, b: &IndirectPoint2) -> Option<Ordering> {
    let x = compare_coord_2d(a, b, 0)?;
    if x != Ordering::Equal {
        return Some(x);
    }
    compare_coord_2d(a, b, 1)
}

/// Exact lexicographic comparison of two 3D points.
pub fn compare_lex_3d(a: &IndirectPoint3, b: &IndirectPoint3) -> Option<Ordering> {
    let x = compare_coord_3d(a, b, 0)?;
    if x != Ordering::Equal {
        return Some(x);
    }
    let y = compare_coord_3d(a, b, 1)?;
    if y != Ordering::Equal {
        return Some(y);
    }
    compare_coord_3d(a, b, 2)
}

/// Exact equality of two defined 2D points.
pub fn same_point_2d(a: &IndirectPoint2, b: &IndirectPoint2) -> Option<bool> {
    Some(compare_lex_2d(a, b)? == Ordering::Equal)
}

/// Exact equality of two defined 3D points.
pub fn same_point_3d(a: &IndirectPoint3, b: &IndirectPoint3) -> Option<bool> {
    Some(compare_lex_3d(a, b)? == Ordering::Equal)
}

/// Exact sign of `(a - b) . (c - d)` in 2D.
pub fn dot_sign_2d(
    a: &IndirectPoint2,
    b: &IndirectPoint2,
    c: &IndirectPoint2,
    d: &IndirectPoint2,
) -> Option<CertifiedSign> {
    // Stage 1: Semi-static floating-point filter.
    let (_, da, _) = a.filter_shift_and_d();
    let (_, db, _) = b.filter_shift_and_d();
    let (_, dc, _) = c.filter_shift_and_d();
    let (_, dd, _) = d.filter_shift_and_d();
    if let (Some(sda), Some(sdb), Some(sdc), Some(sdd)) = (
        da.decide_nonzero(),
        db.decide_nonzero(),
        dc.decide_nonzero(),
        dd.decide_nonzero(),
    ) {
        let uab = shifted_diff_fval_2(a, b);
        let ucd = shifted_diff_fval_2(c, d);
        let dot = uab[0].mul(ucd[0]).add(uab[1].mul(ucd[1]));
        if let Some(sp) = dot.decide() {
            let d_sign = mul_sign(mul_sign(sda, sdb), mul_sign(sdc, sdd));
            return Some(mul_sign(sp, d_sign));
        }
    }

    // Stage 2: Outward-rounded interval filter.
    let (sa, iv_da, ea) = pt2_interval(a);
    let (sb, iv_db, eb) = pt2_interval(b);
    let (sc, iv_dc, ec) = pt2_interval(c);
    let (sd, iv_dd, ed) = pt2_interval(d);
    if let (Some(sda), Some(sdb), Some(sdc), Some(sdd)) = (
        iv_decide_nonzero(iv_da),
        iv_decide_nonzero(iv_db),
        iv_decide_nonzero(iv_dc),
        iv_decide_nonzero(iv_dd),
    ) {
        let uab = shifted_diff_iv_2(a, b, &sa, &iv_da, ea, &sb, &iv_db, eb);
        let ucd = shifted_diff_iv_2(c, d, &sc, &iv_dc, ec, &sd, &iv_dd, ed);
        let dot = uab[0].mul(&ucd[0]).add(&uab[1].mul(&ucd[1]));
        if let Some(sp) = iv_decide(dot) {
            let d_sign = mul_sign(mul_sign(sda, sdb), mul_sign(sdc, sdd));
            return Some(mul_sign(sp, d_sign));
        }
    }

    // Stage 3: Exact Dyadic fallback.
    let (sa, da, ea) = pt2_dyadic(a).ok()?;
    let (sb, db, eb) = pt2_dyadic(b).ok()?;
    let (sc, dc, ec) = pt2_dyadic(c).ok()?;
    let (sd, dd, ed) = pt2_dyadic(d).ok()?;
    let (sda, sdb, sdc, sdd) = (da.sign(), db.sign(), dc.sign(), dd.sign());
    if sda == CertifiedSign::Zero
        || sdb == CertifiedSign::Zero
        || sdc == CertifiedSign::Zero
        || sdd == CertifiedSign::Zero
    {
        return None;
    }
    let uab = shifted_diff_dyadic_2(a, &sa, &da, ea, b, &sb, &db, eb).ok()?;
    let ucd = shifted_diff_dyadic_2(c, &sc, &dc, ec, d, &sd, &dd, ed).ok()?;
    let dot = uab[0].mul(&ucd[0]).add(&uab[1].mul(&ucd[1]));
    let d_sign = mul_sign(mul_sign(sda, sdb), mul_sign(sdc, sdd));
    Some(mul_sign(dot.sign(), d_sign))
}

// ---------------------------------------------------------------------------
// Compound 2D Topology Predicates
// ---------------------------------------------------------------------------

/// Exact point-on-closed-segment test in 2D.
pub fn point_on_segment_2d(
    p: &IndirectPoint2,
    a: &IndirectPoint2,
    b: &IndirectPoint2,
) -> Option<bool> {
    let orient = orient2d_indirect(a, b, p)?;
    if orient != CertifiedSign::Zero {
        return Some(false);
    }
    let dot = dot_sign_2d(p, a, p, b)?;
    Some(dot != CertifiedSign::Positive)
}

/// Exact combinatorial crossing classification of segments `[a, b]` and `[c, d]`.
pub fn segment_crossing_2d(
    a: &IndirectPoint2,
    b: &IndirectPoint2,
    c: &IndirectPoint2,
    d: &IndirectPoint2,
) -> SegmentCrossing2D {
    let (Some(o1), Some(o2), Some(o3), Some(o4)) = (
        orient2d_indirect(a, b, c),
        orient2d_indirect(a, b, d),
        orient2d_indirect(c, d, a),
        orient2d_indirect(c, d, b),
    ) else {
        return SegmentCrossing2D::Undefined;
    };

    if o1 == CertifiedSign::Zero
        && o2 == CertifiedSign::Zero
        && o3 == CertifiedSign::Zero
        && o4 == CertifiedSign::Zero
    {
        let (Some(cmp_ab), Some(cmp_cd)) = (compare_lex_2d(a, b), compare_lex_2d(c, d)) else {
            return SegmentCrossing2D::Undefined;
        };
        let (a_lo, a_hi) = if cmp_ab == Ordering::Greater {
            (b, a)
        } else {
            (a, b)
        };
        let (c_lo, c_hi) = if cmp_cd == Ordering::Greater {
            (d, c)
        } else {
            (c, d)
        };
        let (Some(cmp_lo), Some(cmp_hi)) = (compare_lex_2d(a_lo, c_lo), compare_lex_2d(a_hi, c_hi))
        else {
            return SegmentCrossing2D::Undefined;
        };
        let lo = if cmp_lo == Ordering::Less { c_lo } else { a_lo };
        let hi = if cmp_hi == Ordering::Greater {
            c_hi
        } else {
            a_hi
        };
        return match compare_lex_2d(lo, hi) {
            Some(Ordering::Less) => SegmentCrossing2D::CollinearOverlap,
            Some(Ordering::Equal) => SegmentCrossing2D::Point(lo.clone()),
            Some(Ordering::Greater) => SegmentCrossing2D::Disjoint,
            None => SegmentCrossing2D::Undefined,
        };
    }

    if (o1 != CertifiedSign::Zero && o1 == o2) || (o3 != CertifiedSign::Zero && o3 == o4) {
        return SegmentCrossing2D::Disjoint;
    }

    if o1 == CertifiedSign::Zero {
        return match point_on_segment_2d(c, a, b) {
            Some(true) => SegmentCrossing2D::Point(c.clone()),
            Some(false) => SegmentCrossing2D::Disjoint,
            None => SegmentCrossing2D::Undefined,
        };
    }
    if o2 == CertifiedSign::Zero {
        return match point_on_segment_2d(d, a, b) {
            Some(true) => SegmentCrossing2D::Point(d.clone()),
            Some(false) => SegmentCrossing2D::Disjoint,
            None => SegmentCrossing2D::Undefined,
        };
    }
    if o3 == CertifiedSign::Zero {
        return match point_on_segment_2d(a, c, d) {
            Some(true) => SegmentCrossing2D::Point(a.clone()),
            Some(false) => SegmentCrossing2D::Disjoint,
            None => SegmentCrossing2D::Undefined,
        };
    }
    if o4 == CertifiedSign::Zero {
        return match point_on_segment_2d(b, c, d) {
            Some(true) => SegmentCrossing2D::Point(b.clone()),
            Some(false) => SegmentCrossing2D::Disjoint,
            None => SegmentCrossing2D::Undefined,
        };
    }

    // Proper crossing: construct exact Ssi2D when all four endpoints are Explicit.
    if let (
        IndirectPoint2::Explicit(pa),
        IndirectPoint2::Explicit(pb),
        IndirectPoint2::Explicit(pc),
        IndirectPoint2::Explicit(pd),
    ) = (a, b, c, d)
    {
        if let Some(pt) = IndirectPoint2::ssi(*pa, *pb, *pc, *pd) {
            return SegmentCrossing2D::Point(pt);
        }
        return SegmentCrossing2D::Undefined;
    }

    // When endpoints are already indirect, compute an approximate point on the line intersection.
    let (Some(pa), Some(pb), Some(pc), Some(pd)) = (a.approx(), b.approx(), c.approx(), d.approx())
    else {
        return SegmentCrossing2D::Undefined;
    };
    if let Some(pt) = IndirectPoint2::ssi(pa, pb, pc, pd).and_then(|s| s.approx()) {
        SegmentCrossing2D::Point(IndirectPoint2::Explicit(pt))
    } else {
        SegmentCrossing2D::Undefined
    }
}

/// Exact point-in-polygon classification against a simple closed 2D ring.
pub fn point_in_polygon_2d(p: &IndirectPoint2, ring: &[IndirectPoint2]) -> Option<PointInPolygon> {
    if !p.is_defined() {
        return None;
    }
    for v in ring {
        if !v.is_defined() {
            return None;
        }
    }
    let n = ring.len();
    if n < 3 {
        return Some(PointInPolygon::Outside);
    }
    for i in 0..n {
        if point_on_segment_2d(p, &ring[i], &ring[(i + 1) % n])? {
            return Some(PointInPolygon::OnBoundary);
        }
    }
    let mut inside = false;
    for i in 0..n {
        let v0 = &ring[i];
        let v1 = &ring[(i + 1) % n];
        let s0 = compare_coord_2d(v0, p, 1)?;
        let s1 = compare_coord_2d(v1, p, 1)?;
        let crosses = (s0 != Ordering::Greater
            && s1 == Ordering::Greater
            && orient2d_indirect(v0, v1, p)? == CertifiedSign::Positive)
            || (s0 == Ordering::Greater
                && s1 != Ordering::Greater
                && orient2d_indirect(v0, v1, p)? == CertifiedSign::Negative);
        if crosses {
            inside = !inside;
        }
    }
    Some(if inside {
        PointInPolygon::Inside
    } else {
        PointInPolygon::Outside
    })
}

/// Zero-allocation exact point-on-segment test for explicit `f64` 2D points.
#[inline]
pub fn point_on_segment_explicit(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> bool {
    let (min_x, max_x) = if a[0] <= b[0] {
        (a[0], b[0])
    } else {
        (b[0], a[0])
    };
    let (min_y, max_y) = if a[1] <= b[1] {
        (a[1], b[1])
    } else {
        (b[1], a[1])
    };
    if p[0] < min_x || p[0] > max_x || p[1] < min_y || p[1] > max_y {
        return false;
    }
    orient2d_direct(a, b, p) == CertifiedSign::Zero
}

/// Zero-allocation exact point-in-polygon classification over an iterator of
/// directed explicit `f64` edges `(a, b)` (may span multiple rings for even-odd holes).
#[inline]
pub fn point_in_polygon_explicit_edges(
    p: [f64; 2],
    edges: impl Iterator<Item = ([f64; 2], [f64; 2])>,
) -> PointInPolygon {
    let mut inside = false;
    for (a, b) in edges {
        if point_on_segment_explicit(p, a, b) {
            return PointInPolygon::OnBoundary;
        }
        let a_above = a[1] > p[1];
        let b_above = b[1] > p[1];
        let crosses = (!a_above && b_above && orient2d_direct(a, b, p) == CertifiedSign::Positive)
            || (a_above && !b_above && orient2d_direct(a, b, p) == CertifiedSign::Negative);
        if crosses {
            inside = !inside;
        }
    }
    if inside {
        PointInPolygon::Inside
    } else {
        PointInPolygon::Outside
    }
}

/// Zero-allocation exact point-in-polygon classification for explicit `f64`
/// rings (uses `robust::orient2d` directly without allocating `IndirectPoint2`).
pub fn point_in_polygon_explicit(p: [f64; 2], ring: &[[f64; 2]]) -> PointInPolygon {
    let n = ring.len();
    if n < 3 {
        return PointInPolygon::Outside;
    }
    point_in_polygon_explicit_edges(p, (0..n).map(|i| (ring[i], ring[(i + 1) % n])))
}

// ---------------------------------------------------------------------------
// Comprehensive Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formal::implicit::{
        orient3d as implicit_orient3d, same_point as implicit_same_point, ImplicitPoint, Plane,
    };

    struct Xorshift64(u64);

    impl Xorshift64 {
        fn next_u64(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }

        fn next_unit(&mut self) -> f64 {
            // Deterministic float in [-1.0, 1.0].
            let v = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
            2.0 * v - 1.0
        }

        fn next_scaled(&mut self, scale: f64, shift: [f64; 3]) -> [f64; 3] {
            [
                shift[0] + scale * self.next_unit(),
                shift[1] + scale * self.next_unit(),
                shift[2] + scale * self.next_unit(),
            ]
        }
    }

    fn exp_ssi(p1: [f64; 2], p2: [f64; 2], q1: [f64; 2], q2: [f64; 2]) -> IndirectPoint2 {
        IndirectPoint2::ssi(p1, p2, q1, q2).expect("finite ssi")
    }

    fn exp_lpi(p: [f64; 3], q: [f64; 3], r: [f64; 3], s: [f64; 3], t: [f64; 3]) -> IndirectPoint3 {
        IndirectPoint3::lpi(p, q, r, s, t).expect("finite lpi")
    }

    fn exp_tpi(planes: [[[f64; 3]; 3]; 3]) -> IndirectPoint3 {
        IndirectPoint3::tpi(planes).expect("finite tpi")
    }

    #[test]
    fn explicit_orient3d_matches_robust_and_implicit() {
        let a = [0.0, 0.0, 0.0];
        let b = [1.0, 0.0, 0.0];
        let c = [0.0, 1.0, 0.0];
        let cases = [
            ([0.0, 0.0, 1.0], CertifiedSign::Positive),
            ([0.0, 0.0, -1.0], CertifiedSign::Negative),
            ([0.3, 0.7, 0.0], CertifiedSign::Zero),
        ];
        for (d, expected) in cases {
            assert_eq!(orient3d_direct(a, b, c, d), expected);
            assert_eq!(
                orient3d_indirect(
                    &IndirectPoint3::Explicit(a),
                    &IndirectPoint3::Explicit(b),
                    &IndirectPoint3::Explicit(c),
                    &IndirectPoint3::Explicit(d),
                ),
                Some(expected)
            );
            assert_eq!(
                implicit_orient3d(
                    &ImplicitPoint::Explicit(a),
                    &ImplicitPoint::Explicit(b),
                    &ImplicitPoint::Explicit(c),
                    &ImplicitPoint::Explicit(d),
                ),
                Some(expected)
            );
        }
    }

    #[test]
    fn filter_vs_exact_expansion_agreement_10k_random_and_near_degenerate() {
        let mut rng = Xorshift64(0x9e37_79b9_7f4a_7c15);
        let scales = [1.0e-12, 1.0e-6, 1.0, 1.0e6, 1.0e12]; // H-3: test scale sweep
        let shifts = [
            [0.0, 0.0, 0.0],
            [1.0e9, -1.0e9, 1.0e9],
            [-3.5e6, 2.1e6, 7.9e6],
        ];
        let mut escalated_2d = 0usize;
        let mut escalated_3d = 0usize;

        for iter in 0..3600 {
            let scale = scales[iter % scales.len()];
            let shift = shifts[(iter / scales.len()) % shifts.len()];
            let shift2 = [shift[0], shift[1]];

            // 2D SSI points near collinear / near-concurrent.
            let p1 = [
                shift2[0] + scale * rng.next_unit(),
                shift2[1] + scale * rng.next_unit(),
            ];
            let p2 = [
                p1[0] + scale * (0.5 + 0.5 * rng.next_unit()),
                p1[1] + scale * (0.5 + 0.5 * rng.next_unit()),
            ];
            let q1 = [
                shift2[0] + scale * rng.next_unit(),
                shift2[1] + scale * rng.next_unit(),
            ];
            let q2 = if iter % 3 == 0 {
                // Near-parallel lines to force Stage 1 -> Stage 2/3 escalation.
                let eps = scale * 1.0e-14 * rng.next_unit(); // H-3: dimensionless relative perturbation
                [q1[0] + (p2[0] - p1[0]) + eps, q1[1] + (p2[1] - p1[1]) - eps]
            } else {
                [
                    q1[0] + scale * (0.5 + 0.5 * rng.next_unit()),
                    q1[1] + scale * (0.5 + 0.5 * rng.next_unit()),
                ]
            };
            let ssi_a = exp_ssi(p1, p2, q1, q2);
            let ssi_b = exp_ssi(q1, q2, p1, p2);
            let exp_c = IndirectPoint2::Explicit([
                0.5 * (p1[0] + p2[0]),
                0.5 * (p1[1] + p2[1]) + scale * 1.0e-14 * rng.next_unit(), // H-3: dimensionless relative perturbation
            ]);

            if let IndirectPoint2::Ssi2D(ref data) = ssi_a {
                if data.filter.d.decide().is_none() {
                    escalated_2d += 1;
                }
            }

            let o2_filtered =
                orient2d_indirect_checked(&ssi_a, &exp_c, &IndirectPoint2::Explicit(p1));
            let o2_exact = orient2d_indirect_exact(&ssi_a, &exp_c, &IndirectPoint2::Explicit(p1));
            assert_eq!(o2_filtered, o2_exact);

            if ssi_a.is_defined() {
                assert_eq!(same_point_2d(&ssi_a, &ssi_b), Some(true));
                let dot_filtered =
                    dot_sign_2d(&ssi_a, &exp_c, &ssi_b, &IndirectPoint2::Explicit(p1));
                assert!(dot_filtered.is_some());
            } else {
                assert_eq!(same_point_2d(&ssi_a, &ssi_b), None);
            }

            let inc_filtered = incircle_indirect(
                &IndirectPoint2::Explicit(p1),
                &IndirectPoint2::Explicit(p2),
                &exp_c,
                &ssi_a,
            );
            let inc_exact = incircle_indirect_exact(
                &IndirectPoint2::Explicit(p1),
                &IndirectPoint2::Explicit(p2),
                &exp_c,
                &ssi_a,
            )
            .ok();
            assert_eq!(inc_filtered, inc_exact);

            // 3D LPI & TPI points, including near-parallel and near-coplanar cases.
            let a3 = rng.next_scaled(scale, shift);
            let b3 = rng.next_scaled(scale, shift);
            let r3 = rng.next_scaled(scale, shift);
            let s3 = rng.next_scaled(scale, shift);
            let t3 = rng.next_scaled(scale, shift);
            let lpi = exp_lpi(a3, b3, r3, s3, t3);

            // Place d3 near the plane (r3, s3, t3) to stress Stage 1 -> Stage 2/3.
            let d3 = if iter % 4 == 0 {
                let eps = scale * 1.0e-14 * rng.next_unit(); // H-3: dimensionless relative perturbation
                [
                    0.5 * (r3[0] + s3[0]) + eps,
                    0.5 * (r3[1] + s3[1]) - eps,
                    0.5 * (r3[2] + s3[2]) + eps,
                ]
            } else {
                rng.next_scaled(scale, shift)
            };

            if let IndirectPoint3::Lpi3D(ref data) = lpi {
                if data.filter.d.decide().is_none() {
                    escalated_3d += 1;
                }
            }

            let e_r = IndirectPoint3::Explicit(r3);
            let e_s = IndirectPoint3::Explicit(s3);
            let e_t = IndirectPoint3::Explicit(t3);
            let o3_filtered = orient3d_indirect_checked(&e_r, &e_s, &e_t, &lpi);
            let o3_exact = orient3d_indirect_exact(&e_r, &e_s, &e_t, &lpi);
            assert_eq!(o3_filtered, o3_exact);
            if let Ok(sign) = o3_filtered {
                assert_eq!(sign, CertifiedSign::Zero, "LPI must lie on its plane");
            }

            let e_d = IndirectPoint3::Explicit(d3);
            let o3_d_filtered = orient3d_indirect_checked(&e_r, &e_s, &e_t, &e_d);
            let o3_d_exact = orient3d_indirect_exact(&e_r, &e_s, &e_t, &e_d);
            assert_eq!(o3_d_filtered, o3_d_exact);

            // Every 6th iter test TPI vs LPI/Explicit.
            if iter % 6 == 0 {
                let planes = [
                    [r3, s3, t3],
                    [a3, b3, rng.next_scaled(scale, shift)],
                    [a3, r3, rng.next_scaled(scale, shift)],
                ];
                let tpi = exp_tpi(planes);
                let o3_tpi_f = orient3d_indirect_checked(&e_r, &e_s, &e_t, &tpi);
                let o3_tpi_e = orient3d_indirect_exact(&e_r, &e_s, &e_t, &tpi);
                let o3_tpi_unpiv = orient3d_indirect_exact_unpivoted(&e_r, &e_s, &e_t, &tpi);
                assert_eq!(o3_tpi_f, o3_tpi_e);
                assert_eq!(o3_tpi_f, o3_tpi_unpiv);
                if let Ok(sign) = o3_tpi_f {
                    assert_eq!(sign, CertifiedSign::Zero, "TPI must lie on plane 0");
                }
            }
        }
        assert!(
            escalated_2d > 0 && escalated_3d > 0,
            "near-degenerate generator must exercise filter escalation"
        );
    }

    #[test]
    fn non_dyadic_one_ulp_sensitivity_lpi_and_tpi() {
        // Plane z = 3y; two distinct lines meet it at exact (0, 1/3, 1).
        let r = [0.0, 0.0, 0.0];
        let s = [1.0, 0.0, 0.0];
        let t = [0.0, 1.0, 3.0];
        let lpi1 = exp_lpi([0.0, 0.0, 1.0], [0.0, 1.0, 1.0], r, s, t);
        let lpi2 = exp_lpi([-1.0, 0.0, 1.0], [5.0, 2.0, 1.0], r, s, t);
        assert_eq!(same_point_3d(&lpi1, &lpi2), Some(true));

        // Nudging one endpoint by 1 ULP breaks exact equality.
        let nudged = exp_lpi(
            [-1.0, 0.0, 1.0],
            [5.0, 2.0, f64::from_bits(1.0_f64.to_bits() + 1)],
            r,
            s,
            t,
        );
        assert_eq!(same_point_3d(&lpi1, &nudged), Some(false));

        // TPI equals LPI on its line.
        let px = [
            [1.0 / 3.0, 0.0, 0.0],
            [1.0 / 3.0, 1.0, 0.0],
            [1.0 / 3.0, 0.0, 1.0],
        ];
        let pz = [r, s, t];
        let p_z1 = [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]];
        let tpi = exp_tpi([px, pz, p_z1]);
        let lpi_line = exp_lpi([1.0 / 3.0, 0.0, 1.0], [1.0 / 3.0, 1.0, 1.0], r, s, t);
        assert!(tpi.is_defined() && lpi_line.is_defined());
        assert_eq!(same_point_3d(&tpi, &lpi_line), Some(true));

        // Match crate::formal::implicit::orient3d across positive, negative, zero, and 1-ULP planes.
        let imp_plane = Plane::through(r, s, t);
        let imp_lpi = ImplicitPoint::lpi([0.0, 0.0, 1.0], [0.0, 1.0, 1.0], imp_plane);
        let z_up = f64::from_bits(1.0_f64.to_bits() + 1);
        let z_dn = f64::from_bits(1.0_f64.to_bits() - 1);
        for z_test in [1.0, z_up, z_dn] {
            let a = [0.0, 0.0, z_test];
            let b = [1.0, 0.0, z_test];
            let c = [0.0, 1.0, z_test];
            let got = orient3d_indirect(
                &IndirectPoint3::Explicit(a),
                &IndirectPoint3::Explicit(b),
                &IndirectPoint3::Explicit(c),
                &lpi1,
            );
            let want = implicit_orient3d(
                &ImplicitPoint::Explicit(a),
                &ImplicitPoint::Explicit(b),
                &ImplicitPoint::Explicit(c),
                &imp_lpi,
            );
            assert_eq!(got, want);
            assert_eq!(implicit_same_point(&imp_lpi, &imp_lpi), Some(true));
        }
    }

    #[test]
    fn rigid_translation_invariance_and_point_in_polygon() {
        let base = [1.0e7, -1.0e7];
        let step = 2.0_f64.powi(-20);
        let ring_exp = [
            [base[0], base[1]],
            [base[0] + 4.0 * step, base[1]],
            [base[0] + 4.0 * step, base[1] + 4.0 * step],
            [base[0] + 2.0 * step, base[1] + 2.0 * step],
            [base[0], base[1] + 4.0 * step],
        ];
        let ring_ind: Vec<IndirectPoint2> = ring_exp
            .iter()
            .copied()
            .map(IndirectPoint2::Explicit)
            .collect();

        // Inside point, horizontal-ray-through-vertex point, and boundary point.
        let p_in = [base[0] + step, base[1] + 2.0 * step];
        let p_out = [base[0] + 2.0 * step, base[1] + 3.0 * step];
        let p_bnd = [base[0] + 3.0 * step, base[1] + 3.0 * step];
        let p_horz_edge = [base[0] + 2.0 * step, base[1]];

        assert_eq!(
            point_in_polygon_explicit(p_in, &ring_exp),
            PointInPolygon::Inside
        );
        assert_eq!(
            point_in_polygon_2d(&IndirectPoint2::Explicit(p_in), &ring_ind),
            Some(PointInPolygon::Inside)
        );
        assert_eq!(
            point_in_polygon_explicit(p_out, &ring_exp),
            PointInPolygon::Outside
        );
        assert_eq!(
            point_in_polygon_2d(&IndirectPoint2::Explicit(p_out), &ring_ind),
            Some(PointInPolygon::Outside)
        );
        assert_eq!(
            point_in_polygon_explicit(p_bnd, &ring_exp),
            PointInPolygon::OnBoundary
        );
        assert_eq!(
            point_in_polygon_explicit(p_horz_edge, &ring_exp),
            PointInPolygon::OnBoundary
        );

        // Indirect Ssi2D intersection at (base + 2*step, base + step) is strictly inside.
        let ssi_in = exp_ssi(
            [base[0], base[1]],
            [base[0] + 4.0 * step, base[1] + 2.0 * step],
            [base[0] + 2.0 * step, base[1] - step],
            [base[0] + 2.0 * step, base[1] + 3.0 * step],
        );
        assert_eq!(
            point_in_polygon_2d(&ssi_in, &ring_ind),
            Some(PointInPolygon::Inside)
        );
    }

    #[test]
    fn undefined_and_degenerate_guards() {
        // Parallel 2D lines.
        let par2 = exp_ssi([0.0, 0.0], [1.0, 1.0], [0.0, 1.0], [2.0, 3.0]);
        assert!(!par2.is_defined());
        assert!(par2.approx().is_none());
        assert_eq!(
            orient2d_indirect_checked(
                &par2,
                &IndirectPoint2::Explicit([0.0, 0.0]),
                &IndirectPoint2::Explicit([1.0, 0.0])
            ),
            Err(PredicateError::UndefinedPoint)
        );
        assert_eq!(
            segment_crossing_2d(&par2, &IndirectPoint2::Explicit([1.0, 0.0]), &par2, &par2),
            SegmentCrossing2D::Undefined
        );

        // Parallel line and plane.
        let par_lpi = exp_lpi(
            [0.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
        );
        assert!(!par_lpi.is_defined());
        assert!(par_lpi.approx().is_none());
        assert_eq!(
            orient3d_indirect_checked(
                &par_lpi,
                &IndirectPoint3::Explicit([0.0, 0.0, 0.0]),
                &IndirectPoint3::Explicit([1.0, 0.0, 0.0]),
                &IndirectPoint3::Explicit([0.0, 1.0, 0.0]),
            ),
            Err(PredicateError::UndefinedPoint)
        );

        // Two parallel planes in TPI.
        let par_tpi = exp_tpi([
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]],
            [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        ]);
        assert!(!par_tpi.is_defined());
        assert!(par_tpi.approx().is_none());
    }

    #[test]
    fn extreme_scale_overflow_and_underflow_guards() {
        const EXTREME_SCALES: [f64; 2] = [1.0e150, 1.0e-150]; // H-3: extreme-scale test sweep
        for s in EXTREME_SCALES {
            let ssi = exp_ssi([0.0, 0.0], [s, s], [0.0, s], [s, 0.0]);
            assert!(ssi.is_defined());
            let mid = IndirectPoint2::Explicit([0.5 * s, 0.5 * s]);
            assert_eq!(same_point_2d(&ssi, &mid), Some(true));
            assert_eq!(
                orient2d_indirect(
                    &IndirectPoint2::Explicit([0.0, 0.0]),
                    &IndirectPoint2::Explicit([s, s]),
                    &ssi
                ),
                Some(CertifiedSign::Zero)
            );
            assert_eq!(
                orient2d_indirect(
                    &IndirectPoint2::Explicit([0.0, 0.0]),
                    &IndirectPoint2::Explicit([s, 0.0]),
                    &ssi
                ),
                Some(CertifiedSign::Positive)
            );

            let lpi = exp_lpi(
                [0.5 * s, 0.5 * s, -s],
                [0.5 * s, 0.5 * s, s],
                [0.0, 0.0, 0.0],
                [s, 0.0, 0.0],
                [0.0, s, 0.0],
            );
            assert!(lpi.is_defined());
            assert_eq!(
                same_point_3d(&lpi, &IndirectPoint3::Explicit([0.5 * s, 0.5 * s, 0.0])),
                Some(true)
            );
            assert_eq!(
                orient3d_indirect(
                    &IndirectPoint3::Explicit([0.0, 0.0, 0.0]),
                    &IndirectPoint3::Explicit([s, 0.0, 0.0]),
                    &IndirectPoint3::Explicit([0.0, s, 0.0]),
                    &IndirectPoint3::Explicit([0.0, 0.0, s]),
                ),
                Some(CertifiedSign::Positive)
            );
        }

        // Extreme exponent dynamic range resolves cleanly via Dyadic Stage 3;
        // non-finite inputs fail closed with OutOfEnvelope.
        let huge = exp_ssi([0.0, 0.0], [1.0e290, 0.0], [0.0, 1.0e-20], [1.0, 1.0]); // H-3: dynamic-range test coordinate
        let res_collinear = orient2d_indirect_checked(
            &huge,
            &IndirectPoint2::Explicit([0.0, 0.0]),
            &IndirectPoint2::Explicit([1.0, 0.0]),
        );
        assert_eq!(res_collinear, Ok(CertifiedSign::Zero));
        let res_above = orient2d_indirect_checked(
            &huge,
            &IndirectPoint2::Explicit([0.0, 0.0]),
            &IndirectPoint2::Explicit([0.0, 1.0]),
        );
        assert_eq!(res_above, Ok(CertifiedSign::Positive));
        assert_eq!(
            orient2d_indirect_checked(
                &IndirectPoint2::Explicit([f64::NAN, 0.0]),
                &IndirectPoint2::Explicit([0.0, 0.0]),
                &IndirectPoint2::Explicit([1.0, 0.0]),
            ),
            Err(PredicateError::OutOfEnvelope)
        );
        assert_eq!(
            orient3d_indirect_checked(
                &IndirectPoint3::Explicit([f64::INFINITY, 0.0, 0.0]),
                &IndirectPoint3::Explicit([0.0, 0.0, 0.0]),
                &IndirectPoint3::Explicit([1.0, 0.0, 0.0]),
                &IndirectPoint3::Explicit([0.0, 1.0, 0.0]),
            ),
            Err(PredicateError::OutOfEnvelope)
        );
    }

    #[test]
    fn high_degree_four_tpi_and_four_ssi_exactness() {
        // Four Tpi3Ds (degree 39) forming a coplanar quad on z = 1 (with one perturbed by 1 ULP).
        let pz1 = [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]];
        let px0 = [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let px1 = [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 0.0, 1.0]];
        let py0 = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let py1 = [[0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 1.0]];
        let t0 = exp_tpi([pz1, px0, py0]);
        let t1 = exp_tpi([pz1, px1, py0]);
        let t2 = exp_tpi([pz1, px0, py1]);
        let t3 = exp_tpi([pz1, px1, py1]);
        assert_eq!(
            orient3d_indirect_checked(&t0, &t1, &t2, &t3),
            Ok(CertifiedSign::Zero)
        );

        let z_up = f64::from_bits(1.0_f64.to_bits() + 1);
        let pz_up = [[0.0, 0.0, z_up], [1.0, 0.0, z_up], [0.0, 1.0, z_up]];
        let t3_up = exp_tpi([pz_up, px1, py1]);
        assert_eq!(
            orient3d_indirect_checked(&t0, &t1, &t2, &t3_up),
            Ok(CertifiedSign::Positive)
        );

        // Four Ssi2Ds (degree 24) on the unit circle: (1,0), (0,1), (-1,0), (0,-1).
        let s0 = exp_ssi([1.0, -1.0], [1.0, 1.0], [0.0, 0.0], [2.0, 0.0]);
        let s1 = exp_ssi([-1.0, 1.0], [1.0, 1.0], [0.0, 0.0], [0.0, 2.0]);
        let s2 = exp_ssi([-1.0, -1.0], [-1.0, 1.0], [-2.0, 0.0], [0.0, 0.0]);
        let s3 = exp_ssi([-1.0, -1.0], [1.0, -1.0], [0.0, -2.0], [0.0, 0.0]);
        assert_eq!(
            incircle_indirect(&s0, &s1, &s2, &s3),
            Some(CertifiedSign::Zero)
        );

        // Perturb s3 inward by 1 ULP -> Positive (inside).
        let y_in = f64::from_bits((-1.0_f64).to_bits() - 1);
        let s3_in = exp_ssi([-1.0, y_in], [1.0, y_in], [0.0, -2.0], [0.0, 0.0]);
        assert_eq!(
            incircle_indirect(&s0, &s1, &s2, &s3_in),
            Some(CertifiedSign::Positive)
        );
    }

    #[test]
    fn segment_crossing_2d_covers_all_configurations() {
        let a = IndirectPoint2::Explicit([0.0, 0.0]);
        let b = IndirectPoint2::Explicit([2.0, 0.0]);
        let c = IndirectPoint2::Explicit([1.0, -1.0]);
        let d = IndirectPoint2::Explicit([1.0, 1.0]);
        match segment_crossing_2d(&a, &b, &c, &d) {
            SegmentCrossing2D::Point(pt) => {
                assert_eq!(
                    same_point_2d(&pt, &IndirectPoint2::Explicit([1.0, 0.0])),
                    Some(true)
                );
            }
            other => panic!("expected Point, got {other:?}"),
        }

        let e = IndirectPoint2::Explicit([1.0, 0.0]);
        let f = IndirectPoint2::Explicit([3.0, 0.0]);
        assert_eq!(
            segment_crossing_2d(&a, &b, &e, &f),
            SegmentCrossing2D::CollinearOverlap
        );
        assert_eq!(
            segment_crossing_2d(
                &a,
                &b,
                &IndirectPoint2::Explicit([0.0, 1.0]),
                &IndirectPoint2::Explicit([2.0, 1.0]),
            ),
            SegmentCrossing2D::Disjoint
        );
    }
}
