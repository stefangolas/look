#![deny(clippy::unwrap_used)]
//! LP-ADM-2N1-HOMOGENEOUS-NETS (primitives A and B, the per-patch normal
//! fields, and the corrected section 6 early exit) — the exact homogeneous pair
//! polynomial and its derivative nets.
//!
//! Chain: ... 2J -> 2K -> 2L -> 2M -> **2N1 (this)**. The owner spec **2N —
//! Certified Pair Contact by Characteristic Seeding and Tangent-Tube
//! Continuation** (2026-09-17, superseding 2M and 2L's axis-chart discovery)
//! makes the exact pair polynomial the primary object. This leaf lands the
//! algebra the later 2N packets solve against; it is additive and inert, and no
//! solver behavior changes.
//!
//! # Primitive A — the exact homogeneous pair polynomial (spec section 2)
//!
//! For a rational patch `X = A / W` (numerator net `A : [0,1]^2 -> R^3`,
//! positive weight net `W`), the contact equation `X_p = X_q` clears exactly to
//!
//! ```text
//! F(u, v, s, t) = N_p(u, v) W_q(s, t) - N_q(s, t) W_p(u, v) : R^4 -> R^3
//! ```
//!
//! (the packet's `F = N_p W_q - N_q W_p`). In the tensor-Bernstein basis this is
//! one coefficient tensor per component, Lemma 2.3:
//!
//! ```text
//! C_i[a, b, c, d] = phat_i[a, b] wq[c, d] - qhat_i[c, d] wp[a, b],
//! ```
//!
//! of multidegree `(d_p, d_p, d_q, d_q)` — `256` coefficients per component for
//! bicubic. Theorem 2.2 is cited, not re-proven: under H0 the zero sets and the
//! rank of `F` coincide with those of `G = P_p - P_q` on the domain. The
//! numerator and weight grids come from the landed `TensorBernsteinPatch`
//! admission substrate ([`RationalPatch::from_tensor_patch`]).
//!
//! # Primitive B — derivative nets (spec section 3)
//!
//! The first partials and the second-derivative Hessian net are assembled by
//! exact forward differences on the coefficient tensor,
//! `D_j = n (C_{j+1} - C_j)` on the differentiated axis, with the outward
//! rounding confined to the coefficient arithmetic. First partials have
//! multidegree `(2, 3, 3, 3)` etc. for bicubic (spec section 3); the Hessian has
//! the sixteen second-partial tensors. Both are cached once per pair (spec
//! section 18: `O(N_F)` objects) in [`HomogeneousPair`].
//!
//! The section 3.3 centered form is the mean-value enclosure
//! `F(x) in F(c) + J(cell) (x - c)`; [`HomogeneousPair::centered_intersection`]
//! intersects it with the direct Bernstein hull. Both enclose the exact range
//! over the cell, so the intersection is certificate-valid.
//!
//! # The corrected section 6 early exit
//!
//! The same-side normal-cone half-space test is REFUTED (the same-side bump
//! pair and the orientation-flip pair are negative fixtures) and is NOT
//! implemented. The criterion is the owner's determinant criterion: there is a
//! direction `d` with
//!
//! ```text
//! det[d, m, m'] != 0   for all m in N_p(K), m' in N_q(K),
//! ```
//!
//! implemented as ONE outward-rounded sign check on the exact Bernstein
//! coefficient hull of the bilinear product `d . (m x m')` over the cell. Both
//! normal fields are Bernstein ([`RationalPatch::normal_field`]), and the
//! product net's coefficient at the index `(a, b, c, d)` is exactly
//! `d . (m_p[a, b] x m_q[c, d])` because the two fields live on disjoint
//! parameter pairs. A sign-definite coefficient hull certifies `det != 0`
//! everywhere on the cell. Failure of the test proves nothing: the cell proceeds
//! to the full critical solve (2N2).
//!
//! # Determinism and outward rounding
//!
//! Coefficient assembly, forward differences, restriction, and the hull sign
//! predicate are all deterministic; the sign predicate is outward-rounded.
//! Identical input gives identical nets and signs.

use truck_certified::construct::patches::TensorBernsteinPatch;

use crate::atlas::contract::{interval_add, next_down, next_up};

/// A closed interval `[lo, hi]`, `lo <= hi`.
pub type Interval = [f64; 2];

/// The relative outward pad of the coefficient-hull sign predicate, as a
/// multiple of `EPSILON` (the landed `implicit2d`/`bspline` `HULL_PAD`
/// precedent; sized to absorb the `f64` rounding of the Bernstein products).
const HULL_PAD: f64 = 64.0 * f64::EPSILON;

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers.
// ---------------------------------------------------------------------------

fn iv_sub(a: Interval, b: Interval) -> Interval {
    let lo = a[0] - b[1];
    let hi = a[1] - b[0];
    if !lo.is_finite() || !hi.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    [next_down(lo), next_up(hi)]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    if products.iter().any(|product| !product.is_finite()) {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

/// The intersection of two enclosures of the same quantity. Both arguments
/// contain the range, so the intersection does too; the empty (rounding-only)
/// case falls back to `a`, which is still a sound enclosure.
fn iv_intersect(a: Interval, b: Interval) -> Interval {
    let lo = a[0].max(b[0]);
    let hi = a[1].min(b[1]);
    if lo <= hi { [lo, hi] } else { a }
}

fn iv_mid(a: Interval) -> f64 {
    0.5 * (a[0] + a[1])
}

fn degenerate(x: f64) -> Interval {
    [x, x]
}

// ---------------------------------------------------------------------------
// The Bernstein basis.
// ---------------------------------------------------------------------------

/// The binomial coefficient `C(n, k)` in `f64` (`0` for `k > n`). The degrees
/// are bounded by the patch bidegrees, so the product is exact in `f64` for the
/// small degrees the atlas carries.
fn binom(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.0;
    }
    let k = k.min(n - k);
    let mut result = 1.0;
    for i in 0..k {
        result = result * (n - i) as f64 / (i + 1) as f64;
    }
    result
}

/// The Bernstein basis polynomial `B_i^n(t)`.
fn bern(n: usize, i: usize, t: f64) -> f64 {
    binom(n, i) * t.powi(i as i32) * (1.0 - t).powi((n - i) as i32)
}

/// The 1-D Bernstein evaluation `sum_i B_i^n(t) c_i`.
fn eval_1d(c: &[f64], t: f64) -> f64 {
    let n = c.len().saturating_sub(1);
    (0..=n).map(|i| bern(n, i, t) * c[i]).sum()
}

/// The exact de Casteljau split of a 1-D Bernstein net at `t`: the
/// restrictions to `[0, t]` and `[t, 1]`, each of the same degree.
fn split_1d(c: &[f64], t: f64) -> (Vec<f64>, Vec<f64>) {
    let n = c.len().saturating_sub(1);
    let mut work = c.to_vec();
    let mut left = vec![0.0; n + 1];
    let mut right = vec![0.0; n + 1];
    left[0] = work[0];
    right[n] = work[n];
    for level in 1..=n {
        for i in 0..=(n - level) {
            work[i] = (1.0 - t) * work[i] + t * work[i + 1];
        }
        left[level] = work[0];
        right[n - level] = work[n - level];
    }
    (left, right)
}

/// The exact restriction of a 1-D Bernstein net to `[a, b]` (the coefficients
/// of the same degree over `[a, b]`). A degenerate interval returns the constant
/// net at the sampled value; a full interval returns the net unchanged.
fn restrict_1d(c: &[f64], a: f64, b: f64) -> Vec<f64> {
    let n = c.len().saturating_sub(1);
    if n == 0 {
        return vec![c[0]];
    }
    let a = a.clamp(0.0, 1.0);
    let b = b.clamp(0.0, 1.0);
    if b <= a {
        return vec![eval_1d(c, a); n + 1];
    }
    let (_, right) = split_1d(c, a);
    if b >= 1.0 {
        return right;
    }
    let t = (b - a) / (1.0 - a);
    let (left, _) = split_1d(&right, t);
    left
}

// ---------------------------------------------------------------------------
// Scalar and vector bivariate Bernstein nets over the unit square.
// ---------------------------------------------------------------------------

/// A scalar bivariate Bernstein net over `[0, 1]^2`, bidegree `(p, q)`, row-major
/// (`u` outer, `v` inner), length `(p + 1) (q + 1)`.
#[derive(Debug, Clone, PartialEq)]
pub struct ScalarNet {
    degree: (usize, usize),
    coeffs: Vec<f64>,
}

impl ScalarNet {
    /// Builds a scalar net, refusing a ragged grid or a non-finite coefficient.
    pub fn try_new(degree: (usize, usize), coeffs: Vec<f64>) -> Option<Self> {
        if coeffs.len() != (degree.0 + 1) * (degree.1 + 1) || !coeffs.iter().all(|c| c.is_finite())
        {
            return None;
        }
        Some(ScalarNet { degree, coeffs })
    }

    /// The bidegree `(p, q)`.
    pub fn degrees(&self) -> (usize, usize) {
        self.degree
    }

    /// The coefficient at index `(i, j)` (`0` out of range).
    pub fn coeff(&self, i: usize, j: usize) -> f64 {
        let stride = self.degree.1 + 1;
        self.coeffs.get(i * stride + j).copied().unwrap_or(0.0)
    }

    /// The row-major coefficient grid.
    pub fn coeffs(&self) -> &[f64] {
        &self.coeffs
    }

    /// The exact Bernstein evaluation at `(u, v)`.
    pub fn eval(&self, u: f64, v: f64) -> f64 {
        let (p, q) = self.degree;
        let mut acc = 0.0;
        for i in 0..=p {
            let bu = bern(p, i, u);
            for j in 0..=q {
                acc += bu * bern(q, j, v) * self.coeff(i, j);
            }
        }
        acc
    }

    /// The axis hull `(min, max)` of the coefficients (the convex-hull
    /// enclosure of the net over the whole square).
    pub fn hull(&self) -> (f64, f64) {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for value in &self.coeffs {
            lo = lo.min(*value);
            hi = hi.max(*value);
        }
        (lo, hi)
    }

    /// The first partial `d/du`, bidegree `(p - 1, q)` (exact forward
    /// differences; an all-zero net of degree `0` for a `u`-constant net).
    pub fn derivative_u(&self) -> ScalarNet {
        let (p, q) = self.degree;
        let stride = q + 1;
        if p == 0 {
            return ScalarNet {
                degree: (0, q),
                coeffs: vec![0.0; q + 1],
            };
        }
        let scale = p as f64;
        let mut out = vec![0.0; p * stride];
        for i in 0..p {
            for j in 0..=q {
                out[i * stride + j] = scale * (self.coeff(i + 1, j) - self.coeff(i, j));
            }
        }
        ScalarNet {
            degree: (p - 1, q),
            coeffs: out,
        }
    }

    /// The first partial `d/dv`, bidegree `(p, q - 1)`.
    pub fn derivative_v(&self) -> ScalarNet {
        let (p, q) = self.degree;
        if q == 0 {
            return ScalarNet {
                degree: (p, 0),
                coeffs: vec![0.0; p + 1],
            };
        }
        let scale = q as f64;
        let mut out = vec![0.0; (p + 1) * q];
        for i in 0..=p {
            for j in 0..q {
                out[i * q + j] = scale * (self.coeff(i, j + 1) - self.coeff(i, j));
            }
        }
        ScalarNet {
            degree: (p, q - 1),
            coeffs: out,
        }
    }

    /// The exact Bernstein product of two scalar nets, bidegree `(p1 + p2,
    /// q1 + q2)`. The coefficient formula is the tensor product of the 1-D
    /// product weights, so the two-parameter convolution factors.
    pub fn mul(&self, other: &ScalarNet) -> ScalarNet {
        let (p1, q1) = self.degree;
        let (p2, q2) = other.degree;
        let (p, q) = (p1 + p2, q1 + q2);
        let mut out = vec![0.0; (p + 1) * (q + 1)];
        for i1 in 0..=p1 {
            for i2 in 0..=p2 {
                let a = i1 + i2;
                let wu = binom(p1, i1) * binom(p2, i2) / binom(p, a);
                for j1 in 0..=q1 {
                    for j2 in 0..=q2 {
                        let b = j1 + j2;
                        let wv = binom(q1, j1) * binom(q2, j2) / binom(q, b);
                        out[a * (q + 1) + b] += wu * wv * self.coeff(i1, j1) * other.coeff(i2, j2);
                    }
                }
            }
        }
        ScalarNet {
            degree: (p, q),
            coeffs: out,
        }
    }

    /// The difference of two same-bidegree scalar nets.
    pub fn sub(&self, other: &ScalarNet) -> ScalarNet {
        debug_assert_eq!(self.degree, other.degree);
        let coeffs = self
            .coeffs
            .iter()
            .zip(other.coeffs.iter())
            .map(|(a, b)| a - b)
            .collect();
        ScalarNet {
            degree: self.degree,
            coeffs,
        }
    }

    /// The exact restriction to the parameter rectangle `u x v`, same bidegree.
    pub fn restrict(&self, u: Interval, v: Interval) -> ScalarNet {
        let (p, q) = self.degree;
        let stride = q + 1;
        let mut tmp = vec![0.0; (p + 1) * stride];
        for j in 0..=q {
            let column: Vec<f64> = (0..=p).map(|i| self.coeff(i, j)).collect();
            let restricted = restrict_1d(&column, u[0], u[1]);
            for i in 0..=p {
                tmp[i * stride + j] = restricted[i];
            }
        }
        let mut out = vec![0.0; (p + 1) * stride];
        for i in 0..=p {
            let row: Vec<f64> = (0..=q).map(|j| tmp[i * stride + j]).collect();
            let restricted = restrict_1d(&row, v[0], v[1]);
            for j in 0..=q {
                out[i * stride + j] = restricted[j];
            }
        }
        ScalarNet {
            degree: self.degree,
            coeffs: out,
        }
    }
}

/// An `R^3`-valued bivariate Bernstein net over `[0, 1]^2`, same layout as
/// [`ScalarNet`].
#[derive(Debug, Clone, PartialEq)]
pub struct VectorNet {
    degree: (usize, usize),
    coeffs: Vec<[f64; 3]>,
}

impl VectorNet {
    /// Builds a vector net, refusing a ragged grid or a non-finite coordinate.
    pub fn try_new(degree: (usize, usize), coeffs: Vec<[f64; 3]>) -> Option<Self> {
        if coeffs.len() != (degree.0 + 1) * (degree.1 + 1)
            || !coeffs.iter().all(|c| c.iter().all(|x| x.is_finite()))
        {
            return None;
        }
        Some(VectorNet { degree, coeffs })
    }

    /// The bidegree `(p, q)`.
    pub fn degrees(&self) -> (usize, usize) {
        self.degree
    }

    /// The coefficient at index `(i, j)` (the origin out of range).
    pub fn coeff(&self, i: usize, j: usize) -> [f64; 3] {
        let stride = self.degree.1 + 1;
        self.coeffs.get(i * stride + j).copied().unwrap_or([0.0; 3])
    }

    /// The row-major coefficient grid.
    pub fn coeffs(&self) -> &[[f64; 3]] {
        &self.coeffs
    }

    /// The scalar net of component `axis` (`0..3`), same bidegree.
    pub fn component(&self, axis: usize) -> ScalarNet {
        ScalarNet {
            degree: self.degree,
            coeffs: self.coeffs.iter().map(|c| c[axis]).collect(),
        }
    }

    /// The exact Bernstein evaluation at `(u, v)`.
    pub fn eval(&self, u: f64, v: f64) -> [f64; 3] {
        let (p, q) = self.degree;
        let mut acc = [0.0; 3];
        for i in 0..=p {
            let bu = bern(p, i, u);
            for j in 0..=q {
                let basis = bu * bern(q, j, v);
                let c = self.coeff(i, j);
                for axis in 0..3 {
                    acc[axis] += basis * c[axis];
                }
            }
        }
        acc
    }

    /// The per-component axis hull of the coefficients.
    pub fn hull(&self) -> [Interval; 3] {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for c in &self.coeffs {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(c[axis]);
                hi[axis] = hi[axis].max(c[axis]);
            }
        }
        [[lo[0], hi[0]], [lo[1], hi[1]], [lo[2], hi[2]]]
    }

    /// The first partial `d/du` of every component, bidegree `(p - 1, q)`.
    pub fn derivative_u(&self) -> VectorNet {
        let (p, q) = self.degree;
        if p == 0 {
            return VectorNet {
                degree: (0, q),
                coeffs: vec![[0.0; 3]; q + 1],
            };
        }
        let stride = q + 1;
        let scale = p as f64;
        let mut out = vec![[0.0; 3]; p * stride];
        for i in 0..p {
            for j in 0..=q {
                let a = self.coeff(i, j);
                let b = self.coeff(i + 1, j);
                out[i * stride + j] = [
                    scale * (b[0] - a[0]),
                    scale * (b[1] - a[1]),
                    scale * (b[2] - a[2]),
                ];
            }
        }
        VectorNet {
            degree: (p - 1, q),
            coeffs: out,
        }
    }

    /// The first partial `d/dv` of every component, bidegree `(p, q - 1)`.
    pub fn derivative_v(&self) -> VectorNet {
        let (p, q) = self.degree;
        if q == 0 {
            return VectorNet {
                degree: (p, 0),
                coeffs: vec![[0.0; 3]; p + 1],
            };
        }
        let scale = q as f64;
        let mut out = vec![[0.0; 3]; (p + 1) * q];
        for i in 0..=p {
            for j in 0..q {
                let a = self.coeff(i, j);
                let b = self.coeff(i, j + 1);
                out[i * q + j] = [
                    scale * (b[0] - a[0]),
                    scale * (b[1] - a[1]),
                    scale * (b[2] - a[2]),
                ];
            }
        }
        VectorNet {
            degree: (p, q - 1),
            coeffs: out,
        }
    }

    /// The component-wise difference of two same-bidegree vector nets.
    pub fn sub(&self, other: &VectorNet) -> VectorNet {
        debug_assert_eq!(self.degree, other.degree);
        let coeffs = self
            .coeffs
            .iter()
            .zip(other.coeffs.iter())
            .map(|(a, b)| [a[0] - b[0], a[1] - b[1], a[2] - b[2]])
            .collect();
        VectorNet {
            degree: self.degree,
            coeffs,
        }
    }

    /// The exact scalar-multiple vector net: `s * self`, bidegree
    /// `(p1 + p2, q1 + q2)`.
    pub fn mul_scalar(&self, s: &ScalarNet) -> VectorNet {
        let degree = (self.degree.0 + s.degree.0, self.degree.1 + s.degree.1);
        let mut coeffs = vec![[0.0; 3]; (degree.0 + 1) * (degree.1 + 1)];
        for axis in 0..3 {
            let product = s.mul(&self.component(axis));
            for (slot, value) in coeffs.iter_mut().enumerate() {
                value[axis] = product.coeffs()[slot];
            }
        }
        VectorNet { degree, coeffs }
    }

    /// The exact Bernstein cross product `self x other`, bidegree
    /// `(p1 + p2, q1 + q2)`.
    pub fn cross(&self, other: &VectorNet) -> VectorNet {
        let x = self
            .component(1)
            .mul(&other.component(2))
            .sub(&self.component(2).mul(&other.component(1)));
        let y = self
            .component(2)
            .mul(&other.component(0))
            .sub(&self.component(0).mul(&other.component(2)));
        let z = self
            .component(0)
            .mul(&other.component(1))
            .sub(&self.component(1).mul(&other.component(0)));
        let degree = x.degrees();
        let mut coeffs = vec![[0.0; 3]; (degree.0 + 1) * (degree.1 + 1)];
        for (slot, value) in coeffs.iter_mut().enumerate() {
            *value = [x.coeffs()[slot], y.coeffs()[slot], z.coeffs()[slot]];
        }
        VectorNet { degree, coeffs }
    }

    /// The exact restriction to the parameter rectangle `u x v`, same bidegree.
    pub fn restrict(&self, u: Interval, v: Interval) -> VectorNet {
        let mut coeffs = vec![[0.0; 3]; self.coeffs.len()];
        for axis in 0..3 {
            let restricted = self.component(axis).restrict(u, v);
            for (slot, value) in coeffs.iter_mut().enumerate() {
                value[axis] = restricted.coeffs()[slot];
            }
        }
        VectorNet {
            degree: self.degree,
            coeffs,
        }
    }
}

// ---------------------------------------------------------------------------
// The rational patch and its normal field.
// ---------------------------------------------------------------------------

/// A rational surface patch `X = A / W` over the unit square: a numerator net
/// `A : [0,1]^2 -> R^3` and a strictly positive weight net `W`. The weight
/// positivity is the landed `TensorBernsteinPatch` admission bracket.
#[derive(Debug, Clone, PartialEq)]
pub struct RationalPatch {
    numerator: VectorNet,
    weights: ScalarNet,
}

impl RationalPatch {
    /// Builds a rational patch from aligned numerator and weight nets. The
    /// weight coefficient hull must be strictly positive (the admission
    /// bracket); a non-positive or malformed net refuses.
    pub fn try_new(numerator: VectorNet, weights: ScalarNet) -> Option<Self> {
        if numerator.degrees() != weights.degrees() {
            return None;
        }
        let (lo, hi) = weights.hull();
        if !(lo > 0.0) || !hi.is_finite() {
            return None;
        }
        Some(RationalPatch { numerator, weights })
    }

    /// Adapts the landed `TensorBernsteinPatch` admission substrate: its
    /// numerator and weight grids are the exact Bernstein nets of primitive A.
    pub fn from_tensor_patch(patch: &TensorBernsteinPatch) -> Option<Self> {
        let degree = patch.degree();
        let numerator: Vec<[f64; 3]> = patch.numerator().iter().flatten().copied().collect();
        let weights: Vec<f64> = patch.weights().iter().flatten().copied().collect();
        let numerator = VectorNet::try_new(degree, numerator)?;
        let weights = ScalarNet::try_new(degree, weights)?;
        RationalPatch::try_new(numerator, weights)
    }

    /// The numerator net `A`.
    pub fn numerator(&self) -> &VectorNet {
        &self.numerator
    }

    /// The weight net `W`.
    pub fn weights(&self) -> &ScalarNet {
        &self.weights
    }

    /// The unnormalized rational normal field
    ///
    /// ```text
    /// m = (A_u W - A W_u) x (A_v W - A W_v),
    /// ```
    ///
    /// whose direction is the surface normal (`X_u x X_v = m / W^3`, and `W > 0`
    /// preserves the direction). Bernstein by construction, so the section 6
    /// product net is exact.
    pub fn normal_field(&self) -> VectorNet {
        let a = &self.numerator;
        let w = &self.weights;
        let t1 = a
            .derivative_u()
            .mul_scalar(w)
            .sub(&a.mul_scalar(&w.derivative_u()));
        let t2 = a
            .derivative_v()
            .mul_scalar(w)
            .sub(&a.mul_scalar(&w.derivative_v()));
        t1.cross(&t2)
    }
}

// ---------------------------------------------------------------------------
// The homogeneous pair polynomial and its derivative nets (primitives A, B).
// ---------------------------------------------------------------------------

/// A four-variate tensor-Bernstein polynomial map `R^4 -> R^3`, multidegree
/// `[d0, d1, d2, d3]`, row-major with the last axis innermost.
#[derive(Debug, Clone, PartialEq)]
pub struct TensorNet3 {
    degrees: [usize; 4],
    coeffs: Vec<[f64; 3]>,
}

fn tensor_count(degrees: [usize; 4]) -> usize {
    (degrees[0] + 1) * (degrees[1] + 1) * (degrees[2] + 1) * (degrees[3] + 1)
}

fn tensor_index(degrees: [usize; 4], index: [usize; 4]) -> usize {
    ((index[0] * (degrees[1] + 1) + index[1]) * (degrees[2] + 1) + index[2]) * (degrees[3] + 1)
        + index[3]
}

impl TensorNet3 {
    /// Builds a four-variate vector net, refusing a ragged grid or a non-finite
    /// coordinate.
    pub fn try_new(degrees: [usize; 4], coeffs: Vec<[f64; 3]>) -> Option<Self> {
        if coeffs.len() != tensor_count(degrees)
            || !coeffs.iter().all(|c| c.iter().all(|x| x.is_finite()))
        {
            return None;
        }
        Some(TensorNet3 { degrees, coeffs })
    }

    /// The multidegree.
    pub fn degrees(&self) -> [usize; 4] {
        self.degrees
    }

    /// The coefficient at a multi-index (`[0; 3]` out of range).
    pub fn coeff(&self, index: [usize; 4]) -> [f64; 3] {
        self.coeffs
            .get(tensor_index(self.degrees, index))
            .copied()
            .unwrap_or([0.0; 3])
    }

    /// The row-major coefficient grid.
    pub fn coeffs(&self) -> &[[f64; 3]] {
        &self.coeffs
    }

    /// The exact Bernstein evaluation at a point.
    pub fn eval(&self, point: [f64; 4]) -> [f64; 3] {
        let mut acc = [0.0; 3];
        for a in 0..=self.degrees[0] {
            let ba = bern(self.degrees[0], a, point[0]);
            for b in 0..=self.degrees[1] {
                let bb = bern(self.degrees[1], b, point[1]);
                for c in 0..=self.degrees[2] {
                    let bc = bern(self.degrees[2], c, point[2]);
                    for d in 0..=self.degrees[3] {
                        let basis = ba * bb * bc * bern(self.degrees[3], d, point[3]);
                        let value = self.coeff([a, b, c, d]);
                        for axis in 0..3 {
                            acc[axis] += basis * value[axis];
                        }
                    }
                }
            }
        }
        acc
    }

    /// The coefficient hull of component `axis` (the convex-hull enclosure over
    /// the whole parameter box).
    pub fn hull_component(&self, axis: usize) -> Interval {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for value in &self.coeffs {
            lo = lo.min(value[axis]);
            hi = hi.max(value[axis]);
        }
        [lo, hi]
    }

    /// The exact restriction to the parameter box `cell = [u, v, s, t]`, same
    /// multidegree. The exact 1-D de Casteljau restriction ([`restrict_1d`]) is
    /// applied successively along each of the four axes, so the result is the
    /// coefficient tensor of the polynomial restricted to `cell` (the exact
    /// Bernstein coefficients up to the `f64` rounding of the split
    /// arithmetic).
    pub fn restrict(&self, cell: &[Interval; 4]) -> TensorNet3 {
        let mut current = self.clone();
        for axis in 0..4 {
            let degrees = current.degrees;
            let length = degrees[axis] + 1;
            let mut next = current.coeffs.clone();
            for a in 0..=degrees[0] {
                for b in 0..=degrees[1] {
                    for c in 0..=degrees[2] {
                        for d in 0..=degrees[3] {
                            let mut index = [a, b, c, d];
                            if index[axis] != 0 {
                                continue;
                            }
                            let line: Vec<[f64; 3]> = (0..length)
                                .map(|i| {
                                    index[axis] = i;
                                    current.coeff(index)
                                })
                                .collect();
                            for component in 0..3 {
                                let values: Vec<f64> =
                                    line.iter().map(|value| value[component]).collect();
                                let restricted = restrict_1d(&values, cell[axis][0], cell[axis][1]);
                                for i in 0..length {
                                    index[axis] = i;
                                    next[tensor_index(degrees, index)][component] = restricted[i];
                                }
                            }
                        }
                    }
                }
            }
            current.coeffs = next;
        }
        current
    }

    /// The outward-rounded sign-definite certificate of component `axis` over
    /// the net's parameter box: `Some((sign, margin))` when the coefficient
    /// hull widened by [`HULL_PAD`] is strictly one-signed, where `sign` is
    /// `+1`/`-1` and `margin` is the distance of the widened bound from zero.
    /// The convex-hull property makes a one-signed coefficient hull a
    /// certificate that the component has no zero in the box; `None` proves
    /// nothing.
    pub fn sign_definite_component(&self, axis: usize) -> Option<(f64, f64)> {
        let [lo, hi] = self.hull_component(axis);
        let pad_lo = lo - HULL_PAD * (1.0 + lo.abs());
        let pad_hi = hi + HULL_PAD * (1.0 + hi.abs());
        if pad_lo > 0.0 {
            Some((1.0, pad_lo))
        } else if pad_hi < 0.0 {
            Some((-1.0, -pad_hi))
        } else {
            None
        }
    }

    /// The exact first partial `d/dx_axis` by forward differences. A net that is
    /// constant on the axis returns the all-zero net of the same multidegree.
    pub fn partial(&self, axis: usize) -> TensorNet3 {
        if self.degrees[axis] == 0 {
            return TensorNet3 {
                degrees: self.degrees,
                coeffs: vec![[0.0; 3]; self.coeffs.len()],
            };
        }
        let mut degrees = self.degrees;
        degrees[axis] -= 1;
        let scale = self.degrees[axis] as f64;
        let mut coeffs = vec![[0.0; 3]; tensor_count(degrees)];
        for a in 0..=degrees[0] {
            for b in 0..=degrees[1] {
                for c in 0..=degrees[2] {
                    for d in 0..=degrees[3] {
                        let low = [a, b, c, d];
                        let mut high = low;
                        high[axis] += 1;
                        let va = self.coeff(low);
                        let vb = self.coeff(high);
                        coeffs[tensor_index(degrees, low)] = [
                            scale * (vb[0] - va[0]),
                            scale * (vb[1] - va[1]),
                            scale * (vb[2] - va[2]),
                        ];
                    }
                }
            }
        }
        TensorNet3 { degrees, coeffs }
    }
}

/// The exact homogeneous pair polynomial of primitives A and B: the coefficient
/// tensor `C_i[a,b,c,d] = phat_i[a,b] wq[c,d] - qhat_i[c,d] wp[a,b]`, the four
/// first-partial nets, and the sixteen second-partial nets, all cached once per
/// pair (spec section 18).
#[derive(Debug, Clone, PartialEq)]
pub struct HomogeneousPair {
    f: TensorNet3,
    first: [TensorNet3; 4],
    second: [[TensorNet3; 4]; 4],
}

impl HomogeneousPair {
    /// Assembles the exact homogeneous pair polynomial and its derivative nets.
    pub fn new(p: &RationalPatch, q: &RationalPatch) -> Self {
        let (dpu, dpv) = p.numerator().degrees();
        let (dqu, dqv) = q.numerator().degrees();
        let degrees = [dpu, dpv, dqu, dqv];
        let mut coeffs = vec![[0.0; 3]; tensor_count(degrees)];
        for a in 0..=dpu {
            for b in 0..=dpv {
                for c in 0..=dqu {
                    for d in 0..=dqv {
                        let pa = p.numerator().coeff(a, b);
                        let pw = p.weights().coeff(a, b);
                        let qa = q.numerator().coeff(c, d);
                        let qw = q.weights().coeff(c, d);
                        coeffs[tensor_index(degrees, [a, b, c, d])] = [
                            pa[0] * qw - qa[0] * pw,
                            pa[1] * qw - qa[1] * pw,
                            pa[2] * qw - qa[2] * pw,
                        ];
                    }
                }
            }
        }
        let f = TensorNet3 { degrees, coeffs };
        let first = std::array::from_fn(|axis| f.partial(axis));
        let second = std::array::from_fn(|i| std::array::from_fn(|j| first[i].partial(j)));
        HomogeneousPair { f, first, second }
    }

    /// The exact coefficient tensor `F`.
    pub fn polynomial(&self) -> &TensorNet3 {
        &self.f
    }

    /// The exact first-partial net `dF/dx_axis`.
    pub fn first_partial(&self, axis: usize) -> &TensorNet3 {
        &self.first[axis]
    }

    /// The exact second-partial net `d2F/dx_i dx_j`.
    pub fn second_partial(&self, i: usize, j: usize) -> &TensorNet3 {
        &self.second[i][j]
    }

    /// The exact evaluation `F(u, v, s, t)` (primitive A).
    pub fn evaluate(&self, point: [f64; 4]) -> [f64; 3] {
        self.f.eval(point)
    }

    /// The exact point derivative `dF/dx_axis` (primitive B).
    pub fn partial_eval(&self, axis: usize, point: [f64; 4]) -> [f64; 3] {
        self.first[axis].eval(point)
    }

    /// The certified enclosure of `dF/dx_axis` over the cell (the coefficient
    /// hull of the partial net).
    pub fn partial_hull(&self, axis: usize) -> [Interval; 3] {
        [
            self.first[axis].hull_component(0),
            self.first[axis].hull_component(1),
            self.first[axis].hull_component(2),
        ]
    }

    /// The sign-definite certificate of the pair polynomial over the parameter
    /// box `cell`: restricts `F` to the box and scans its three components. A
    /// `Some((axis, sign, margin))` certifies that component `axis` is strictly
    /// one-signed (`sign`) on `cell`, so `F` has no zero there (the convex-hull
    /// property); `margin` is the outward-rounded distance of the witnessing
    /// bound from zero. `None` proves nothing.
    pub fn sign_certificate(&self, cell: &[Interval; 4]) -> Option<(usize, f64, f64)> {
        let restricted = self.f.restrict(cell);
        for axis in 0..3 {
            if let Some((sign, margin)) = restricted.sign_definite_component(axis) {
                return Some((axis, sign, margin));
            }
        }
        None
    }

    /// The section 3.3 centered form intersected with the direct Bernstein hull:
    /// for every `x` in `cell`,
    ///
    /// ```text
    /// F(x) in F(c) + sum_j J_j(cell) (x_j - c_j)   and   F(x) in hull(F).
    /// ```
    ///
    /// Both enclosures are sound over the cell, so the intersection is too.
    pub fn centered_intersection(&self, cell: &[Interval; 4]) -> [Interval; 3] {
        let center = [
            iv_mid(cell[0]),
            iv_mid(cell[1]),
            iv_mid(cell[2]),
            iv_mid(cell[3]),
        ];
        let center_value = self.f.eval(center);
        let mut enclosure = [degenerate(0.0); 3];
        for axis in 0..3 {
            let mut centered = degenerate(center_value[axis]);
            for variable in 0..4 {
                let derivative = self.first[variable].hull_component(axis);
                let delta = iv_sub(cell[variable], degenerate(center[variable]));
                centered = interval_add(centered, iv_mul(derivative, delta));
            }
            enclosure[axis] = iv_intersect(self.f.hull_component(axis), centered);
        }
        enclosure
    }
}

// ---------------------------------------------------------------------------
// The corrected section 6 early exit.
// ---------------------------------------------------------------------------

/// The outcome of the corrected section 6 early exit on one cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EarlyExit {
    /// The owner's determinant criterion holds on the cell: a direction `d`
    /// with `det[d, m, m'] != 0` for all normals of the two patches, certified
    /// by the sign-definite coefficient hull. The cell is eligible for the
    /// early exit.
    Pruned {
        /// The certifying direction `d`.
        direction: [f64; 3],
        /// The sign of `d . (m x m')` on the cell (`+1` or `-1`).
        sign: f64,
        /// The outward-rounded distance of the coefficient hull from zero.
        margin: f64,
    },
    /// The test failed. This proves nothing: the cell proceeds to the full
    /// critical solve (2N2).
    Indeterminate,
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The outward-rounded sign-definiteness of the exact Bernstein coefficient
/// hull of `d . (m_p x m_q)` over the cell. The coefficient at the index
/// `(a, b, c, d)` of the product net is exactly
/// `d . (m_p[a, b] x m_q[c, d])`, because the two normal fields live on disjoint
/// parameter pairs, so no convolution is needed.
pub fn sign_definite_hull(mp: &VectorNet, mq: &VectorNet, d: [f64; 3]) -> Option<(f64, f64)> {
    let (pu, pv) = mp.degrees();
    let (qu, qv) = mq.degrees();
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for a in 0..=pu {
        for b in 0..=pv {
            let left = mp.coeff(a, b);
            for c in 0..=qu {
                for e in 0..=qv {
                    let right = mq.coeff(c, e);
                    let h = dot3(d, cross3(left, right));
                    lo = lo.min(h);
                    hi = hi.max(h);
                }
            }
        }
    }
    let pad_lo = lo - HULL_PAD * (1.0 + lo.abs());
    let pad_hi = hi + HULL_PAD * (1.0 + hi.abs());
    if pad_lo > 0.0 {
        Some((1.0, pad_lo))
    } else if pad_hi < 0.0 {
        Some((-1.0, -pad_hi))
    } else {
        None
    }
}

/// The corrected section 6 candidate loop over two normal coefficient nets
/// `mp`, `mq` (already restricted to the cell): the first direction whose
/// coefficient hull of `d . (m x m')` is sign-definite is returned as
/// `(direction, sign, margin)`; `None` proves nothing.
///
/// `natural` is the caller's preferred first candidate, the midpoint normal
/// cross product `m_p(c) x m_q(c)` (the natural transversality direction); a
/// degenerate (zero) or absent `natural` is skipped. The three coordinate axes
/// follow as deterministic fallbacks. LP-WAVE2-T2-STRENGTHEN exposes this
/// candidate loop so the characteristic loop-free prune can reuse the landed
/// evaluation over a pair's own normal nets; the arithmetic is unchanged.
pub fn sign_definite_direction(
    mp: &VectorNet,
    mq: &VectorNet,
    natural: Option<[f64; 3]>,
) -> Option<([f64; 3], f64, f64)> {
    let mut candidates: Vec<[f64; 3]> = Vec::new();
    if let Some(natural) = natural {
        if dot3(natural, natural) > 0.0 {
            candidates.push(natural);
        }
    }
    candidates.push([1.0, 0.0, 0.0]);
    candidates.push([0.0, 1.0, 0.0]);
    candidates.push([0.0, 0.0, 1.0]);
    for d in candidates {
        if let Some((sign, margin)) = sign_definite_hull(mp, mq, d) {
            return Some((d, sign, margin));
        }
    }
    None
}

/// The corrected section 6 early exit on the cell `[u, v, s, t]`.
///
/// The candidate direction is the midpoint normal cross product
/// `m_p(c) x m_q(c)` (the natural transversality direction), with the three
/// coordinate axes as deterministic fallbacks when it degenerates. The first
/// candidate whose coefficient hull is sign-definite certifies the criterion;
/// if none does, the exit is [`EarlyExit::Indeterminate`] and the cell proceeds
/// to the critical solve. The same-side half-space test is not consulted.
pub fn early_exit(p: &RationalPatch, q: &RationalPatch, cell: &[Interval; 4]) -> EarlyExit {
    let p_normal = p.normal_field();
    let q_normal = q.normal_field();
    let mp = p_normal.restrict(cell[0], cell[1]);
    let mq = q_normal.restrict(cell[2], cell[3]);
    let mp_mid = p_normal.eval(iv_mid(cell[0]), iv_mid(cell[1]));
    let mq_mid = q_normal.eval(iv_mid(cell[2]), iv_mid(cell[3]));
    let natural = cross3(mp_mid, mq_mid);
    match sign_definite_direction(&mp, &mq, Some(natural)) {
        Some((direction, sign, margin)) => EarlyExit::Pruned {
            direction,
            sign,
            margin,
        },
        None => EarlyExit::Indeterminate,
    }
}
