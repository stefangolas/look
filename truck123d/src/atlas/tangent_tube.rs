#![deny(clippy::unwrap_used)]
//! LP-ADM-2N3-TANGENT-TUBE-WIRING (primitive E) — the tangent-tube
//! continuation, the dual-plane projection, and the §20.4 census counters.
//!
//! Chain: ... 2N1 (homogeneous nets / cofactor tangent) -> 2N2 (characteristic
//! seeds) -> **2N3 (this)**. The seed stage ([`characteristic`]) produces the
//! certified boundary and interior critical seeds of the pair contact system
//! `G : R^4 -> R^3`. This leaf continues each seed along the one-manifold
//! `Z = G^{-1}(0)` with the slab certificate of spec §§7-10, and projects the
//! certified trace into the two source planes `(u, v)` and `(s, t)` with the
//! `min` radius of the componentwise bound (15.1) and the `sigma_max(pi Q)`
//! form (15.3). The §15.4 non-injectivity caveat is recorded in the fragment
//! metadata so 2C treats fragments with identity.
//!
//! # Slab certificate
//!
//! At a certified anchor `x`, the cofactor tangent `tau*(DG(x))` (Lemma 4.1,
//! primitive C) is the null direction of the `3 x 4` Jacobian. The predictor is
//! `x_pred = x + h tau`; the fixed Householder construction gives an
//! orthonormal complement `Q` of `tau` (`Q : R^3 -> tau^perp`). With
//! `M = DG(x_pred) Q` held CONSTANT during the quadratic solve (the
//! anti-circularity rule of §3.4), `R = M^{-1}`, `y_N = -R G(x_pred)`,
//! `e = |y_N|`, `L = |R|_inf` and the a-priori Hessian box `H` over the slab,
//! the acceptance quadratic of §10.2 is
//!
//! ```text
//! e + c r^2 <= r,     c = L H / 2,
//! ```
//!
//! with the selection rule (10.6) `r = min(r_+, 2 r_-)` near `2 r_-` (the exact
//! point rule `mu ell^2` of §10.5 fails on flat geometry). The certificate is
//! the final COMPONENTWISE interval C-TUBE verification
//! `K(Y) = y_N + (I - R D_yG) Y subset int(Y)`; the scalar sup-norm solve is a
//! proposal, never the certificate.
//!
//! # Continuation
//!
//! Endpoint anchors advance by the slab certificate; the step grows with the
//! achieved margin (§13.2) and halves on rejection. Loop closure is slab
//! containment of a certified anchor (§13.4: Theorem 8.2 uniqueness makes it
//! sound without a new nonlinear solve). Boundary seeds trace inward only;
//! interior seeds trace both orientations. A rank-deficient tangent, or a slab
//! reach that contains more than one non-adjacent anchor, emits the
//! `incidence_ambiguous` signal.
//!
//! # Scope
//!
//! Additive and inert: the census runs only under `LOOK_TRACE` and the boolean
//! funnel is untouched. The superseded 2I/2L elimination/isolation/axis-chart
//! hooks are removed from the production path by the integration packet.

#[path = "characteristic.rs"]
pub mod characteristic;

use self::characteristic::{CharacteristicPair, SeedSet};
use crate::atlas::contract::{next_down, next_up};

/// A closed interval with outward-rounded endpoints.
pub type Interval = [f64; 2];

/// A point in the four pair parameters `(u, v, s, t)`.
pub type Point4 = [f64; 4];

/// A point in a projected source plane.
pub type Point2 = [f64; 2];

// ---------------------------------------------------------------------------
// Interval helpers.
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_add(a: Interval, b: Interval) -> Interval {
    let lo = a[0] + b[0];
    let hi = a[1] + b[1];
    if !lo.is_finite() || !hi.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    [next_down(lo), next_up(hi)]
}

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

fn iv_mid(a: Interval) -> f64 {
    0.5 * (a[0] + a[1])
}

fn iv_width(a: Interval) -> f64 {
    a[1] - a[0]
}

fn iv_abs_bound(a: Interval) -> f64 {
    a[0].abs().max(a[1].abs())
}

fn contains_point(box_: &[Interval; 4], point: &Point4, margin: f64) -> bool {
    (0..4).all(|k| point[k] >= box_[k][0] - margin && point[k] <= box_[k][1] + margin)
}

fn outside_domain(box_: &[Interval; 4], margin: f64) -> bool {
    (0..4).any(|k| box_[k][1] < -margin || box_[k][0] > 1.0 + margin)
}

/// Whether a reach stays inside the margin-expanded `[0,1]^4` domain. This is
/// the sealed-exit condition of the domain-exit bisection: a truncated slab is
/// certified only when its whole reach no longer crosses the exit face.
fn reach_within(reach: &[Interval; 4], margin: f64) -> bool {
    (0..4).all(|k| reach[k][0] >= -margin && reach[k][1] <= 1.0 + margin)
}

/// The `[0,1]^4` domain face a reach crosses, if any: the first axis whose
/// interval reaches beyond the domain margin, encoded `axis * 2 + side`
/// (`side` 0 low, 1 high). The ported `endpoint_face4` logic: a face is touched
/// exactly when the certified reach reaches the face.
fn exit_face(reach: &[Interval; 4], margin: f64) -> Option<u8> {
    for axis in 0..4 {
        if reach[axis][1] > 1.0 + margin {
            return Some((axis * 2 + 1) as u8);
        }
        if reach[axis][0] < -margin {
            return Some((axis * 2) as u8);
        }
    }
    None
}

/// LP-FLUX-CLOSURE-1: the outward-rounded non-empty intersection of two
/// certified boxes `K(X_end)` and `K(X_0)`. `true` only when every axis's
/// intersection interval is non-empty under outward rounding at both endpoints
/// (`next_down(lo) <= next_up(hi)`), so an honest gap survives as disjoint. This
/// is the certificate's closure predicate (theory section 16), not a heuristic.
pub fn certified_boxes_meet(a: &[Interval; 4], b: &[Interval; 4]) -> bool {
    (0..4).all(|k| {
        let lo = a[k][0].max(b[k][0]);
        let hi = a[k][1].min(b[k][1]);
        next_down(lo) <= next_up(hi)
    })
}

// ---------------------------------------------------------------------------
// Linear algebra over the 3-D complement coordinates.
// ---------------------------------------------------------------------------

fn dot4(a: [f64; 4], b: [f64; 4]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

fn norm4(a: [f64; 4]) -> f64 {
    dot4(a, a).sqrt()
}

/// LP-TRACE-EXIT-4: the Euclidean distance between two pair points. Test-only:
/// it measures the transport the pre-fix proposal-evaluating fixture skipped.
#[cfg(test)]
fn dist4(a: Point4, b: Point4) -> f64 {
    norm4([a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]])
}

fn scale4(a: [f64; 4], s: f64) -> [f64; 4] {
    [a[0] * s, a[1] * s, a[2] * s, a[3] * s]
}

fn normalize4(a: [f64; 4]) -> Option<[f64; 4]> {
    let n = norm4(a);
    if !n.is_finite() || n <= 0.0 {
        None
    } else {
        Some(scale4(a, 1.0 / n))
    }
}

fn norm3(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn mat3_vec(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    let mut out = [0.0; 3];
    for (row, out_row) in out.iter_mut().enumerate() {
        *out_row = m[row][0] * v[0] + m[row][1] * v[1] + m[row][2] * v[2];
    }
    out
}

/// The induced infinity norm (maximum absolute row sum).
fn mat3_norm_inf(m: &[[f64; 3]; 3]) -> f64 {
    m.iter()
        .map(|row| row.iter().map(|x| x.abs()).sum::<f64>())
        .fold(0.0, f64::max)
}

/// The point inverse of a `3 x 3` matrix, or `None` when singular.
fn mat3_inverse(m: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    if !det.is_finite() || det == 0.0 {
        return None;
    }
    let inv_det = 1.0 / det;
    let mut out = [[0.0; 3]; 3];
    out[0][0] = (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * inv_det;
    out[0][1] = (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * inv_det;
    out[0][2] = (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv_det;
    out[1][0] = (m[1][2] * m[2][0] - m[1][0] * m[2][2]) * inv_det;
    out[1][1] = (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv_det;
    out[1][2] = (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * inv_det;
    out[2][0] = (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * inv_det;
    out[2][1] = (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * inv_det;
    out[2][2] = (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv_det;
    Some(out)
}

/// The signed `3 x 3` minor of a `3 x 4` point Jacobian deleting `axis`.
fn minor3(jacobian: &[[f64; 4]; 3], axis: usize) -> [[f64; 3]; 3] {
    let mut minor = [[0.0; 3]; 3];
    for row in 0..3 {
        let mut column = 0usize;
        for source in 0..4 {
            if source == axis {
                continue;
            }
            minor[row][column] = jacobian[row][source];
            column += 1;
        }
    }
    minor
}

fn det3(m: &[[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// The `3 x 4` point Jacobian at `point`, from the pair's interval Jacobian on
/// the degenerate box `[point, point]`.
fn point_jacobian<P: CharacteristicPair>(pair: &P, point: Point4) -> [[f64; 4]; 3] {
    let box_ = [deg(point[0]), deg(point[1]), deg(point[2]), deg(point[3])];
    let interval = pair.jacobian(&box_);
    std::array::from_fn(|row| std::array::from_fn(|col| iv_mid(interval[row][col])))
}

/// The cofactor tangent `tau*(J)` of the pair at `point`, normalized. `None`
/// is the rank-deficient (rank at most two) signal.
pub fn cofactor_tangent<P: CharacteristicPair>(pair: &P, point: Point4) -> Option<[f64; 4]> {
    let jacobian = point_jacobian(pair, point);
    let mut tangent = [0.0; 4];
    let mut nonzero = false;
    for axis in 0..4 {
        let determinant = det3(&minor3(&jacobian, axis));
        tangent[axis] = if axis % 2 == 0 {
            determinant
        } else {
            -determinant
        };
        if determinant != 0.0 {
            nonzero = true;
        }
    }
    if !nonzero {
        return None;
    }
    normalize4(tangent)
}

/// LP-TRACE-EXIT-4: the typed reason the cofactor tangent at the leaf-trace
/// seed could not be built. The landed [`cofactor_tangent`] folds all three
/// into a single `None`, so the `cofactor_tangent_seed` failure site could name
/// the site but never the cause. The sub-tags are the packet's per-reason
/// vocabulary (`zero_norm`, `non_finite`, `computation_refused`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CofactorSeedFailure {
    /// LP-CERT-FIXTURE-1: every FLOAT `3 x 3` determinant of the
    /// midpoint-extracted point Jacobian evaluated to exactly `0.0`. This is a
    /// float-precision event, NOT a proof of rank at most two: the point test
    /// (four `det3(minor3(...))` over `iv_mid` entries) is a float-exact-zero
    /// test, and a genuinely rank-three Jacobian whose minor falls below the
    /// cancellation floor of the extracted entries rounds to exact zeros here.
    /// The variant is near-tangency FLOAT evidence; the exact rank is not
    /// decided by this test.
    ZeroNorm,
    /// The raw cofactor vector was nonzero but not finite (or its norm was not
    /// finite): the point Jacobian is numerically degenerate.
    NonFinite,
    /// The cofactor computation was refused before it could run (the routed
    /// certified root was unavailable). Reserved for the routing seam; the
    /// point evaluator never returns it.
    ComputationRefused,
}

impl CofactorSeedFailure {
    /// The stable machine sub-tag of this failure.
    pub fn code(self) -> &'static str {
        match self {
            CofactorSeedFailure::ZeroNorm => "zero_norm",
            CofactorSeedFailure::NonFinite => "non_finite",
            CofactorSeedFailure::ComputationRefused => "computation_refused",
        }
    }
}

/// LP-TRACE-EXIT-4: [`cofactor_tangent`] with the failure CAUSE preserved. The
/// finite test is run before the zero test so a NaN/Inf minor is reported as
/// `non_finite`, never as `zero_norm` (a NaN is not a zero).
pub fn cofactor_tangent_checked<P: CharacteristicPair>(
    pair: &P,
    point: Point4,
) -> Result<[f64; 4], CofactorSeedFailure> {
    let jacobian = point_jacobian(pair, point);
    let mut tangent = [0.0; 4];
    let mut nonzero = false;
    let mut finite = true;
    for axis in 0..4 {
        let determinant = det3(&minor3(&jacobian, axis));
        let value = if axis % 2 == 0 {
            determinant
        } else {
            -determinant
        };
        tangent[axis] = value;
        if value != 0.0 {
            nonzero = true;
        }
        if !value.is_finite() {
            finite = false;
        }
    }
    if !finite {
        return Err(CofactorSeedFailure::NonFinite);
    }
    if !nonzero {
        return Err(CofactorSeedFailure::ZeroNorm);
    }
    normalize4(tangent).ok_or(CofactorSeedFailure::NonFinite)
}

/// LP-CERT-FIXTURE-1: the four raw float `3 x 3` minors of the
/// midpoint-extracted point Jacobian at `point` (the unsigned determinants,
/// before normalization). This is the exact quantity [`cofactor_tangent_checked`]
/// tests for `ZeroNorm`; the fixture prints it beside the interval enclosure so
/// the float collapse is visible. Test-only instrumentation: no decision reads
/// it.
#[cfg(test)]
#[doc(hidden)]
pub fn point_cofactor_minors<P: CharacteristicPair>(pair: &P, point: Point4) -> [f64; 4] {
    let jacobian = point_jacobian(pair, point);
    std::array::from_fn(|axis| det3(&minor3(&jacobian, axis)))
}

// ---------------------------------------------------------------------------
// LP-DIEHARD-TANGENT-1: the interval cofactor fallback at collapsed seeds.
//
// The float point cofactor test (`cofactor_tangent_checked` -> `point_jacobian`
// -> four float `det3`) can collapse a genuinely nonzero minor to exactly
// `0.0` (`zero_norm`). The certificate (`certify_direction_root`) proves
// `rank DF = 3` on its whole box, so the exact cofactor vector never vanishes
// there. This fallback encloses the cofactor over the certificate's root
// enclosure `R = K(X) inter X` with the landed interval cofactor
// (`tangent::cofactor_tangent_interval`, re-derived here against the local
// interval operators). A component whose interval EXCLUDES zero certifies a
// nonzero tangent direction. When the whole enclosure still straddles zero the
// dyadic ladder bisects the enclosure and descends into the root-containing
// child, whose Jacobian enclosure is tighter.
// ---------------------------------------------------------------------------

/// LP-DIEHARD-TANGENT-1: the interval `3 x 3` minor of a `3 x 4` interval
/// Jacobian deleting `axis` (mirrors `tangent::minor_interval`).
fn minor3_interval(jacobian: &[[Interval; 4]; 3], axis: usize) -> [[Interval; 3]; 3] {
    let mut minor = [[[0.0, 0.0]; 3]; 3];
    for row in 0..3 {
        let mut column = 0usize;
        for source in 0..4 {
            if source == axis {
                continue;
            }
            minor[row][column] = jacobian[row][source];
            column += 1;
        }
    }
    minor
}

/// LP-DIEHARD-TANGENT-1: the outward-rounded interval `3 x 3` determinant
/// (mirrors `tangent::det3_interval`, tangent.rs:143).
fn det3_interval(m: &[[Interval; 3]; 3]) -> Interval {
    let aei = iv_mul(
        m[0][0],
        iv_sub(iv_mul(m[1][1], m[2][2]), iv_mul(m[1][2], m[2][1])),
    );
    let bfh = iv_mul(
        m[0][1],
        iv_sub(iv_mul(m[1][0], m[2][2]), iv_mul(m[1][2], m[2][0])),
    );
    let cdg = iv_mul(
        m[0][2],
        iv_sub(iv_mul(m[1][0], m[2][1]), iv_mul(m[1][1], m[2][0])),
    );
    iv_add(iv_sub(aei, bfh), cdg)
}

/// LP-DIEHARD-TANGENT-1: the interval cofactor vector (the signed `3 x 3`
/// minors) of a `3 x 4` interval Jacobian (mirrors
/// `tangent::cofactor_tangent_interval`, tangent.rs:161). Every component
/// encloses the exact signed minor at every point of the box.
fn interval_cofactor_tangent(jacobian: &[[Interval; 4]; 3]) -> [Interval; 4] {
    std::array::from_fn(|axis| {
        let determinant = det3_interval(&minor3_interval(jacobian, axis));
        if axis % 2 == 0 {
            determinant
        } else {
            [-determinant[1], -determinant[0]]
        }
    })
}

// ---------------------------------------------------------------------------
// LP-COFACOTOR-DD-1: the compensated (error-free-transformation) determinant.
//
// The interval `det3_interval` above outward-rounds every product and sum, so
// its enclosure of a minor carries a rounding floor of order `eps` times the
// entry magnitude (interval amplification: the products and sums of interval
// entries each widen multiplicatively). When the true minor is smaller than
// that floor -- a collapsed-float seed, where the exact minor is below the
// float cancellation floor -- the interval cofactor straddles zero on every
// component and the dyadic ladder cannot separate it (LP-DIEHARD-TANGENT-1).
//
// This route evaluates the determinant with double-double (two-sum /
// two-product) arithmetic instead. The six triple products of the `3 x 3`
// determinant are accumulated exactly, leaving the value exact up to one final
// rounding (~2^-104 relative on O(1) entries). The point minor is then enclosed
// by the compensated center plus a rigorous first-order (mean-value) remainder
// over the interval entry errors. The determinant is multilinear, so the mean
// value form
//
//   det(M*) - det(m) = sum_ij (M*_ij - m_ij) * cofactor_ij(xi),   xi on [m, M*]
//
// is exact, and `|cofactor_ij(xi)|` is bounded over the entry box by the
// absolute bound of the interval `2 x 2` cofactor.
//
// Rounding model. `two_sum` (Knuth) and `two_prod` (fused `mul_add`) are exact
// for finite operands without overflow. Each double-double add/multiply then
// rounds once at the low-word level (the standard Bailey `dd_real` algorithms),
// so a chain of `O(1)` such operations carries an absolute error bounded by
// `DD_ROUNDING_SCALE * eps^2 * magnitude`, with `eps = 2^-53` the unit roundoff
// and `magnitude` a float upper bound on the sum of the absolute triple
// products. [`det3_dd_residual`] returns that bound. The arithmetic is
// deterministic and branch-free; no `fma` assumption beyond the landed
// `RESTRICT_ETA` discipline (the same fused-residual use as `atlas::margin`).
// ---------------------------------------------------------------------------

/// The unit-roundoff square, the double-double rounding floor scale.
const DD_EPS: f64 = f64::EPSILON * f64::EPSILON;

/// Conservative constant multiplying `DD_EPS * magnitude` into an absolute
/// double-double rounding bound (the standard algorithms need only a handful).
const DD_ROUNDING_SCALE: f64 = 1024.0;

/// A double-double value: the unevaluated sum `hi + lo`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DoubleDouble {
    /// The high word.
    pub hi: f64,
    /// The low word; `|lo| <= ulp(hi) / 2` for a normalized pair.
    pub lo: f64,
}

/// The exact rounding error of the sum `a + b` (Knuth two-sum).
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let bv = sum - a;
    let err = (a - (sum - bv)) + (b - bv);
    (sum, err)
}

/// A branch-free two-sum that assumes `|a| >= |b|`.
fn quick_two_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let err = b - (sum - a);
    (sum, err)
}

/// The exact rounding error of the product `a * b` via the fused residual.
fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let product = a * b;
    let err = a.mul_add(b, -product);
    (product, err)
}

impl DoubleDouble {
    /// Wraps a single `f64` as a double-double (exact).
    pub fn from_f64(x: f64) -> Self {
        Self { hi: x, lo: 0.0 }
    }

    /// The nearest `f64` to the represented value.
    pub fn value(self) -> f64 {
        self.hi + self.lo
    }

    /// The additive inverse.
    pub fn negated(self) -> Self {
        Self {
            hi: -self.hi,
            lo: -self.lo,
        }
    }

    /// The double-double sum (one low-word rounding).
    pub fn add(self, other: Self) -> Self {
        let (s1, mut s2) = two_sum(self.hi, other.hi);
        let (t1, t2) = two_sum(self.lo, other.lo);
        s2 += t1;
        let (s1, mut s2) = quick_two_sum(s1, s2);
        s2 += t2;
        let (hi, lo) = quick_two_sum(s1, s2);
        Self { hi, lo }
    }

    /// The double-double product (one low-word rounding).
    pub fn mul(self, other: Self) -> Self {
        let (p1, p2) = two_prod(self.hi, other.hi);
        let p2 = p2 + (self.hi * other.lo + self.lo * other.hi);
        let (hi, lo) = quick_two_sum(p1, p2);
        Self { hi, lo }
    }
}

/// The double-double triple product `a * b * c`.
fn dd_triple(a: f64, b: f64, c: f64) -> DoubleDouble {
    DoubleDouble::from_f64(a)
        .mul(DoubleDouble::from_f64(b))
        .mul(DoubleDouble::from_f64(c))
}

/// LP-COFACOTOR-DD-1: the `3 x 3` determinant in double-double arithmetic. The
/// six triple products are accumulated exactly; the returned pair is the exact
/// determinant up to the low-word rounding bound of [`det3_dd_residual`].
pub fn det3_dd(matrix: &[[f64; 3]; 3]) -> DoubleDouble {
    let mut acc = dd_triple(matrix[0][0], matrix[1][1], matrix[2][2]);
    acc = acc.add(dd_triple(matrix[0][0], matrix[1][2], matrix[2][1]).negated());
    acc = acc.add(dd_triple(matrix[0][1], matrix[1][0], matrix[2][2]).negated());
    acc = acc.add(dd_triple(matrix[0][1], matrix[1][2], matrix[2][0]));
    acc = acc.add(dd_triple(matrix[0][2], matrix[1][0], matrix[2][1]));
    acc = acc.add(dd_triple(matrix[0][2], matrix[1][1], matrix[2][0]).negated());
    acc
}

/// LP-COFACOTOR-DD-1: the rigorous absolute rounding bound on [`det3_dd`] for
/// `matrix`: `DD_ROUNDING_SCALE * eps^2` times the sum of the absolute triple
/// products, rounded up. Non-finite magnitudes return `f64::INFINITY` (the
/// caller's interval then covers the whole line).
pub fn det3_dd_residual(matrix: &[[f64; 3]; 3]) -> f64 {
    let magnitude = matrix[0][0].abs() * matrix[1][1].abs() * matrix[2][2].abs()
        + matrix[0][0].abs() * matrix[1][2].abs() * matrix[2][1].abs()
        + matrix[0][1].abs() * matrix[1][0].abs() * matrix[2][2].abs()
        + matrix[0][1].abs() * matrix[1][2].abs() * matrix[2][0].abs()
        + matrix[0][2].abs() * matrix[1][0].abs() * matrix[2][1].abs()
        + matrix[0][2].abs() * matrix[1][1].abs() * matrix[2][0].abs();
    if !magnitude.is_finite() {
        return f64::INFINITY;
    }
    next_up(DD_ROUNDING_SCALE * DD_EPS * magnitude)
}

/// LP-COFACOTOR-DD-1: the interval `(row, col)` cofactor of a `3 x 3` interval
/// matrix: the signed `2 x 2` minor over the deleted row and column.
fn cofactor2_interval(matrix: &[[Interval; 3]; 3], row: usize, col: usize) -> Interval {
    let rows: Vec<usize> = (0..3).filter(|&r| r != row).collect();
    let cols: Vec<usize> = (0..3).filter(|&c| c != col).collect();
    let minor = iv_sub(
        iv_mul(matrix[rows[0]][cols[0]], matrix[rows[1]][cols[1]]),
        iv_mul(matrix[rows[0]][cols[1]], matrix[rows[1]][cols[0]]),
    );
    if (row + col).is_multiple_of(2) {
        minor
    } else {
        [-minor[1], -minor[0]]
    }
}

/// LP-COFACOTOR-DD-1: the rigorous interval enclosure of the signed `3 x 3`
/// determinant of EVERY point matrix whose entries lie in `matrix`. The center
/// is the exact double-double determinant of the entry midpoints; the radius is
/// the double-double rounding bound plus the mean-value first-order remainder
/// `sum_ij |half-width_ij| * |cofactor_ij|` over the interval cofactors. The
/// result is outward-rounded.
pub fn compensated_det3_interval(matrix: &[[Interval; 3]; 3]) -> Interval {
    let midpoint: [[f64; 3]; 3] =
        std::array::from_fn(|i| std::array::from_fn(|j| iv_mid(matrix[i][j])));
    let center = det3_dd(&midpoint);
    let (sum, residual) = two_sum(center.hi, center.lo);
    let mut radius = next_up(det3_dd_residual(&midpoint) + residual.abs());
    for i in 0..3 {
        for j in 0..3 {
            let half = (midpoint[i][j] - matrix[i][j][0])
                .abs()
                .max((matrix[i][j][1] - midpoint[i][j]).abs());
            let bound = iv_abs_bound(cofactor2_interval(matrix, i, j));
            radius = next_up(radius + next_up(half * bound));
        }
    }
    [next_down(sum - radius), next_up(sum + radius)]
}

/// LP-COFACOTOR-DD-1: the compensated interval cofactor vector: the signed
/// `3 x 3` minors through [`compensated_det3_interval`], with the same
/// `(-1)^axis` sign convention as [`interval_cofactor_tangent`]. Every component
/// encloses the exact signed minor at every point of the interval Jacobian's
/// box, with a floor set by the double-double rounding rather than by interval
/// amplification.
fn compensated_cofactor_tangent(jacobian: &[[Interval; 4]; 3]) -> [Interval; 4] {
    std::array::from_fn(|axis| {
        let determinant = compensated_det3_interval(&minor3_interval(jacobian, axis));
        if axis % 2 == 0 {
            determinant
        } else {
            [-determinant[1], -determinant[0]]
        }
    })
}

/// LP-COFACOTOR-DD-1: the compensated-cofactor certification entry. Evaluates
/// the compensated cofactor enclosure over `enclosure` (the certificate's root
/// enclosure) and returns the certified direction when a component is
/// sign-definite. Unlike [`interval_certified_tangent_over`] this is a single
/// top-level evaluation: the dyadic ladder of the interval route stays for the
/// residual (a compensation that still straddles at the top). `root` is unused
/// (the compensation is evaluated over the whole enclosure), retained for
/// signature parity with the landed interval fallback.
#[doc(hidden)]
pub fn compensated_certified_tangent_over<P: CharacteristicPair>(
    pair: &P,
    enclosure: &[Interval; 4],
    _root: &Point4,
) -> Option<[f64; 4]> {
    let jacobian = pair.jacobian(enclosure);
    let tau = compensated_cofactor_tangent(&jacobian);
    certified_interval_direction(&tau).map(|(direction, _axis)| direction)
}

/// LP-DIEHARD-TANGENT-1: the certified tangent extracted from an interval
/// cofactor enclosure. A component is SIGN-DEFINITE when its interval excludes
/// zero; by the certificate's regularity (`rank DF = 3` on the whole box) the
/// exact cofactor is nonzero everywhere, so a sign-definite component certifies
/// that the tangent direction never vanishes on the enclosure. The direction is
/// the interval-midpoint cofactor pattern with the certified component's sign
/// pinned. Returns the normalized direction and the certifying component index,
/// or `None` when every component contains zero.
pub fn certified_interval_direction(tau: &[Interval; 4]) -> Option<([f64; 4], usize)> {
    for axis in 0..4 {
        if tau[axis][0] > 0.0 || tau[axis][1] < 0.0 {
            let sign = if tau[axis][0] > 0.0 { 1.0 } else { -1.0 };
            let mut pattern = [
                iv_mid(tau[0]),
                iv_mid(tau[1]),
                iv_mid(tau[2]),
                iv_mid(tau[3]),
            ];
            pattern[axis] = sign * pattern[axis].abs();
            if let Some(direction) = normalize4(pattern) {
                return Some((direction, axis));
            }
        }
    }
    None
}

/// LP-DIEHARD-TANGENT-1: the dyadic-ladder budget in levels. The landed
/// LP-TANGENT-ROUTE-3 split route caps at depth three; the ladder uses the same
/// canonical depth.
const INTERVAL_TANGENT_SPLIT_MAX_DEPTH: u32 = 3;

/// LP-DIEHARD-TANGENT-1: the canonical widest axis of a 4-box, ties to the
/// lowest index (the landed `split_route_attempt` / `widest_axis4` rule). With
/// no face axis to exclude (a seed tangent is not a face solve) every axis is
/// free.
fn widest_free_axis4(domain: &[Interval; 4]) -> usize {
    let mut axis = 0usize;
    let mut best = iv_width(domain[0]);
    for index in 1..4 {
        let width = iv_width(domain[index]);
        if width > best {
            best = width;
            axis = index;
        }
    }
    axis
}

/// LP-DIEHARD-TANGENT-1: the interval-cofactor fallback and its dyadic ladder.
///
/// Evaluates the interval cofactor enclosure over `enclosure` (the certificate's
/// root enclosure `R = K(X) inter X`, NOT the wider leaf domain). A sign-definite
/// component certifies the tangent direction. When the whole enclosure still
/// straddles zero the ladder bisects along the widest free axis and descends
/// into the child that contains the certified root: the certificate proves
/// `rank DF = 3` on the whole parent box, so the restriction to any child is
/// automatically certified and the root remains a certified root (the child is
/// "re-seeded through the same certified-root bootstrap" without a fresh
/// Krawczyk pass). For a non-constant Jacobian the child's interval Jacobian is
/// tighter, so the cofactor enclosure contracts. Returns `None` on budget
/// exhaustion.
#[doc(hidden)]
pub fn interval_certified_tangent_over<P: CharacteristicPair>(
    pair: &P,
    enclosure: &[Interval; 4],
    root: &Point4,
) -> Option<[f64; 4]> {
    let mut current = *enclosure;
    let mut depth = 0u32;
    loop {
        let jacobian = pair.jacobian(&current);
        let tau = interval_cofactor_tangent(&jacobian);
        if let Some((direction, _axis)) = certified_interval_direction(&tau) {
            return Some(direction);
        }
        if depth >= INTERVAL_TANGENT_SPLIT_MAX_DEPTH {
            return None;
        }
        let axis = widest_free_axis4(&current);
        let mid = iv_mid(current[axis]);
        if !(current[axis][0] < mid && mid < current[axis][1]) {
            return None;
        }
        let mut low = current;
        let mut high = current;
        low[axis][1] = mid;
        high[axis][0] = mid;
        current = if root[axis] <= mid { low } else { high };
        depth += 1;
    }
}

// ---------------------------------------------------------------------------
// LP-DIEHARD-DUMP-1: the one-shot per-event die-hard characterization dump.
//
// INSTRUMENTATION ONLY. Each event is rendered to the LOOK_TRACE line stream
// with a stable `diehard_dump` prefix, one line of `key=value` pairs. No
// decision path reads the dump; every event outcome is byte-identical to the
// pre-packet run, and the compensated evaluation at the dump site only reads
// the same entries. The two trigger populations are the exit-seal sites:
//
//   * `zero_norm`  -- the float point cofactor collapsed to exactly zero and
//     BOTH the compensated and interval enclosures straddled zero (the loud
//     `certified_root_cofactor_zero` marker);
//   * `step_floor` -- a march direction exhausted its halving budget without an
//     admissible slab ([`DirectionTermination::StepFloor`]).
//
// The record carries the certificate context (root, root enclosure R, box
// half-widths), the four compensated `3 x 3` minors as `(hi, lo)` double-double
// pairs, the interval-Jacobian entry half-widths at the 1-ULP cell, and (stalls)
// the halving ladder. The surface export rides
// [`CharacteristicPair::diehard_surface`].
// ---------------------------------------------------------------------------

/// LP-DIEHARD-DUMP-1: the trigger class of one dump record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiehardTrigger {
    /// The float point cofactor collapsed and neither enclosure certified.
    ZeroNorm,
    /// A march direction exhausted the halving budget at the step floor.
    StepFloor,
}

impl DiehardTrigger {
    /// The stable machine slug of this trigger.
    pub fn code(self) -> &'static str {
        match self {
            DiehardTrigger::ZeroNorm => "zero_norm",
            DiehardTrigger::StepFloor => "step_floor",
        }
    }
}

/// LP-DIEHARD-DUMP-1: the halving ladder of one direction's step-floor event.
#[derive(Debug, Clone, PartialEq)]
pub struct DiehardLadder {
    /// The attempted step sizes, in the order the halving loop took them.
    pub attempts: Vec<f64>,
    /// The reach width of the last accepted slab in this direction (zero when
    /// no slab was accepted).
    pub final_width: f64,
    /// The dimensionless contraction product of the last accepted slab.
    pub contraction: f64,
}

/// LP-DIEHARD-DUMP-1: one structured per-event dump record.
#[derive(Debug, Clone, PartialEq)]
pub struct DiehardRecord {
    /// The event class (`zero_norm` or `step_floor`).
    pub trigger: DiehardTrigger,
    /// The first candidate patch id, or `-1` when the atlas layer cannot see it.
    pub pair_p: i64,
    /// The second candidate patch id, or `-1` when the atlas layer cannot see it.
    pub pair_q: i64,
    /// The leaf ordinal within the pair's canonical leaf order, or `-1`.
    pub leaf: i64,
    /// The stall direction (`+1` / `-1`); zero for a seed collapse.
    pub direction: i8,
    /// The certified root.
    pub root: Point4,
    /// The certificate's root enclosure `R = K(X) inter X` (per-axis lo/hi).
    pub enclosure: [Interval; 4],
    /// The half-widths of the box `X`.
    pub box_half: [f64; 4],
    /// The four compensated `3 x 3` point minors as `(hi, lo)` pairs.
    pub minors: [DoubleDouble; 4],
    /// The interval-Jacobian entry half-widths at the 1-ULP cell.
    pub jac_half: [[f64; 4]; 3],
    /// The stall ladder (stall records only).
    pub ladder: Option<DiehardLadder>,
    /// The two-patch surface export, already rendered, when available.
    pub surface: Option<String>,
}

/// LP-DIEHARD-DUMP-1: a round-trip float rendering (shortest representation).
fn diehard_fmt(x: f64) -> String {
    if x == 0.0 {
        "0".to_string()
    } else {
        format!("{x:e}")
    }
}

impl DiehardRecord {
    /// LP-DIEHARD-DUMP-1: the `diehard_dump`-prefixed `key=value` line.
    pub fn render(&self) -> String {
        let mut parts = Vec::new();
        parts.push(format!("trigger={}", self.trigger.code()));
        parts.push(format!("pair_p={}", self.pair_p));
        parts.push(format!("pair_q={}", self.pair_q));
        parts.push(format!("leaf={}", self.leaf));
        parts.push(format!("dir={}", self.direction));
        parts.push(format!(
            "root={}",
            self.root
                .iter()
                .map(|v| diehard_fmt(*v))
                .collect::<Vec<_>>()
                .join(",")
        ));
        for (axis, interval) in self.enclosure.iter().enumerate() {
            parts.push(format!("r_lo{axis}={}", diehard_fmt(interval[0])));
            parts.push(format!("r_hi{axis}={}", diehard_fmt(interval[1])));
            parts.push(format!(
                "box_half{axis}={}",
                diehard_fmt(self.box_half[axis])
            ));
        }
        for (axis, minor) in self.minors.iter().enumerate() {
            parts.push(format!("minor{axis}_hi={}", diehard_fmt(minor.hi)));
            parts.push(format!("minor{axis}_lo={}", diehard_fmt(minor.lo)));
        }
        for (row, row_values) in self.jac_half.iter().enumerate() {
            for (col, value) in row_values.iter().enumerate() {
                parts.push(format!("jac_half{row}_{col}={}", diehard_fmt(*value)));
            }
        }
        if let Some(ladder) = &self.ladder {
            parts.push(format!(
                "ladder={}",
                ladder
                    .attempts
                    .iter()
                    .map(|v| diehard_fmt(*v))
                    .collect::<Vec<_>>()
                    .join(",")
            ));
            parts.push(format!("final_width={}", diehard_fmt(ladder.final_width)));
            parts.push(format!("contraction={}", diehard_fmt(ladder.contraction)));
        }
        parts.push(format!(
            "surface={}",
            self.surface.as_deref().unwrap_or("unavailable")
        ));
        format!("diehard_dump {}", parts.join(" "))
    }
}

/// LP-DIEHARD-DUMP-1: the per-event identity context (pair ids and leaf
/// ordinal) the atlas layer threads into the dump. The ids are `-1` when the
/// caller cannot see them (the atlas modules do not carry candidate indices).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DiehardIdentity {
    pair_p: i64,
    pair_q: i64,
    leaf: i64,
}

impl Default for DiehardIdentity {
    fn default() -> Self {
        Self {
            pair_p: -1,
            pair_q: -1,
            leaf: -1,
        }
    }
}

/// LP-DIEHARD-DUMP-1: the certificate context a stall record reads.
#[derive(Debug, Clone, Copy)]
struct DiehardContext {
    root: Point4,
    enclosure: [Interval; 4],
    domain: [Interval; 4],
}

thread_local! {
    /// The in-process record sink (test hook; empty in production).
    static DIEHARD_RECORDS: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// Whether the in-process record sink is armed.
    static DIEHARD_ARMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The current (pair_p, pair_q, leaf) identity context.
    static DIEHARD_IDENTITY: std::cell::Cell<DiehardIdentity> = const {
        std::cell::Cell::new(DiehardIdentity {
            pair_p: -1,
            pair_q: -1,
            leaf: -1,
        })
    };
    /// The current certificate context (set by the leaf-trace entries).
    static DIEHARD_CONTEXT: std::cell::Cell<Option<DiehardContext>> =
        const { std::cell::Cell::new(None) };
}

/// LP-DIEHARD-DUMP-1: whether the dump instrumentation is live on this thread.
fn diehard_dump_active() -> bool {
    DIEHARD_ARMED.with(|armed| armed.get()) || std::env::var_os("LOOK_TRACE").is_some()
}

/// LP-DIEHARD-DUMP-1: arms the in-process record sink (test hook).
pub fn arm_diehard_dump() {
    DIEHARD_ARMED.with(|armed| armed.set(true));
    DIEHARD_RECORDS.with(|records| records.borrow_mut().clear());
}

/// LP-DIEHARD-DUMP-1: disarms and clears the sink and every context.
pub fn reset_diehard_dump() {
    DIEHARD_ARMED.with(|armed| armed.set(false));
    DIEHARD_RECORDS.with(|records| records.borrow_mut().clear());
    DIEHARD_IDENTITY.with(|identity| identity.set(DiehardIdentity::default()));
    DIEHARD_CONTEXT.with(|context| context.set(None));
}

/// LP-DIEHARD-DUMP-1: the captured record lines (test hook).
pub fn diehard_dump_records() -> Vec<String> {
    DIEHARD_RECORDS.with(|records| records.borrow().clone())
}

/// LP-DIEHARD-DUMP-1: drains the captured record lines.
pub fn take_diehard_dump_records() -> Vec<String> {
    DIEHARD_RECORDS.with(|records| std::mem::take(&mut *records.borrow_mut()))
}

/// LP-DIEHARD-DUMP-1: sets the `(pair_p, pair_q, leaf)` identity context.
pub fn set_diehard_identity(pair_p: i64, pair_q: i64, leaf: i64) {
    DIEHARD_IDENTITY.with(|identity| {
        identity.set(DiehardIdentity {
            pair_p,
            pair_q,
            leaf,
        })
    });
}

/// LP-DIEHARD-DUMP-1: clears the identity context.
pub fn clear_diehard_identity() {
    DIEHARD_IDENTITY.with(|identity| identity.set(DiehardIdentity::default()));
}

/// LP-DIEHARD-DUMP-1: sets the leaf ordinal, preserving the pair identity
/// (the characteristic leaf loop wires this).
pub fn set_diehard_leaf(leaf: i64) {
    DIEHARD_IDENTITY.with(|identity| {
        let mut current = identity.get();
        current.leaf = leaf;
        identity.set(current);
    });
}

/// LP-DIEHARD-DUMP-1: emits one record to the sink and, under `LOOK_TRACE`, to
/// the stderr trace stream. No decision path reads it.
pub fn emit_diehard_dump(record: &DiehardRecord) {
    if !diehard_dump_active() {
        return;
    }
    let line = record.render();
    if DIEHARD_ARMED.with(|armed| armed.get()) {
        DIEHARD_RECORDS.with(|records| records.borrow_mut().push(line.clone()));
    }
    if std::env::var_os("LOOK_TRACE").is_some() {
        eprintln!("[trace] {line}");
    }
}

/// LP-DIEHARD-DUMP-1: the interval-Jacobian entry half-widths over the 1-ULP
/// cell centred on `root` (the enclosure-error scale of the point Jacobian).
fn diehard_jacobian_halfwidths<P: CharacteristicPair>(pair: &P, root: Point4) -> [[f64; 4]; 3] {
    let cell: [Interval; 4] = std::array::from_fn(|k| [next_down(root[k]), next_up(root[k])]);
    let jacobian = pair.jacobian(&cell);
    std::array::from_fn(|row| {
        std::array::from_fn(|col| (jacobian[row][col][1] - jacobian[row][col][0]) * 0.5)
    })
}

/// LP-DIEHARD-DUMP-1: the four compensated `3 x 3` point minors.
fn diehard_compensated_minors<P: CharacteristicPair>(pair: &P, root: Point4) -> [DoubleDouble; 4] {
    let jacobian = point_jacobian(pair, root);
    std::array::from_fn(|axis| det3_dd(&minor3(&jacobian, axis)))
}

/// LP-DIEHARD-DUMP-1: assembles one record from the current identity context.
fn diehard_record<P: CharacteristicPair>(
    pair: &P,
    trigger: DiehardTrigger,
    root: Point4,
    enclosure: &[Interval; 4],
    domain: &[Interval; 4],
    direction: i8,
    ladder: Option<DiehardLadder>,
) -> DiehardRecord {
    let identity = DIEHARD_IDENTITY.with(|cell| cell.get());
    DiehardRecord {
        trigger,
        pair_p: identity.pair_p,
        pair_q: identity.pair_q,
        leaf: identity.leaf,
        direction,
        root,
        enclosure: *enclosure,
        box_half: std::array::from_fn(|k| (domain[k][1] - domain[k][0]) * 0.5),
        minors: diehard_compensated_minors(pair, root),
        jac_half: diehard_jacobian_halfwidths(pair, root),
        ladder,
        surface: pair.diehard_surface().map(|surface| surface.render()),
    }
}

/// The fixed Householder complement `Q` of a unit tangent: the three columns of
/// the Householder reflection `H` that are not the reflected axis, in increasing
/// column order. `Q` has orthonormal columns spanning `tau^perp`.
pub fn householder_complement(tau: [f64; 4]) -> [[f64; 3]; 4] {
    let mut axis = 0usize;
    for index in 1..4 {
        if tau[index].abs() > tau[axis].abs() {
            axis = index;
        }
    }
    let sign = if tau[axis] >= 0.0 { 1.0 } else { -1.0 };
    let mut v = tau;
    v[axis] -= sign;
    let v_norm2 = dot4(v, v);
    let mut q = [[0.0; 3]; 4];
    if v_norm2 <= f64::MIN_POSITIVE {
        // `tau` is already `+/- e_axis`: the complement is the standard basis.
        let mut column = 0usize;
        for source in 0..4 {
            if source == axis {
                continue;
            }
            q[source][column] = 1.0;
            column += 1;
        }
        return q;
    }
    let mut column = 0usize;
    for source in 0..4 {
        if source == axis {
            continue;
        }
        for row in 0..4 {
            let identity = if row == source { 1.0 } else { 0.0 };
            q[row][column] = identity - 2.0 * v[row] * v[source] / v_norm2;
        }
        column += 1;
    }
    q
}

/// The axis-aligned bounding box of the slab `x_pred + Q [-r, r]^3`.
fn slab_aabb(predictor: Point4, q: &[[f64; 3]; 4], radius: f64) -> [Interval; 4] {
    std::array::from_fn(|k| {
        let extent = (0..3).map(|j| q[k][j] * q[k][j]).sum::<f64>().sqrt() * radius;
        [
            next_down(predictor[k] - extent),
            next_up(predictor[k] + extent),
        ]
    })
}

/// The sound a-priori Hessian operator bound `H` over the slab: the maximum
/// componentwise sum of absolute entries of the interval Hessian, an upper
/// bound on the spectral norm of every `Q^T H_c Q`.
fn hessian_operator_bound(hessian: &[[[Interval; 4]; 4]; 3]) -> f64 {
    let mut bound = 0.0_f64;
    for component in hessian {
        let mut sum = 0.0_f64;
        for row in component {
            for entry in row {
                sum += iv_abs_bound(*entry);
            }
        }
        bound = bound.max(sum);
    }
    bound
}

// ---------------------------------------------------------------------------
// The slab certificate.
// ---------------------------------------------------------------------------

/// The typed rejection of one slab step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SlabRejection {
    /// The cofactor tangent vanished: the Jacobian has rank at most two.
    RankDeficient,
    /// The acceptance quadratic has no contraction margin (`l0 >= 1`).
    ContractionFailed {
        /// The dimensionless contraction product `l0 = L H e`.
        l0: f64,
    },
    /// The acceptance quadratic has nonpositive discriminant (`Disc <= 0`).
    DiscriminantNonpositive {
        /// The quadratic discriminant.
        disc: f64,
    },
    /// The componentwise C-TUBE interval verification failed on `axis`.
    ComponentwiseUncertified {
        /// The failing complement coordinate.
        axis: usize,
    },
    /// The proposed step is below the configured floor.
    StepBelowMinimum,
}

impl SlabRejection {
    /// The stable machine slug of this rejection.
    pub fn code(self) -> &'static str {
        match self {
            SlabRejection::RankDeficient => "slab_rank_deficient",
            SlabRejection::ContractionFailed { .. } => "slab_contraction_failed",
            SlabRejection::DiscriminantNonpositive { .. } => "slab_discriminant_nonpositive",
            SlabRejection::ComponentwiseUncertified { .. } => "slab_componentwise_uncertified",
            SlabRejection::StepBelowMinimum => "slab_step_below_minimum",
        }
    }
}

/// LP-TRACE-EXIT-2: the typed reason the exit-sealing layer could not seal one
/// leaf-plane crossing. The route's `trace_exit_unresolved` counters are
/// attributed by this class so the histogram names the systematic cause rather
/// than guessing (the packet's cost model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExitSealReason {
    /// No failure: the crossing sealed (the `TraceExitSeed` was emitted).
    #[default]
    None,
    /// The bisection reached the step floor before a sub-slab stayed inside the
    /// margin (a graze at the minimum interval width).
    StraddleMinWidth,
    /// The bisection exhausted its halving budget while still straddling the
    /// exit face.
    StraddleAfterBudget,
    /// The straddling reach named no candidate domain face.
    NoFaceSolution,
    /// The direction produced no candidate crossing (the branch ordering was
    /// empty before a seal).
    OrderingEmpty,
    /// The exit-time direction-pinned system was refused (`certify_direction_root`).
    ContractionRefused,
    /// A counted site outside the named classes (the literal site tag rides the
    /// `exit_seal_diag` line).
    Other,
}

impl ExitSealReason {
    /// The stable machine slug of this reason (empty for [`ExitSealReason::None`]).
    pub fn code(self) -> &'static str {
        match self {
            ExitSealReason::None => "",
            ExitSealReason::StraddleMinWidth => "straddle_min_width",
            ExitSealReason::StraddleAfterBudget => "straddle_after_budget",
            ExitSealReason::NoFaceSolution => "no_face_solution",
            ExitSealReason::OrderingEmpty => "ordering_empty",
            ExitSealReason::ContractionRefused => "contraction_refused",
            ExitSealReason::Other => "other",
        }
    }
}

/// The bounded configuration of the slab certificate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlabConfig {
    /// The smallest admissible step.
    pub h_min: f64,
    /// The largest admissible step.
    pub h_max: f64,
    /// The step growth factor applied on a healthy margin.
    pub h_grow: f64,
    /// The step shrink factor applied on a rejection.
    pub h_shrink: f64,
    /// The maximum number of slabs per orientation.
    pub max_slabs: usize,
    /// The maximum number of steps per trace.
    pub max_steps: usize,
    /// The §10.6 selection scale near `2 r_-`.
    pub radius_scale: f64,
    /// The domain-exit margin.
    pub domain_margin: f64,
}

impl Default for SlabConfig {
    fn default() -> Self {
        SlabConfig {
            h_min: 1.0e-5,
            h_max: 0.25,
            h_grow: 1.5,
            h_shrink: 0.5,
            max_slabs: 4096,
            max_steps: 8192,
            radius_scale: 2.0,
            domain_margin: 0.05,
        }
    }
}

/// The §10.2 acceptance quadratic solved at one slab step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcceptanceQuadratic {
    /// The dimensionless contraction product `l0 = L H e`.
    pub l0: f64,
    /// The quadratic discriminant `Disc = 1 - 2 l0`.
    pub disc: f64,
    /// The smaller admissible radius `r_-`.
    pub r_minus: f64,
    /// The larger admissible radius `r_+`.
    pub r_plus: f64,
    /// The selected radius (`min(r_+, 2 r_-)`, the §10.6 rule).
    pub r_selected: f64,
}

/// Solves the §10.2 acceptance quadratic with the §10.6 selection rule. `e` is
/// `|y_N|`, `c = L H / 2`, and `radius_scale` is the `2 r_-` rule constant.
pub fn acceptance_radius(
    e: f64,
    c: f64,
    radius_scale: f64,
) -> Result<AcceptanceQuadratic, SlabRejection> {
    if !e.is_finite() || !c.is_finite() || e < 0.0 || c < 0.0 {
        return Err(SlabRejection::StepBelowMinimum);
    }
    let l0 = 2.0 * c * e;
    if l0 >= 1.0 {
        return Err(SlabRejection::ContractionFailed { l0 });
    }
    let disc = 1.0 - 2.0 * l0;
    if disc <= 0.0 {
        return Err(SlabRejection::DiscriminantNonpositive { disc });
    }
    let root = disc.sqrt();
    // The stable quadratic roots (the §10.5 flat-geometry failure of the
    // cancellation-prone `(1 - sqrt(Disc)) / (2 c)` form is exactly what the
    // §10.6 selection rule must avoid): `r_- = 2 e / (1 + sqrt(Disc))`,
    // `r_+ = 2 e / (1 - sqrt(Disc))`.
    let radius_floor = 1.0e-9;
    let (r_minus, r_plus) = if c > 0.0 {
        let two_e = 2.0 * e;
        let r_minus = (two_e / (1.0 + root)).max(radius_floor);
        let r_plus = if 1.0 - root > 0.0 {
            (two_e / (1.0 - root)).max(r_minus)
        } else {
            f64::INFINITY
        };
        (r_minus, r_plus)
    } else {
        // A vanishing quadratic term: any radius above `e` contains the point
        // Newton correction, so the smaller root is the correction itself.
        let base = e + radius_floor;
        (base, 2.0 * base)
    };
    let scale = radius_scale.max(1.0);
    let r_selected = r_plus.min(scale * r_minus).max(r_minus);
    Ok(AcceptanceQuadratic {
        l0,
        disc,
        r_minus,
        r_plus,
        r_selected,
    })
}

/// The componentwise interval C-TUBE verification in the complement
/// coordinates: `K(Y) = y_N + (I - R D_yG) Y subset int(Y)`. Returns the
/// certified enclosure `K` or the failing coordinate.
#[allow(clippy::too_many_arguments)]
pub fn verify_c_tube<P: CharacteristicPair>(
    pair: &P,
    predictor: Point4,
    q: &[[f64; 3]; 4],
    r_inv: &[[f64; 3]; 3],
    y_n: [f64; 3],
    radius: f64,
) -> Result<[Interval; 3], SlabRejection> {
    let aabb = slab_aabb(predictor, q, radius);
    let jacobian = pair.jacobian(&aabb);
    let mut y_jacobian = [[deg(0.0); 3]; 3];
    for (row, y_row) in y_jacobian.iter_mut().enumerate() {
        for (col, y_entry) in y_row.iter_mut().enumerate() {
            let mut acc = deg(0.0);
            for source in 0..4 {
                acc = iv_add(acc, iv_mul(jacobian[row][source], deg(q[source][col])));
            }
            *y_entry = acc;
        }
    }
    let y_box = [-radius, radius];
    let mut enclosure = [deg(0.0); 3];
    for coordinate in 0..3 {
        let mut acc = deg(y_n[coordinate]);
        for column in 0..3 {
            let mut product = deg(0.0);
            for row in 0..3 {
                product = iv_add(
                    product,
                    iv_mul(deg(r_inv[coordinate][row]), y_jacobian[row][column]),
                );
            }
            let identity = if coordinate == column {
                deg(1.0)
            } else {
                deg(0.0)
            };
            acc = iv_add(acc, iv_mul(iv_sub(identity, product), y_box));
        }
        if !(acc[0] > -radius && acc[1] < radius) {
            return Err(SlabRejection::ComponentwiseUncertified { axis: coordinate });
        }
        enclosure[coordinate] = acc;
    }
    Ok(enclosure)
}

/// One certified slab step: the predictor, the certified anchor, the tight
/// certified zero enclosure and the step reach.
#[derive(Debug, Clone, PartialEq)]
pub struct Slab {
    /// The step start.
    pub start: Point4,
    /// The predictor `start + h tau`.
    pub predictor: Point4,
    /// The certified anchor (the point Newton correction).
    pub anchor: Point4,
    /// The fixed Householder complement.
    pub complement: [[f64; 3]; 4],
    /// The tight certified enclosure of the zero in the slab.
    pub certified: [Interval; 4],
    /// The step-reach box (start, predictor and certified union).
    pub reach: [Interval; 4],
    /// The selected slab radius.
    pub radius: f64,
    /// The smaller admissible radius.
    pub r_minus: f64,
    /// The larger admissible radius.
    pub r_plus: f64,
    /// The §10.6 selection ratio `r_selected / r_-`.
    pub r_selected_over_r_minus: f64,
    /// The dimensionless contraction product.
    pub l0: f64,
    /// The achieved contraction margin `r_selected - e`.
    pub margin: f64,
    /// The unit tangent used for the step.
    pub tangent: [f64; 4],
}

/// Certifies one slab step from `anchor` along `tangent` with step `step`.
pub fn certify_slab<P: CharacteristicPair>(
    pair: &P,
    anchor: Point4,
    tangent: [f64; 4],
    step: f64,
    config: &SlabConfig,
) -> Result<Slab, SlabRejection> {
    certify_slab_inner(pair, anchor, tangent, step, None, config)
}

/// Certifies one slab step with an explicit radius override: the componentwise
/// C-TUBE marginal-case construction. The acceptance quadratic is still
/// consulted for the contraction and discriminant gates; the override replaces
/// only the §10.6 selected radius.
pub fn certify_slab_with_radius<P: CharacteristicPair>(
    pair: &P,
    anchor: Point4,
    tangent: [f64; 4],
    step: f64,
    radius: f64,
    config: &SlabConfig,
) -> Result<Slab, SlabRejection> {
    certify_slab_inner(pair, anchor, tangent, step, Some(radius), config)
}

fn certify_slab_inner<P: CharacteristicPair>(
    pair: &P,
    anchor: Point4,
    tangent: [f64; 4],
    step: f64,
    radius_override: Option<f64>,
    config: &SlabConfig,
) -> Result<Slab, SlabRejection> {
    if !step.is_finite() || step < config.h_min {
        return Err(SlabRejection::StepBelowMinimum);
    }
    let tau = normalize4(tangent).ok_or(SlabRejection::RankDeficient)?;
    let predictor = [
        anchor[0] + step * tau[0],
        anchor[1] + step * tau[1],
        anchor[2] + step * tau[2],
        anchor[3] + step * tau[3],
    ];
    let q = householder_complement(tau);

    let jacobian = point_jacobian(pair, predictor);
    let mut m = [[0.0; 3]; 3];
    for (row, m_row) in m.iter_mut().enumerate() {
        for (col, m_entry) in m_row.iter_mut().enumerate() {
            *m_entry = (0..4).map(|k| jacobian[row][k] * q[k][col]).sum();
        }
    }
    let r_inv = mat3_inverse(&m).ok_or(SlabRejection::RankDeficient)?;

    let g = pair.residual(predictor);
    let y_n = mat3_vec(&r_inv, [-g[0], -g[1], -g[2]]);
    let e = norm3(y_n);
    let lipschitz = mat3_norm_inf(&r_inv);

    let proposal = slab_aabb(predictor, &q, step.max(config.h_min));
    let hessian = pair.hessian(&proposal);
    let hessian_bound = hessian_operator_bound(&hessian);
    let contraction = 0.5 * lipschitz * hessian_bound;
    let quadratic = acceptance_radius(e, contraction, config.radius_scale)?;
    let radius = radius_override.unwrap_or(quadratic.r_selected);

    let enclosure = verify_c_tube(pair, predictor, &q, &r_inv, y_n, radius)?;
    let mut certified = [deg(0.0); 4];
    for (row, slot) in certified.iter_mut().enumerate() {
        let mut acc = deg(predictor[row]);
        for column in 0..3 {
            acc = iv_add(acc, iv_mul(deg(q[row][column]), enclosure[column]));
        }
        *slot = acc;
    }
    let anchor_new = [
        predictor[0] + (0..3).map(|j| q[0][j] * y_n[j]).sum::<f64>(),
        predictor[1] + (0..3).map(|j| q[1][j] * y_n[j]).sum::<f64>(),
        predictor[2] + (0..3).map(|j| q[2][j] * y_n[j]).sum::<f64>(),
        predictor[3] + (0..3).map(|j| q[3][j] * y_n[j]).sum::<f64>(),
    ];
    let mut reach = [deg(0.0); 4];
    for k in 0..4 {
        reach[k] = [
            anchor[k].min(predictor[k]).min(certified[k][0]),
            anchor[k].max(predictor[k]).max(certified[k][1]),
        ];
    }

    Ok(Slab {
        start: anchor,
        predictor,
        anchor: anchor_new,
        complement: q,
        certified,
        reach,
        radius,
        r_minus: quadratic.r_minus,
        r_plus: quadratic.r_plus,
        r_selected_over_r_minus: if quadratic.r_minus > 0.0 {
            radius / quadratic.r_minus
        } else {
            1.0
        },
        l0: quadratic.l0,
        margin: radius - e,
        tangent: tau,
    })
}

// ---------------------------------------------------------------------------
// Continuation.
// ---------------------------------------------------------------------------

/// The seed class of a trace start: a boundary seed traces inward only, an
/// interior critical seed traces both orientations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedKind {
    /// A codimension-1 face seed: `axis * 2 + side` (`side` 0 low, 1 high).
    Boundary {
        /// The fixed coordinate axis.
        axis: usize,
        /// The face side (0 low, 1 high).
        side: usize,
    },
    /// A strictly interior critical seed.
    Interior,
}

/// The bounded continuation configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContinuationConfig {
    /// The slab certificate configuration.
    pub slab: SlabConfig,
    /// The maximum step halvings per slab.
    pub max_halvings: usize,
    /// The minimum slab count before a loop-closure test may fire.
    pub closure_min_slabs: usize,
    /// The step floor of the domain-exit bisection. A truncated slab below this
    /// step is not attempted, so an exit whose face lies within the floor of the
    /// last certified anchor is reported unsealed (`exit_certified = false`).
    pub exit_bisection_floor: f64,
}

impl Default for ContinuationConfig {
    fn default() -> Self {
        ContinuationConfig {
            slab: SlabConfig::default(),
            max_halvings: 24,
            closure_min_slabs: 6,
            exit_bisection_floor: 1.0e-9,
        }
    }
}

/// The certified outcome of one seed's continuation.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceOutcome {
    /// The certified anchors, seed first.
    pub anchors: Vec<Point4>,
    /// The certified slabs, in trace order.
    pub slabs: Vec<Slab>,
    /// Whether the trace closed by slab containment of a certified anchor.
    pub closed: bool,
    /// Whether a rank-deficient tangent or a multiply-covered anchor emitted
    /// the `incidence_ambiguous` signal.
    pub ambiguous: bool,
    /// The slabs certified.
    pub steps: usize,
    /// The smallest cofactor-tangent norm seen.
    pub rank_floor_minimum: f64,
    /// The smallest §10.6 selection ratio seen.
    pub r_selected_over_r_minus: f64,
    /// The slab-rejection histogram `[contraction, discriminant,
    /// componentwise, other]`.
    pub rejections: [usize; 4],
    /// The `[0,1]^4` domain face the trace exited through, if the trace reached
    /// the domain edge: encoded `axis * 2 + side` (`side` 0 low, 1 high), the
    /// landed [`SeedKind::Boundary`] encoding. `None` for a closed loop, a
    /// budget or rank termination, or a trace that never reached the edge.
    pub exit_face: Option<u8>,
    /// The certified anchor nearest the exit face, absolute `(u, v, s, t)`.
    pub exit_anchor: Option<Point4>,
    /// The slab tangent at the exit anchor: the future handoff's gauge.
    pub exit_tangent: Option<Point4>,
    /// Whether the final truncated slab passed the componentwise C-TUBE
    /// verification and stayed inside the domain. `false` is an HONEST unsealed
    /// exit: the march exhausted the bisection floor short of the face.
    pub exit_certified: bool,
}

/// LP-FLUX-CLOSURE-1: the closure fact of one trace, a corollary of the landed
/// section-12 branch-chaining. `closed` alone is the margin-expanded heuristic
/// (a scheduling fact); this three-state certificate separates the heuristic
/// from a certified return to the start neighborhood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosureCertificate {
    /// The trace did not close.
    Open,
    /// The landed margin-expanded closure only: `closed` is set but the
    /// `K(X_end) cap K(X_0)` intersection is empty (or the chain is ambiguous).
    ClosedHeuristic,
    /// The certified closure: the final slab's certified box `K(X_end)` meets
    /// the first slab's certified box `K(X_0)`, outward-rounded, with an
    /// unambiguous chain. Only this state may close a trim boundary.
    ClosedCertified,
}

impl ClosureCertificate {
    /// Whether this is the certified closure (the only eligibility-bearing one).
    pub fn is_certified(self) -> bool {
        matches!(self, ClosureCertificate::ClosedCertified)
    }

    /// The stable machine sub-tag of this closure fact.
    pub fn code(self) -> &'static str {
        match self {
            ClosureCertificate::Open => "open",
            ClosureCertificate::ClosedHeuristic => "closed_heuristic",
            ClosureCertificate::ClosedCertified => "closed_certified",
        }
    }
}

impl TraceOutcome {
    /// LP-FLUX-CLOSURE-1: the trace's closure certificate, computed on demand
    /// (the flag is cheap and is not stored, so every existing `TraceOutcome`
    /// literal is unchanged). A trace is `ClosedCertified` exactly when the
    /// heuristic `closed` holds, the chain is unambiguous, and the final slab's
    /// certified box `K(X_end)` meets the first slab's certified box `K(X_0)`
    /// outward-rounded ([`certified_boxes_meet`]); an empty intersection is the
    /// heuristic-only [`ClosureCertificate::ClosedHeuristic`].
    pub fn closure_certificate(&self) -> ClosureCertificate {
        if !self.closed {
            return ClosureCertificate::Open;
        }
        if self.ambiguous || self.slabs.len() < 2 {
            return ClosureCertificate::ClosedHeuristic;
        }
        let (Some(first), Some(last)) = (self.slabs.first(), self.slabs.last()) else {
            return ClosureCertificate::ClosedHeuristic;
        };
        if certified_boxes_meet(&first.certified, &last.certified) {
            ClosureCertificate::ClosedCertified
        } else {
            ClosureCertificate::ClosedHeuristic
        }
    }

    /// LP-FLUX-CLOSURE-1: the eligibility-facing closure: only a certified
    /// closure may close a trim boundary. The heuristic folds to `false`.
    pub fn eligible_closed(&self) -> bool {
        self.closure_certificate().is_certified()
    }
}

fn grow_step(used: f64, slab: &Slab, config: &SlabConfig) -> f64 {
    let ratio = if slab.radius > 0.0 {
        (slab.margin / slab.radius).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (used * (1.0 + 0.5 * ratio)).min(config.h_max)
}

fn record_rejection(histogram: &mut [usize; 4], rejection: SlabRejection) {
    let slot = match rejection {
        SlabRejection::ContractionFailed { .. } => 0,
        SlabRejection::DiscriminantNonpositive { .. } => 1,
        SlabRejection::ComponentwiseUncertified { .. } => 2,
        _ => 3,
    };
    histogram[slot] += 1;
}

/// The step length of a certified slab: `|predictor - start|` along the unit
/// tangent (the accepted step is not stored on the slab).
fn slab_step(slab: &Slab) -> f64 {
    let delta = [
        slab.predictor[0] - slab.start[0],
        slab.predictor[1] - slab.start[1],
        slab.predictor[2] - slab.start[2],
        slab.predictor[3] - slab.start[3],
    ];
    dot4(delta, slab.tangent).abs()
}

/// Bisects the boundary-straddling slab from its certified start anchor toward
/// the exit face. The step halves from the accepted step until a truncated slab
/// stays inside the domain margin (a sealed exit) or the step reaches the
/// bisection floor (an honest unsealed exit). Returns the certified anchor
/// nearest the face, the slab tangent there, and whether the exit sealed.
fn bisect_exit<P: CharacteristicPair>(
    pair: &P,
    anchor: Point4,
    tangent: [f64; 4],
    step: f64,
    config: &ContinuationConfig,
) -> (Point4, [f64; 4], bool) {
    let mut try_step = step;
    let mut exit_anchor = anchor;
    let mut exit_tangent = tangent;
    let mut sealed = false;
    for _ in 0..config.max_halvings {
        try_step *= config.slab.h_shrink;
        if !try_step.is_finite() || try_step < config.exit_bisection_floor {
            break;
        }
        if let Ok(sub) = certify_slab(pair, anchor, tangent, try_step, &config.slab) {
            exit_anchor = sub.anchor;
            exit_tangent = sub.tangent;
            if reach_within(&sub.reach, config.slab.domain_margin) {
                sealed = true;
                break;
            }
        }
    }
    (exit_anchor, exit_tangent, sealed)
}

/// Continues one certified seed along the contact one-manifold.
pub fn continue_trace<P: CharacteristicPair>(
    pair: &P,
    seed: Point4,
    kind: SeedKind,
    config: &ContinuationConfig,
) -> TraceOutcome {
    let mut outcome = TraceOutcome {
        anchors: vec![seed],
        slabs: Vec::new(),
        closed: false,
        ambiguous: false,
        steps: 0,
        rank_floor_minimum: f64::INFINITY,
        r_selected_over_r_minus: f64::INFINITY,
        rejections: [0; 4],
        exit_face: None,
        exit_anchor: None,
        exit_tangent: None,
        exit_certified: false,
    };
    let Some(tau0) = cofactor_tangent(pair, seed) else {
        outcome.ambiguous = true;
        outcome.rank_floor_minimum = 0.0;
        return outcome;
    };
    outcome.rank_floor_minimum = 1.0;

    let directions: Vec<f64> = match kind {
        SeedKind::Interior => vec![1.0, -1.0],
        SeedKind::Boundary { axis, side } => {
            let want = if side == 0 { 1.0 } else { -1.0 };
            vec![if tau0[axis] * want >= 0.0 { 1.0 } else { -1.0 }]
        }
    };

    let mut forward_reach: Option<[Interval; 4]> = None;
    let mut forward_end: Option<Point4> = None;
    let mut backward_reach: Option<[Interval; 4]> = None;
    let mut backward_end: Option<Point4> = None;

    for sign in directions {
        let mut current = seed;
        let mut tau = scale4(tau0, sign);
        let mut step = config.slab.h_max * 0.5;
        let mut local_closed = false;
        loop {
            if outcome.steps >= config.slab.max_steps
                || outcome.slabs.len() >= config.slab.max_slabs
            {
                break;
            }
            let mut attempt = step;
            let mut accepted: Option<Slab> = None;
            let mut rank_deficient = false;
            for _ in 0..config.max_halvings {
                match certify_slab(pair, current, tau, attempt, &config.slab) {
                    Ok(slab) => {
                        accepted = Some(slab);
                        break;
                    }
                    Err(rejection @ SlabRejection::RankDeficient) => {
                        record_rejection(&mut outcome.rejections, rejection);
                        rank_deficient = true;
                        break;
                    }
                    Err(rejection) => {
                        record_rejection(&mut outcome.rejections, rejection);
                        attempt *= config.slab.h_shrink;
                        if attempt < config.slab.h_min {
                            break;
                        }
                    }
                }
            }
            if rank_deficient {
                outcome.ambiguous = true;
                outcome.rank_floor_minimum = 0.0;
                break;
            }
            let Some(slab) = accepted else {
                break;
            };
            if outside_domain(&slab.reach, config.slab.domain_margin) {
                if outcome.exit_face.is_none() {
                    let straddle = outcome
                        .slabs
                        .last()
                        .map(|last| (last.start, last.tangent, last.reach, slab_step(last)));
                    if let Some((start, tangent, reach, straddle_step)) = straddle {
                        if let Some(face) = exit_face(&reach, config.slab.domain_margin) {
                            let (exit_anchor, exit_tangent, sealed) =
                                bisect_exit(pair, start, tangent, straddle_step, config);
                            outcome.exit_face = Some(face);
                            outcome.exit_anchor = Some(exit_anchor);
                            outcome.exit_tangent = Some(exit_tangent);
                            outcome.exit_certified = sealed;
                        }
                    }
                }
                break;
            }
            outcome.steps += 1;
            outcome.r_selected_over_r_minus = outcome
                .r_selected_over_r_minus
                .min(slab.r_selected_over_r_minus);
            if outcome.slabs.len() >= config.closure_min_slabs
                && outcome
                    .anchors
                    .iter()
                    .take(outcome.anchors.len().saturating_sub(1))
                    .any(|anchor| contains_point(&slab.reach, anchor, config.slab.domain_margin))
            {
                local_closed = true;
            }
            let Some(next_tangent) = cofactor_tangent(pair, slab.anchor) else {
                outcome.ambiguous = true;
                outcome.rank_floor_minimum = 0.0;
                break;
            };
            outcome.rank_floor_minimum = outcome.rank_floor_minimum.min(1.0);
            let mut tangent = next_tangent;
            if dot4(tangent, tau) < 0.0 {
                tangent = scale4(tangent, -1.0);
            }
            tau = tangent;
            current = slab.anchor;
            step = grow_step(attempt, &slab, &config.slab);
            outcome.anchors.push(slab.anchor);
            outcome.slabs.push(slab);
            if local_closed {
                break;
            }
        }
        if local_closed {
            outcome.closed = true;
        }
        if sign > 0.0 {
            forward_end = outcome.anchors.last().copied();
            forward_reach = outcome.slabs.last().map(|slab| slab.reach);
        } else {
            backward_end = outcome.anchors.last().copied();
            backward_reach = outcome.slabs.last().map(|slab| slab.reach);
        }
    }

    if !outcome.closed {
        if let (Some(reach), Some(end)) = (forward_reach, backward_end) {
            if contains_point(&reach, &end, config.slab.domain_margin) {
                outcome.closed = true;
            }
        }
        if let (Some(reach), Some(end)) = (backward_reach, forward_end) {
            if contains_point(&reach, &end, config.slab.domain_margin) {
                outcome.closed = true;
            }
        }
    }
    if outcome.rank_floor_minimum.is_infinite() {
        outcome.rank_floor_minimum = 0.0;
    }
    if outcome.r_selected_over_r_minus.is_infinite() {
        outcome.r_selected_over_r_minus = 1.0;
    }
    outcome
}

// ---------------------------------------------------------------------------
// LP-H7-RENDER-1 (Part B) -- the leaf-plane trace exits.
//
// The landed tracer constrains its domain to the global `[0,1]^4` and reports
// at most one exit. The trace-exit bootstrap route needs the LEAF box as the
// domain and BOTH crossings of a near-graze, each certified by arc bisection
// with a branch ordering so overlapping exit enclosures stay distinguishable.
// ---------------------------------------------------------------------------

/// LP-H7-RENDER-1 (Part B): one certified leaf-plane trace exit: the leaf face
/// crossed, the sealed exit anchor, its certified enclosure and the branch
/// ordering (slab index / arc parameter), not just the box.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceExitSeed {
    /// The leaf face index `axis * 2 + side` (`side` 0 low, 1 high).
    pub face: usize,
    /// The certified exit anchor, absolute `(u, v, s, t)`.
    pub point: Point4,
    /// The certified enclosure of the crossing.
    pub domain: [Interval; 4],
    /// The branch ordering of this exit (distinct across an overlapping graze).
    pub order: usize,
    /// LP-SLAB-CHAIN-1: the pivot axis `a = face / 2` of the pivot-a parametric
    /// seal `Cert_a(B_phi x T_B)`. `domain` carries the pivot-a normal form:
    /// `domain[a]` is the pivot interval `T_B` (containing the face value
    /// `c = x_a`) and `domain[other]` is the 3-box `B_phi` in the complement
    /// coordinates. The carrying condition is `M_a != 0` on `B_phi` (the landed
    /// [`characteristic::pivot_minor_sign_definite`]), NOT `rank DF = 3`.
    pub pivot: usize,
}

/// LP-H7-RENDER-1 (Part B): the outcome of one leaf-scoped two-direction trace.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LeafTraceOutcome {
    /// The certified exits, in branch (discovery) order.
    pub exits: Vec<TraceExitSeed>,
    /// Whether a straddling exit reach failed to seal at the bisection floor.
    pub unresolved: bool,
    /// The slabs certified over both directions.
    pub slabs: usize,
    /// LP-TRACE-EXIT-2: the typed attribution of the first failed seal (the
    /// `trace_exit_unresolved` reason class). [`ExitSealReason::None`] when
    /// every attempted crossing sealed.
    pub reason: ExitSealReason,
    /// LP-TRACE-EXIT-3: the stable site tag of the first failed seal (the
    /// `exit_seal_diag` site vocabulary: `cofactor_tangent_seed`,
    /// `rank_deficient`, `cofactor_tangent_anchor`, `bisect_exit_in`). Empty
    /// when no seal failed (or when the caller supplies the ordering-empty tag).
    pub site: &'static str,
    /// LP-TRACE-EXIT-4: the sub-tag of a `cofactor_tangent_seed` failure
    /// (`zero_norm`, `non_finite`, `computation_refused`). Empty otherwise.
    pub seed_sub_tag: &'static str,
    /// LP-TRACE-EXIT-4: the distance between the certified root and the point
    /// at which the cofactor tangent was actually evaluated. The corrected
    /// entry evaluates AT the certified root, so this is `0.0`; the pre-fix
    /// proposal-evaluating fixture records the transport distance it skipped.
    pub seed_eval_distance: f64,
    /// LP-TRACE-EXIT-4 / LP-CERT-FIXTURE-1: the loud typed marker set when the
    /// cofactor test at the certified root returns `zero_norm`. The certificate
    /// (`certify_direction_root`) verifies the strict Krawczyk inclusion
    /// `K(X) subset int(X)` of the d-pinned square system; by the regularity
    /// corollary of the Krawczyk theorem (Neumaier 1990; Rump 1983) strict
    /// inclusion makes every matrix in the interval Jacobian nonsingular, and a
    /// rank-`<= 2` `DF` would force the pinned `4 x 4` `[DF; d^T]` singular.
    /// The certificate therefore DOES prove `rank DF = 3` -- equivalently
    /// `tau*(DF) != 0` -- at the certified root. `zero_norm` is the float point
    /// test collapsing a genuinely nonzero minor to exactly `0.0`, not a
    /// certificate contradiction and not a proven tangency. The tracer cannot
    /// trust the collapsed tangent, so the route refuses the whole leaf rather
    /// than paper over it.
    pub soundness: Option<&'static str>,
    /// LP-CERT-FIXTURE-1: the function that issued the certificate whose root
    /// produced the [`Self::soundness`] marker. Empty when no marker is set.
    /// The landed issuer is [`CERTIFIED_ROOT_ISSUER`]; the tag lets the census
    /// count `certified_root_cofactor_zero` events per issuing function.
    pub soundness_issuer: &'static str,
    /// LP-TRACE-EXIT-4: the per-direction termination attribution (`+` then
    /// `-`), so an `exits_lt_2` leaf names WHICH direction failed and at what.
    pub direction_terms: [DirectionTermination; 2],
    /// LP-TRACE-EXIT-4: the sealed exits contributed by each direction.
    pub direction_exits: [usize; 2],
}

/// LP-TRACE-EXIT-4: why one leaf-trace direction's loop terminated. This is the
/// per-direction attribution the `exits_lt_2` site previously lacked: a leaf
/// that sealed fewer than two crossings can now say which direction stopped and
/// whether it was a legitimate boundary reach, a budget, or a degeneracy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DirectionTermination {
    /// The direction never ran (a seed tangent failed before the loop).
    #[default]
    NotRun,
    /// The direction reached a leaf face and sealed its exit.
    Sealed,
    /// The direction reached a leaf face whose bisection could not seal.
    Unsealed,
    /// The slab budget was exhausted before a face was reached.
    Budget,
    /// No admissible slab could be certified (the halving reached `h_min`).
    StepFloor,
    /// A rank-deficient predictor survived every halving.
    RankDeficient,
    /// The cofactor tangent at an anchor vanished.
    TangentDegenerate,
    /// The trace closed on itself.
    Closed,
}

impl DirectionTermination {
    /// The stable machine slug of this termination.
    pub fn code(self) -> &'static str {
        match self {
            DirectionTermination::NotRun => "not_run",
            DirectionTermination::Sealed => "sealed",
            DirectionTermination::Unsealed => "unsealed",
            DirectionTermination::Budget => "budget",
            DirectionTermination::StepFloor => "step_floor",
            DirectionTermination::RankDeficient => "rank_deficient",
            DirectionTermination::TangentDegenerate => "tangent_degenerate",
            DirectionTermination::Closed => "closed",
        }
    }
}

impl LeafTraceOutcome {
    /// LP-TRACE-EXIT-4: the order-stable per-direction termination rendering
    /// (`d0:+:sealed,d1:-:budget`), the body of the `exits_lt_2` attribution.
    pub fn direction_summary(&self) -> String {
        self.direction_terms
            .iter()
            .enumerate()
            .map(|(index, term)| {
                let sign = if index == 0 { "+" } else { "-" };
                format!("d{index}:{sign}:{}", term.code())
            })
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// The leaf-box exit face a reach crosses, if any: the landed [`exit_face`]
/// logic against an explicit domain box.
fn exit_face_in(reach: &[Interval; 4], domain: &[Interval; 4], margin: f64) -> Option<u8> {
    for axis in 0..4 {
        if reach[axis][1] > domain[axis][1] + margin {
            return Some((axis * 2 + 1) as u8);
        }
        if reach[axis][0] < domain[axis][0] - margin {
            return Some((axis * 2) as u8);
        }
    }
    None
}

/// Whether a reach stays inside the margin-expanded explicit domain box.
fn reach_within_in(reach: &[Interval; 4], domain: &[Interval; 4], margin: f64) -> bool {
    (0..4).all(|k| reach[k][0] >= domain[k][0] - margin && reach[k][1] <= domain[k][1] + margin)
}

/// The landed [`bisect_exit`] against an explicit domain box. Returns the
/// certified anchor, tangent, whether the exit sealed, the sealed sub-slab's
/// certified enclosure (the point box when nothing sealed), and the typed
/// LP-TRACE-EXIT-2 attribution of a failure.
fn bisect_exit_in<P: CharacteristicPair>(
    pair: &P,
    anchor: Point4,
    tangent: [f64; 4],
    step: f64,
    domain: &[Interval; 4],
    config: &ContinuationConfig,
) -> (Point4, [f64; 4], bool, [Interval; 4], ExitSealReason) {
    let mut try_step = step;
    let mut exit_anchor = anchor;
    let mut exit_tangent = tangent;
    let mut enclosure = deg_box(&anchor);
    let mut sealed = false;
    let mut reason = ExitSealReason::StraddleAfterBudget;
    for _ in 0..config.max_halvings {
        try_step *= config.slab.h_shrink;
        if !try_step.is_finite() || try_step < config.exit_bisection_floor {
            reason = ExitSealReason::StraddleMinWidth;
            break;
        }
        if let Ok(sub) = certify_slab(pair, anchor, tangent, try_step, &config.slab) {
            exit_anchor = sub.anchor;
            exit_tangent = sub.tangent;
            enclosure = sub.certified;
            if reach_within_in(&sub.reach, domain, config.slab.domain_margin) {
                sealed = true;
                reason = ExitSealReason::None;
                break;
            }
        }
    }
    (exit_anchor, exit_tangent, sealed, enclosure, reason)
}

/// The degenerate point box around a point.
fn deg_box(point: &Point4) -> [Interval; 4] {
    [deg(point[0]), deg(point[1]), deg(point[2]), deg(point[3])]
}

/// LP-H7-RENDER-1 (Part B): continues one certified INTERIOR seed along the
/// contact one-manifold BOTH ways, constraining the trace to the LEAF box
/// `domain` (not the global `[0,1]^4`), and certifying every leaf-plane exit by
/// arc bisection. A near-graze yields two exits bracketing the dip, each sealed
/// at the bisection floor, in branch order. An exit that cannot seal is the
/// typed `unresolved` event (never silently dropped).
pub fn continue_trace_leaf<P: CharacteristicPair>(
    pair: &P,
    seed: Point4,
    domain: &[Interval; 4],
    config: &ContinuationConfig,
) -> LeafTraceOutcome {
    match cofactor_tangent_checked(pair, seed) {
        Ok(tau0) => continue_trace_leaf_with_tangent(pair, seed, tau0, domain, config),
        Err(failure) => {
            let mut outcome = LeafTraceOutcome::default();
            outcome.unresolved = true;
            outcome.reason = ExitSealReason::Other;
            outcome.site = "cofactor_tangent_seed";
            outcome.seed_sub_tag = failure.code();
            outcome
        }
    }
}

/// LP-DIEHARD-TANGENT-1: the landed two-direction slab march from an explicit
/// seed tangent `tau0`. [`continue_trace_leaf`] is the cofactor entry (it reads
/// `tau0` from the float point test); the certified-seed fallback
/// ([`continue_trace_leaf_certified_enclosed`]) supplies a tangent certified by
/// the interval cofactor enclosure instead. The march, exit sealing and budgets
/// are byte-identical to the landed entry.
fn continue_trace_leaf_with_tangent<P: CharacteristicPair>(
    pair: &P,
    seed: Point4,
    tau0: [f64; 4],
    domain: &[Interval; 4],
    config: &ContinuationConfig,
) -> LeafTraceOutcome {
    let mut outcome = LeafTraceOutcome::default();
    for (dir_index, sign) in [1.0_f64, -1.0].into_iter().enumerate() {
        let start_exits = outcome.exits.len();
        let mut term = DirectionTermination::Budget;
        let mut current = seed;
        let mut tau = scale4(tau0, sign);
        let mut step = config.slab.h_max * 0.5;
        let mut ladder_attempts: Vec<f64> = Vec::new();
        let mut last_width = 0.0_f64;
        let mut last_contraction = 0.0_f64;
        loop {
            if outcome.slabs >= config.slab.max_slabs {
                break;
            }
            let mut attempt = step;
            let mut accepted: Option<Slab> = None;
            let mut rank_deficient = false;
            ladder_attempts.clear();
            for _ in 0..config.max_halvings {
                if diehard_dump_active() {
                    ladder_attempts.push(attempt);
                }
                match certify_slab(pair, current, tau, attempt, &config.slab) {
                    Ok(slab) => {
                        accepted = Some(slab);
                        break;
                    }
                    // LP-TRACE-EXIT-3: a rank-deficient PREDICTOR is a detection
                    // artifact, not a dead end. `certify_slab` evaluates the
                    // Jacobian at `current + h tau`, which can leave the regular
                    // manifold at a full step; shrinking the step walks the
                    // predictor back toward the certified regular anchor. The
                    // slab certificate is still required to accept, so
                    // soundness is unchanged: a genuinely singular step keeps
                    // shrinking and only refuses once it reaches `h_min`.
                    Err(SlabRejection::RankDeficient) => {
                        attempt *= config.slab.h_shrink;
                        if !attempt.is_finite() || attempt < config.slab.h_min {
                            rank_deficient = true;
                            break;
                        }
                    }
                    Err(_) => {
                        attempt *= config.slab.h_shrink;
                        if attempt < config.slab.h_min {
                            break;
                        }
                    }
                }
            }
            if rank_deficient {
                term = DirectionTermination::RankDeficient;
                outcome.unresolved = true;
                if outcome.reason == ExitSealReason::None {
                    outcome.reason = ExitSealReason::Other;
                    outcome.site = "rank_deficient";
                }
                break;
            }
            let Some(slab) = accepted else {
                term = DirectionTermination::StepFloor;
                if let Some(context) = DIEHARD_CONTEXT.with(|cell| cell.get()) {
                    let record = diehard_record(
                        pair,
                        DiehardTrigger::StepFloor,
                        context.root,
                        &context.enclosure,
                        &context.domain,
                        if sign > 0.0 { 1 } else { -1 },
                        Some(DiehardLadder {
                            attempts: std::mem::take(&mut ladder_attempts),
                            final_width: last_width,
                            contraction: last_contraction,
                        }),
                    );
                    emit_diehard_dump(&record);
                }
                break;
            };
            last_width = slab
                .reach
                .iter()
                .map(|interval| interval[1] - interval[0])
                .fold(0.0_f64, f64::max);
            last_contraction = slab.l0;
            // LP-TRACE-EXIT-2: the crossing is detected on the slab whose OWN
            // certified reach straddles the leaf face. The landed layer waited
            // for a fully-out reach and then named the face on the PREVIOUS
            // slab, so a first step that left the (small) leaf box recorded no
            // face at all and the exit silently fell to `exits.len() < 2`. The
            // bisection then starts from this slab's start anchor (the last
            // certified point, inside the face), shrinking its own step.
            if let Some(face) = exit_face_in(&slab.reach, domain, config.slab.domain_margin) {
                let (exit_anchor, _exit_tangent, sealed, enclosure, seal_reason) = bisect_exit_in(
                    pair,
                    slab.start,
                    slab.tangent,
                    slab_step(&slab),
                    domain,
                    config,
                );
                if sealed {
                    term = DirectionTermination::Sealed;
                    let order = outcome.slabs * 2 + if sign > 0.0 { 1 } else { 0 };
                    outcome.exits.push(TraceExitSeed {
                        face: face as usize,
                        point: exit_anchor,
                        domain: enclosure,
                        order,
                        pivot: (face as usize) / 2,
                    });
                } else {
                    term = DirectionTermination::Unsealed;
                    outcome.unresolved = true;
                    if outcome.reason == ExitSealReason::None {
                        outcome.reason = seal_reason;
                        outcome.site = "bisect_exit_in";
                    }
                }
                break;
            }
            let Some(next_tangent) = cofactor_tangent(pair, slab.anchor) else {
                term = DirectionTermination::TangentDegenerate;
                outcome.unresolved = true;
                if outcome.reason == ExitSealReason::None {
                    outcome.reason = ExitSealReason::Other;
                    outcome.site = "cofactor_tangent_anchor";
                }
                break;
            };
            let mut tangent = next_tangent;
            if dot4(tangent, tau) < 0.0 {
                tangent = scale4(tangent, -1.0);
            }
            tau = tangent;
            current = slab.anchor;
            step = grow_step(attempt, &slab, &config.slab);
            outcome.slabs += 1;
        }
        // LP-TRACE-EXIT-4: record this direction's termination and exit count
        // so an `exits_lt_2` leaf names WHICH direction stopped and at what.
        outcome.direction_terms[dir_index] = term;
        outcome.direction_exits[dir_index] = outcome.exits.len() - start_exits;
    }
    // LP-TRACE-EXIT-2: a trace that terminated (budget, closure or a direction
    // that never reached a face) without sealing two crossings is the
    // `ordering_empty` class: the branch ordering produced no candidate seal.
    if !outcome.unresolved && outcome.exits.len() < 2 && outcome.reason == ExitSealReason::None {
        outcome.reason = ExitSealReason::OrderingEmpty;
    }
    outcome
}

/// LP-CERT-FIXTURE-1: the stable name of the landed certified-root issuer
/// (`characteristic::certify_direction_root`). The `certified_root_cofactor_zero`
/// audit (`trace_seed_certified = 165` in every monocoque census) found every
/// leaf-trace seed certified through this one route, so the census can count the
/// marker events per issuing function.
pub const CERTIFIED_ROOT_ISSUER: &str = "certify_direction_root";

/// LP-TRACE-EXIT-4 / LP-CERT-FIXTURE-1: continues a leaf trace from the
/// CERTIFIED root of the direction-pinned system. The cofactor tangent is
/// evaluated AT `certified_root` -- the certificate's point, exactly the landed
/// `characteristic::critical_seed_from_certificate` output -- never at the
/// float proposal `characteristic::e4_propose_point` returned. The certificate
/// (`characteristic::certify_direction_root`) verifies the strict Krawczyk
/// inclusion `K(X) subset int(X)` for the d-pinned square system. By the
/// regularity corollary of the Krawczyk theorem (Neumaier 1990; Rump 1983)
/// strict inclusion implies every matrix in the interval Jacobian is
/// nonsingular; the pinned Jacobian is `[DF; d^T]`, and a rank-`<= 2` `DF` would
/// make that `4 x 4` singular, so the certificate DOES prove `rank DF = 3` --
/// equivalently `tau*(DF) != 0` -- at the certified root. The float proposal is
/// a DIFFERENT point and may sit where the point Jacobian is numerically
/// rank-deficient even though the certified root is not.
///
/// A `zero_norm` tangent AT the certified root is therefore NOT an exact rank
/// statement: it is the float test (four `det3` of the midpoint-extracted
/// `3 x 3` minors) collapsing a genuinely nonzero minor to exactly `0.0`. The
/// exact rank is undetermined by that test, while the certificate proves it is
/// three.
///
/// LP-DIEHARD-TANGENT-1: the marker is now the LAST resort. On `zero_norm` the
/// route first tries the interval cofactor fallback over the certificate's root
/// enclosure ([`continue_trace_leaf_certified_enclosed`]); a sign-definite
/// component certifies the seed tangent (`certified_interval_tangent`) and the
/// trace runs. Only when the interval cofactor cannot certify a direction within
/// the dyadic-ladder budget does the loud typed marker
/// `soundness = Some("certified_root_cofactor_zero")` fire; the caller must not
/// silently re-attribute it as a geometry failure. The issuer is tagged in
/// [`LeafTraceOutcome::soundness_issuer`].
pub fn continue_trace_leaf_certified<P: CharacteristicPair>(
    pair: &P,
    certified_root: Point4,
    domain: &[Interval; 4],
    config: &ContinuationConfig,
) -> LeafTraceOutcome {
    // The landed entry does not thread the certificate's enclosure, so the leaf
    // domain stands in for it (the LP-CERT-FIXTURE-1 and LP-TRACE-EXIT-4
    // fixtures exercise the fallback against the leaf box).
    continue_trace_leaf_certified_enclosed(pair, certified_root, domain, domain, config)
}

/// LP-DIEHARD-TANGENT-1: [`continue_trace_leaf_certified`] with the
/// certificate's root enclosure `R = K(X) inter X` threaded explicitly. The
/// interval cofactor fallback and its dyadic ladder are evaluated over `R` (the
/// certificate's enclosure, NOT the wider leaf `domain`); the trace itself is
/// still clipped to `domain`. The float-success path is byte-identical: the
/// fallback activates ONLY on `zero_norm`.
pub fn continue_trace_leaf_certified_enclosed<P: CharacteristicPair>(
    pair: &P,
    certified_root: Point4,
    certificate_enclosure: &[Interval; 4],
    domain: &[Interval; 4],
    config: &ContinuationConfig,
) -> LeafTraceOutcome {
    // LP-DIEHARD-DUMP-1: publish the certificate context for the stall dump.
    let previous_context = DIEHARD_CONTEXT.with(|cell| {
        cell.replace(Some(DiehardContext {
            root: certified_root,
            enclosure: *certificate_enclosure,
            domain: *domain,
        }))
    });
    let mut outcome = continue_trace_leaf(pair, certified_root, domain, config);
    // The tangent was evaluated exactly AT the certified root: no transport.
    outcome.seed_eval_distance = 0.0;
    if outcome.site == "cofactor_tangent_seed" && outcome.seed_sub_tag == "zero_norm" {
        if let Some(tangent) =
            interval_certified_tangent_over(pair, certificate_enclosure, &certified_root)
        {
            // A sign-definite interval-cofactor component certified the seed
            // tangent: run the landed march with it. The seed is
            // `Interior`-equivalent with a certified direction; a stalled trace
            // is attributed to the new `certified_interval_tangent` sub-tag.
            outcome =
                continue_trace_leaf_with_tangent(pair, certified_root, tangent, domain, config);
            outcome.seed_eval_distance = 0.0;
            if outcome.unresolved || outcome.exits.len() < 2 {
                outcome.site = "certified_interval_tangent";
                outcome.seed_sub_tag = "certified_interval_tangent";
            }
        } else {
            emit_diehard_dump(&diehard_record(
                pair,
                DiehardTrigger::ZeroNorm,
                certified_root,
                certificate_enclosure,
                domain,
                0,
                None,
            ));
            outcome.soundness = Some("certified_root_cofactor_zero");
            outcome.soundness_issuer = CERTIFIED_ROOT_ISSUER;
        }
    }
    DIEHARD_CONTEXT.with(|cell| cell.set(previous_context));
    outcome
}

/// LP-COFACOTOR-DD-1: [`continue_trace_leaf_certified_enclosed`] with the
/// compensated cofactor tried before the interval fallback's dyadic ladder. On
/// `zero_norm` the route first evaluates the four minors through the
/// double-double cofactor ([`compensated_certified_tangent_over`]); a
/// sign-definite component certifies the seed tangent exactly as the interval
/// fallback does (the same `certified_interval_tangent` sub-tag). Only when the
/// compensation still straddles zero does the landed interval route -- with its
/// ladder -- run, and only on its budget exhaustion does the byte-identical
/// `certified_root_cofactor_zero` marker fire. The float and interval paths are
/// UNTOUCHED: the compensated evaluation activates only in the `zero_norm`
/// branch, so every other path is byte-identical to the landed entry.
pub fn continue_trace_leaf_certified_enclosed_compensated<P: CharacteristicPair>(
    pair: &P,
    certified_root: Point4,
    certificate_enclosure: &[Interval; 4],
    domain: &[Interval; 4],
    config: &ContinuationConfig,
) -> LeafTraceOutcome {
    // LP-DIEHARD-DUMP-1: publish the certificate context for the stall dump.
    let previous_context = DIEHARD_CONTEXT.with(|cell| {
        cell.replace(Some(DiehardContext {
            root: certified_root,
            enclosure: *certificate_enclosure,
            domain: *domain,
        }))
    });
    let mut outcome = continue_trace_leaf(pair, certified_root, domain, config);
    // The tangent was evaluated exactly AT the certified root: no transport.
    outcome.seed_eval_distance = 0.0;
    if outcome.site == "cofactor_tangent_seed" && outcome.seed_sub_tag == "zero_norm" {
        let tangent =
            compensated_certified_tangent_over(pair, certificate_enclosure, &certified_root)
                .or_else(|| {
                    interval_certified_tangent_over(pair, certificate_enclosure, &certified_root)
                });
        if let Some(tangent) = tangent {
            outcome =
                continue_trace_leaf_with_tangent(pair, certified_root, tangent, domain, config);
            outcome.seed_eval_distance = 0.0;
            if outcome.unresolved || outcome.exits.len() < 2 {
                outcome.site = "certified_interval_tangent";
                outcome.seed_sub_tag = "certified_interval_tangent";
            }
        } else {
            emit_diehard_dump(&diehard_record(
                pair,
                DiehardTrigger::ZeroNorm,
                certified_root,
                certificate_enclosure,
                domain,
                0,
                None,
            ));
            outcome.soundness = Some("certified_root_cofactor_zero");
            outcome.soundness_issuer = CERTIFIED_ROOT_ISSUER;
        }
    }
    DIEHARD_CONTEXT.with(|cell| cell.set(previous_context));
    outcome
}

/// LP-COFACOTOR-DD-1: the 4-argument production entry mirroring
/// [`continue_trace_leaf_certified`]; the leaf domain stands in for the
/// certificate enclosure.
pub fn continue_trace_leaf_certified_compensated<P: CharacteristicPair>(
    pair: &P,
    certified_root: Point4,
    domain: &[Interval; 4],
    config: &ContinuationConfig,
) -> LeafTraceOutcome {
    continue_trace_leaf_certified_enclosed_compensated(pair, certified_root, domain, domain, config)
}

/// LP-TRACE-EXIT-4: the PRE-fix cofactor entry, retained under `cfg(test)` so
/// the required suite can demonstrate the formerly-unresolved die-hard against
/// the landed algorithm. It evaluates the cofactor tangent at the FLOAT
/// PROPOSAL and records the distance to the certified root that production no
/// longer transports. This is the before/after bar for site 1.
#[cfg(test)]
pub fn continue_trace_leaf_from_proposal<P: CharacteristicPair>(
    pair: &P,
    float_proposal: Point4,
    certified_root: Point4,
    domain: &[Interval; 4],
    config: &ContinuationConfig,
) -> LeafTraceOutcome {
    let mut outcome = continue_trace_leaf(pair, float_proposal, domain, config);
    outcome.seed_eval_distance = dist4(float_proposal, certified_root);
    outcome
}

/// LP-TRACE-EXIT-2: the PRE-fix exit detection, retained under `cfg(test)` so
/// the required suite can demonstrate the formerly-unresolved die-hard fixture
/// against the landed algorithm (the packet's before/after bar). The only
/// difference from [`continue_trace_leaf`] is the exit arm: it waited for a
/// fully-out reach (`legacy_outside`) and then named the face on the PREVIOUS
/// slab, so a first step that left a small leaf box or a crossing whose
/// previous reach stayed inside the margin was never sealed. Production never
/// compiles or calls this.
#[cfg(test)]
pub fn continue_trace_leaf_legacy<P: CharacteristicPair>(
    pair: &P,
    seed: Point4,
    domain: &[Interval; 4],
    config: &ContinuationConfig,
) -> LeafTraceOutcome {
    fn legacy_outside(box_: &[Interval; 4], domain: &[Interval; 4], margin: f64) -> bool {
        (0..4).any(|k| box_[k][1] < domain[k][0] - margin || box_[k][0] > domain[k][1] + margin)
    }
    let mut outcome = LeafTraceOutcome::default();
    let Some(tau0) = cofactor_tangent(pair, seed) else {
        outcome.unresolved = true;
        return outcome;
    };
    for sign in [1.0_f64, -1.0] {
        let mut current = seed;
        let mut tau = scale4(tau0, sign);
        let mut step = config.slab.h_max * 0.5;
        let mut previous: Option<Slab> = None;
        loop {
            if outcome.slabs >= config.slab.max_slabs {
                break;
            }
            let mut attempt = step;
            let mut accepted: Option<Slab> = None;
            let mut rank_deficient = false;
            for _ in 0..config.max_halvings {
                match certify_slab(pair, current, tau, attempt, &config.slab) {
                    Ok(slab) => {
                        accepted = Some(slab);
                        break;
                    }
                    Err(SlabRejection::RankDeficient) => {
                        rank_deficient = true;
                        break;
                    }
                    Err(_) => {
                        attempt *= config.slab.h_shrink;
                        if attempt < config.slab.h_min {
                            break;
                        }
                    }
                }
            }
            if rank_deficient {
                outcome.unresolved = true;
                break;
            }
            let Some(slab) = accepted else {
                break;
            };
            if legacy_outside(&slab.reach, domain, config.slab.domain_margin) {
                if let Some(prev) = previous.as_ref() {
                    if let Some(face) = exit_face_in(&prev.reach, domain, config.slab.domain_margin)
                    {
                        let (exit_anchor, _exit_tangent, sealed, enclosure, _reason) =
                            bisect_exit_in(
                                pair,
                                prev.start,
                                prev.tangent,
                                slab_step(prev),
                                domain,
                                config,
                            );
                        if sealed {
                            let order = outcome.slabs * 2 + if sign > 0.0 { 1 } else { 0 };
                            outcome.exits.push(TraceExitSeed {
                                face: face as usize,
                                point: exit_anchor,
                                domain: enclosure,
                                order,
                                pivot: (face as usize) / 2,
                            });
                        } else {
                            outcome.unresolved = true;
                        }
                    } else {
                        outcome.unresolved = true;
                    }
                }
                break;
            }
            let Some(next_tangent) = cofactor_tangent(pair, slab.anchor) else {
                outcome.unresolved = true;
                break;
            };
            let mut tangent = next_tangent;
            if dot4(tangent, tau) < 0.0 {
                tangent = scale4(tangent, -1.0);
            }
            tau = tangent;
            current = slab.anchor;
            step = grow_step(attempt, &slab, &config.slab);
            outcome.slabs += 1;
            previous = Some(slab);
        }
    }
    outcome
}

// ---------------------------------------------------------------------------
// LP-SLAB-CHAIN-1 -- the unclipped slab chain and the pivot-a parametric seal.
//
// The landed leaf-scoped tracer constrains its march to the LEAF box: on the
// first reach that crosses a leaf face it stops and seals by bisecting the ARC
// PARAMETER from an anchor that must stay inside the leaf. A graze or an
// isoparametric arrival (tangential kinds 1-2 of THEORY section 12) then refuses
// at the leaf clip even though the slab certificate (S) and the box-valid
// enclosures (V) never mention the leaf. The unclipped chain below carries the
// SAME slab march across leaf boundaries -- it does not stop at a leaf face --
// and seals each crossing with the pivot-a parametric form
// `Cert_a(B_phi x T_B)`, whose carrying condition is `M_a != 0` on `B_phi`
// (F3), not `rank DF = 3`. The landed leaf-scoped variant is untouched.
// ---------------------------------------------------------------------------

/// LP-SLAB-CHAIN-1: the outcome of the unclipped slab chain.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChainedTraceOutcome {
    /// The pivot-a sealed leaf-boundary crossings, in discovery order.
    pub exits: Vec<TraceExitSeed>,
    /// The bootstrap count: one E4 proposal + `certify_direction_root` per
    /// connected component of the contact curve. The chain walk covers the
    /// branch from the single certified seed, so a one-component fixture
    /// reports `1` (never one per leaf).
    pub bootstrap_count: usize,
    /// The leaf-boundary crossings the chain carried the curve across.
    pub leaf_crossings: usize,
    /// The certified slabs over both directions.
    pub slabs: usize,
    /// Whether a straddling crossing failed to seal (the typed residual).
    pub unresolved: bool,
    /// The typed attribution of the first failed seal.
    pub reason: ExitSealReason,
    /// The stable site tag of the first failed seal.
    pub site: &'static str,
    /// The per-direction termination attribution (`+` then `-`).
    pub direction_terms: [DirectionTermination; 2],
}

/// LP-SLAB-CHAIN-1: the leaf face a certified slab step crosses. A TRANSVERSAL
/// crossing is the endpoint flip of the certified anchor: `start` and `anchor`
/// lie on opposite sides of a leaf face. A GRAZE/dip contained inside the step
/// flips neither endpoint, so the tight certified enclosure is consulted as the
/// fallback: it straddles the face exactly when the curve reaches it. The
/// returned `(axis, side)` is the pivot-a face encoding (`face = axis * 2 +
/// side`).
fn leaf_face_crossed(slab: &Slab, leaf: &[Interval; 4]) -> Option<(usize, usize)> {
    for axis in 0..4 {
        let lo = leaf[axis][0];
        let hi = leaf[axis][1];
        let start_inside = slab.start[axis] >= lo && slab.start[axis] <= hi;
        let end_inside = slab.anchor[axis] >= lo && slab.anchor[axis] <= hi;
        if start_inside != end_inside {
            let side = if end_inside {
                if slab.start[axis] < lo { 0 } else { 1 }
            } else if slab.anchor[axis] < lo {
                0
            } else {
                1
            };
            return Some((axis, side));
        }
    }
    for axis in 0..4 {
        let certified = &slab.certified[axis];
        if certified[0] < leaf[axis][0] && certified[1] > leaf[axis][0] {
            return Some((axis, 0));
        }
        if certified[0] < leaf[axis][1] && certified[1] > leaf[axis][1] {
            return Some((axis, 1));
        }
    }
    None
}

/// LP-SLAB-CHAIN-1: seals one leaf-face crossing of `slab` in the pivot-a
/// parametric normal form. The pivot is `a = face / 2`; `T_B` is the slab's
/// certified pivot interval widened to contain the face value `c`, and `B_phi`
/// is the certified complement 3-box. The seal is emitted only when the landed
/// minor computation certifies `M_a != 0` on `B_phi` (the carrying condition);
/// a zero minor is the tangential kind-3 residual and refuses the seal.
fn seal_pivot<P: CharacteristicPair>(
    pair: &P,
    slab: &Slab,
    leaf: &[Interval; 4],
    axis: usize,
    side: usize,
    order: usize,
) -> Option<TraceExitSeed> {
    let c = if side == 0 {
        leaf[axis][0]
    } else {
        leaf[axis][1]
    };
    let mut domain = slab.certified;
    domain[axis] = [domain[axis][0].min(c), domain[axis][1].max(c)];
    if !characteristic::pivot_minor_sign_definite(pair, &domain, axis) {
        return None;
    }
    Some(TraceExitSeed {
        face: axis * 2 + side,
        point: slab.anchor,
        domain,
        order,
        pivot: axis,
    })
}

/// LP-SLAB-CHAIN-1: the unclipped continuation entry. It runs the landed
/// two-direction slab march WITHOUT the leaf-box stopping constraint, carries
/// the curve across leaf boundaries, and seals each crossing on the unclipped
/// box with the pivot-a parametric certificate. The chain bootstraps ONCE (one
/// direction initialisation from the certified seed -- one E4 proposal + one
/// `certify_direction_root` per connected component in the production route),
/// then follows the slabs; it never re-bootstraps at a leaf boundary.
pub fn continue_trace_chained<P: CharacteristicPair>(
    pair: &P,
    seed: Point4,
    leaf: &[Interval; 4],
    config: &ContinuationConfig,
) -> ChainedTraceOutcome {
    let mut outcome = ChainedTraceOutcome::default();
    let tau0 = match cofactor_tangent_checked(pair, seed) {
        Ok(tau) => tau,
        Err(reason) => {
            outcome.unresolved = true;
            outcome.reason = ExitSealReason::Other;
            outcome.site = match reason {
                CofactorSeedFailure::ZeroNorm => "cofactor_tangent_seed:zero_norm",
                CofactorSeedFailure::NonFinite => "cofactor_tangent_seed:non_finite",
                CofactorSeedFailure::ComputationRefused => {
                    "cofactor_tangent_seed:computation_refused"
                }
            };
            return outcome;
        }
    };
    outcome.bootstrap_count = 1;
    for (dir_index, sign) in [1.0_f64, -1.0].into_iter().enumerate() {
        let mut term = DirectionTermination::Budget;
        let mut current = seed;
        let mut tau = scale4(tau0, sign);
        let mut step = config.slab.h_max * 0.5;
        loop {
            if outcome.slabs >= config.slab.max_slabs {
                break;
            }
            let mut attempt = step;
            let mut accepted: Option<Slab> = None;
            let mut rank_deficient = false;
            for _ in 0..config.max_halvings {
                match certify_slab(pair, current, tau, attempt, &config.slab) {
                    Ok(slab) => {
                        accepted = Some(slab);
                        break;
                    }
                    Err(SlabRejection::RankDeficient) => {
                        attempt *= config.slab.h_shrink;
                        if !attempt.is_finite() || attempt < config.slab.h_min {
                            rank_deficient = true;
                            break;
                        }
                    }
                    Err(_) => {
                        attempt *= config.slab.h_shrink;
                        if attempt < config.slab.h_min {
                            break;
                        }
                    }
                }
            }
            if rank_deficient {
                term = DirectionTermination::RankDeficient;
                outcome.unresolved = true;
                if outcome.reason == ExitSealReason::None {
                    outcome.reason = ExitSealReason::Other;
                    outcome.site = "rank_deficient";
                }
                break;
            }
            let Some(slab) = accepted else {
                term = DirectionTermination::StepFloor;
                break;
            };
            if outside_domain(&slab.reach, config.slab.domain_margin) {
                // The chain reached the global domain edge: the projection-stage
                // tracer owns that exit, so this direction terminates here.
                term = DirectionTermination::Sealed;
                break;
            }
            if let Some((axis, side)) = leaf_face_crossed(&slab, leaf) {
                outcome.leaf_crossings += 1;
                let order = outcome.slabs * 2 + if sign > 0.0 { 1 } else { 0 };
                if let Some(exit) = seal_pivot(pair, &slab, leaf, axis, side, order) {
                    outcome.exits.push(exit);
                }
                // Do NOT stop: the unclipped chain carries the curve into the
                // adjacent leaf (the leaf clip is a caller choice, per (V)).
            }
            let Some(next_tangent) = cofactor_tangent(pair, slab.anchor) else {
                term = DirectionTermination::TangentDegenerate;
                outcome.unresolved = true;
                if outcome.reason == ExitSealReason::None {
                    outcome.reason = ExitSealReason::Other;
                    outcome.site = "cofactor_tangent_anchor";
                }
                break;
            };
            let mut tangent = next_tangent;
            if dot4(tangent, tau) < 0.0 {
                tangent = scale4(tangent, -1.0);
            }
            tau = tangent;
            current = slab.anchor;
            step = grow_step(attempt, &slab, &config.slab);
            outcome.slabs += 1;
        }
        outcome.direction_terms[dir_index] = term;
    }
    outcome
}

// ---------------------------------------------------------------------------
// Dual-plane projection.
// ---------------------------------------------------------------------------

/// One source projection plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectionPlane {
    /// The `(u, v)` plane of the source patch `P`.
    Uv,
    /// The `(s, t)` plane of the opposing patch `Q`.
    St,
}

impl ProjectionPlane {
    /// The two selected pair coordinates.
    pub fn axes(self) -> [usize; 2] {
        match self {
            ProjectionPlane::Uv => [0, 1],
            ProjectionPlane::St => [2, 3],
        }
    }

    /// The stable machine slug of the plane.
    pub fn code(self) -> &'static str {
        match self {
            ProjectionPlane::Uv => "uv",
            ProjectionPlane::St => "st",
        }
    }
}

/// The projection configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectionConfig {
    /// The self-intersection tolerance for the §15.4 non-injectivity record.
    pub injectivity_tol: f64,
}

impl Default for ProjectionConfig {
    fn default() -> Self {
        ProjectionConfig {
            injectivity_tol: 1.0e-9,
        }
    }
}

/// One projected trace fragment with its certified tube radius and the §15.4
/// non-injectivity record.
#[derive(Debug, Clone, PartialEq)]
pub struct TubeFragment {
    /// The source plane.
    pub plane: ProjectionPlane,
    /// The projected anchor polyline.
    pub vertices: Vec<Point2>,
    /// The certified tube radius (`min` of 15.1 and 15.3).
    pub radius: f64,
    /// The §15.4 non-injectivity record: the projected trace self-intersects,
    /// so 2C must treat the fragment with identity.
    pub non_injective: bool,
    /// Whether the underlying 4-D trace closed.
    pub closed: bool,
    /// The certified slabs behind the fragment.
    pub slabs: usize,
}

/// The largest singular value of `pi Q` for the selected plane.
fn sigma_max_projection(complement: &[[f64; 3]; 4], axes: [usize; 2]) -> f64 {
    let mut gram = [[0.0; 2]; 2];
    for a in 0..2 {
        for b in 0..2 {
            gram[a][b] = (0..3)
                .map(|j| complement[axes[a]][j] * complement[axes[b]][j])
                .sum();
        }
    }
    let trace = gram[0][0] + gram[1][1];
    let determinant = gram[0][0] * gram[1][1] - gram[0][1] * gram[1][0];
    let disc = (0.25 * trace * trace - determinant).max(0.0);
    (0.5 * trace + disc.sqrt()).max(0.0).sqrt()
}

fn segments_cross(a: Point2, b: Point2, c: Point2, d: Point2, tol: f64) -> bool {
    let orient = |p: Point2, q: Point2, r: Point2| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    if o1.abs() <= tol && o2.abs() <= tol && o3.abs() <= tol && o4.abs() <= tol {
        return false;
    }
    (o1 * o2 < 0.0) && (o3 * o4 < 0.0)
}

fn polyline_self_intersects(vertices: &[Point2], closed: bool, tol: f64) -> bool {
    let count = vertices.len();
    if count < 4 {
        return false;
    }
    let segments = if closed { count } else { count - 1 };
    for i in 0..segments {
        let a = vertices[i];
        let b = vertices[(i + 1) % count];
        for j in (i + 1)..segments {
            if j == i || j == i + 1 || (closed && i == 0 && j + 1 == count) {
                continue;
            }
            let c = vertices[j];
            let d = vertices[(j + 1) % count];
            if segments_cross(a, b, c, d, tol) {
                return true;
            }
        }
    }
    false
}

/// Projects one certified 4-D trace into `plane` with the `min` radius of the
/// componentwise bound (15.1) and the `sigma_max(pi Q)` form (15.3).
pub fn project_trace(
    trace: &TraceOutcome,
    plane: ProjectionPlane,
    config: &ProjectionConfig,
) -> TubeFragment {
    let axes = plane.axes();
    let vertices: Vec<Point2> = trace
        .anchors
        .iter()
        .map(|anchor| [anchor[axes[0]], anchor[axes[1]]])
        .collect();
    let mut radius = 0.0_f64;
    for slab in &trace.slabs {
        let componentwise = 0.5
            * (iv_width(slab.certified[axes[0]]).powi(2)
                + iv_width(slab.certified[axes[1]]).powi(2))
            .sqrt();
        let sigma = sigma_max_projection(&slab.complement, axes) * slab.radius;
        radius = radius.max(componentwise.min(sigma));
    }
    let non_injective = polyline_self_intersects(&vertices, trace.closed, config.injectivity_tol);
    TubeFragment {
        plane,
        vertices,
        radius,
        non_injective,
        closed: trace.closed,
        slabs: trace.slabs.len(),
    }
}

// ---------------------------------------------------------------------------
// The per-pair census.
// ---------------------------------------------------------------------------

/// The §20.4 per-candidate-pair counter set.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PairTubeCensus {
    /// The certified seeds consumed.
    pub seeds_certified: usize,
    /// The certified boundary seeds.
    pub boundary_seeds: usize,
    /// The certified interior critical seeds.
    pub critical_seeds: usize,
    /// The carrier cells pruned by the loop-free early exit (2N2).
    pub cells_loop_free_pruned: usize,
    /// The smallest cofactor-tangent norm over the pair.
    pub rank_floor_minimum: f64,
    /// The tightest §10.6 selection ratio over the pair.
    pub r_selected_over_r_minus: f64,
    /// The certified seeds not covered by any traced slab (a successful pair
    /// requires zero).
    pub uncovered_seed_count: usize,
    /// The certified slabs.
    pub slabs_certified: usize,
    /// The slab rejections by the acceptance quadratic (`l0 >= 1`).
    pub slab_rejected_contraction: usize,
    /// The slab rejections by the acceptance quadratic (`Disc <= 0`).
    pub slab_rejected_discriminant: usize,
    /// The slab rejections by the componentwise C-TUBE verification.
    pub slab_rejected_componentwise: usize,
    /// The slab rejections by the step floor or rank deficiency.
    pub slab_rejected_other: usize,
    /// The traced contact curves.
    pub traces: usize,
    /// The closed contact curves.
    pub closed_loops: usize,
    /// The traces that emitted `incidence_ambiguous`.
    pub ambiguous_traces: usize,
    /// The certified steps.
    pub steps: usize,
}

/// The typed refusal of the tangent-tube census.
#[derive(Debug, Clone, PartialEq)]
pub enum TubeRefusal {
    /// The 2N2 seed stage refused.
    Seed(characteristic::SeedRefusal),
    /// Certified seeds were left uncovered by the traced slabs.
    UncoveredSeed {
        /// The uncovered seed count.
        count: usize,
    },
    /// No certified slab trace was produced.
    NoTrace,
}

impl TubeRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(&self) -> &'static str {
        match self {
            TubeRefusal::Seed(refusal) => refusal.code(),
            TubeRefusal::UncoveredSeed { .. } => "uncovered_seed",
            TubeRefusal::NoTrace => "no_trace",
        }
    }
}

/// The successful per-pair tangent-tube projection.
#[derive(Debug, Clone, PartialEq)]
pub struct PairTubeProjection {
    /// The projected fragments of both planes, in trace order.
    pub fragments: Vec<TubeFragment>,
    /// The traced contact curves.
    pub traces: usize,
    /// The closed contact curves.
    pub closed_loops: usize,
    /// The §20.4 counters.
    pub census: PairTubeCensus,
}

/// The typed refusal together with the §20.4 counters that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct PairTubeFailure {
    /// The typed refusal.
    pub refusal: TubeRefusal,
    /// The counters.
    pub census: PairTubeCensus,
}

/// The pair-level configuration.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PairTubeConfig {
    /// The continuation configuration.
    pub continuation: ContinuationConfig,
    /// The projection configuration.
    pub projection: ProjectionConfig,
}

fn seed_kind(face: usize) -> SeedKind {
    SeedKind::Boundary {
        axis: face / 2,
        side: face % 2,
    }
}

/// Runs the full primitive-E chain on one candidate pair from its certified
/// seed set: slab continuation, dual-plane projection, and the §20.4 counters.
#[allow(clippy::result_large_err)]
pub fn project_pair_tubes<P: CharacteristicPair>(
    pair: &P,
    seeds: &SeedSet,
    config: &PairTubeConfig,
) -> Result<PairTubeProjection, PairTubeFailure> {
    let mut census = PairTubeCensus {
        seeds_certified: seeds.boundary.len() + seeds.critical.len(),
        boundary_seeds: seeds.boundary.len(),
        critical_seeds: seeds.critical.len(),
        cells_loop_free_pruned: seeds.census.cells_loop_free_pruned,
        rank_floor_minimum: f64::INFINITY,
        r_selected_over_r_minus: f64::INFINITY,
        ..PairTubeCensus::default()
    };
    let mut fragments: Vec<TubeFragment> = Vec::new();
    let mut traces: Vec<TraceOutcome> = Vec::new();

    for boundary in &seeds.boundary {
        traces.push(continue_trace(
            pair,
            boundary.point,
            seed_kind(boundary.face),
            &config.continuation,
        ));
    }
    for critical in &seeds.critical {
        traces.push(continue_trace(
            pair,
            critical.point,
            SeedKind::Interior,
            &config.continuation,
        ));
    }

    for trace in &traces {
        census.steps += trace.steps;
        census.slabs_certified += trace.slabs.len();
        census.rank_floor_minimum = census.rank_floor_minimum.min(trace.rank_floor_minimum);
        census.r_selected_over_r_minus = census
            .r_selected_over_r_minus
            .min(trace.r_selected_over_r_minus);
        census.slab_rejected_contraction += trace.rejections[0];
        census.slab_rejected_discriminant += trace.rejections[1];
        census.slab_rejected_componentwise += trace.rejections[2];
        census.slab_rejected_other += trace.rejections[3];
        if trace.ambiguous {
            census.ambiguous_traces += 1;
        }
        if !trace.slabs.is_empty() {
            census.traces += 1;
            if trace.closed {
                census.closed_loops += 1;
            }
            fragments.push(project_trace(
                trace,
                ProjectionPlane::Uv,
                &config.projection,
            ));
            fragments.push(project_trace(
                trace,
                ProjectionPlane::St,
                &config.projection,
            ));
        }
    }

    let mut uncovered = 0usize;
    for seed in seeds
        .boundary
        .iter()
        .map(|seed| seed.point)
        .chain(seeds.critical.iter().map(|seed| seed.point))
    {
        let covered = traces
            .iter()
            .flat_map(|trace| trace.slabs.iter())
            .any(|slab| contains_point(&slab.reach, &seed, config.continuation.slab.domain_margin));
        if !covered {
            uncovered += 1;
        }
    }
    census.uncovered_seed_count = uncovered;
    if census.rank_floor_minimum.is_infinite() {
        census.rank_floor_minimum = 0.0;
    }
    if census.r_selected_over_r_minus.is_infinite() {
        census.r_selected_over_r_minus = 1.0;
    }

    if census.traces == 0 {
        return Err(PairTubeFailure {
            refusal: TubeRefusal::NoTrace,
            census,
        });
    }
    if uncovered > 0 {
        return Err(PairTubeFailure {
            refusal: TubeRefusal::UncoveredSeed { count: uncovered },
            census,
        });
    }
    Ok(PairTubeProjection {
        fragments,
        traces: census.traces,
        closed_loops: census.closed_loops,
        census,
    })
}

/// Seeds one pair with the 2N2 characteristic seed stage and runs the primitive
/// E chain over the certified seeds.
#[allow(clippy::result_large_err)]
pub fn seed_and_project<P: CharacteristicPair>(
    pair: &P,
    cell: &[Interval; 4],
    seed_config: characteristic::CharacteristicConfig,
    config: &PairTubeConfig,
) -> Result<PairTubeProjection, PairTubeFailure> {
    let seeds = characteristic::seed_pair(pair, cell, seed_config).map_err(|failure| {
        let mut census = PairTubeCensus::default();
        census.cells_loop_free_pruned = failure.census.cells_loop_free_pruned;
        PairTubeFailure {
            refusal: TubeRefusal::Seed(failure.refusal),
            census,
        }
    })?;
    project_pair_tubes(pair, &seeds, config)
}
