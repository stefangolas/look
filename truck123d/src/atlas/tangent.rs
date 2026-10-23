#![deny(clippy::unwrap_used)]
//! LP-ADM-2N1-HOMOGENEOUS-NETS (primitive C) — the cofactor tangent of the
//! homogeneous pair Jacobian.
//!
//! Chain: ... 2J -> 2K -> 2L -> 2M -> **2N1 (this)**. The exact homogeneous pair
//! polynomial `F : R^4 -> R^3` (primitive A) has the `3 x 4` Jacobian
//! `DF = [F_u F_v F_s F_t]` assembled from the derivative nets of primitive B.
//! Its one-dimensional null direction is the cofactor tangent `tau*(J)`: the
//! vector of signed `3 x 3` minors
//!
//! ```text
//! tau_j = (-1)^j det(J without column j),   j = 0..3,
//! ```
//!
//! with Lemma 4.1 cited, not re-proven: `J tau*(J) = 0` identically. The
//! point form returns a typed value: the zero vector is the rank-2 signal
//! ([`CofactorTangent::RankDeficient`]) that feeds 2N2's rank-floor detector,
//! never an error. The interval form encloses the point minors with outward
//! rounding and is the input contract of the interval rank detector.
//!
//! # Scope
//!
//! Additive and inert: nothing runs outside the `LOOK_TRACE` census and the
//! certified boolean funnel is untouched. This leaf adds no SSI theory.

use crate::atlas::contract::{interval_add, next_down, next_up};
use crate::atlas::homogeneous::{HomogeneousPair, Interval};

/// The `3 x 4` point Jacobian, row-major `[component][variable]`.
pub type PointJacobian = [[f64; 4]; 3];

/// The `3 x 4` interval Jacobian, row-major `[component][variable]`.
pub type IntervalJacobian = [[Interval; 4]; 3];

/// The cofactor tangent of a point Jacobian: the signed `3 x 3`-minor vector, or
/// the typed rank-2 signal when it vanishes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CofactorTangent {
    /// The null direction of the Jacobian (Lemma 4.1: `J tau = 0`).
    Vector([f64; 4]),
    /// Every `3 x 3` minor is exactly zero: the Jacobian has rank at most two.
    /// A typed value, not an error (the 2N2 rank-floor input).
    RankDeficient,
}

impl CofactorTangent {
    /// The tangent vector, or `None` for the rank-deficient case.
    pub fn vector(&self) -> Option<[f64; 4]> {
        match self {
            CofactorTangent::Vector(v) => Some(*v),
            CofactorTangent::RankDeficient => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Interval helpers.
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

fn iv_neg(a: Interval) -> Interval {
    [next_down(-a[1]), next_up(-a[0])]
}

// ---------------------------------------------------------------------------
// Point minors and determinant.
// ---------------------------------------------------------------------------

/// The `3 x 3` minor of a point Jacobian obtained by deleting column `axis`.
fn minor_point(jacobian: &PointJacobian, axis: usize) -> [[f64; 3]; 3] {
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

fn det3_point(m: &[[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// The cofactor tangent `tau*(J)` of a point Jacobian (primitive C). The zero
/// vector is the typed rank-2 signal.
pub fn cofactor_tangent_point(jacobian: &PointJacobian) -> CofactorTangent {
    let mut tangent = [0.0; 4];
    let mut all_zero = true;
    for axis in 0..4 {
        let determinant = det3_point(&minor_point(jacobian, axis));
        tangent[axis] = if axis % 2 == 0 {
            determinant
        } else {
            -determinant
        };
        if determinant != 0.0 {
            all_zero = false;
        }
    }
    if all_zero {
        CofactorTangent::RankDeficient
    } else {
        CofactorTangent::Vector(tangent)
    }
}

// ---------------------------------------------------------------------------
// Interval minors and determinant.
// ---------------------------------------------------------------------------

fn minor_interval(jacobian: &IntervalJacobian, axis: usize) -> [[Interval; 3]; 3] {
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
    interval_add(iv_sub(aei, bfh), cdg)
}

/// The outward-rounded cofactor tangent of an interval Jacobian: one interval
/// per signed `3 x 3` minor, containing every point tangent over the box.
pub fn cofactor_tangent_interval(jacobian: &IntervalJacobian) -> [Interval; 4] {
    std::array::from_fn(|axis| {
        let determinant = det3_interval(&minor_interval(jacobian, axis));
        if axis % 2 == 0 {
            determinant
        } else {
            iv_neg(determinant)
        }
    })
}

// ---------------------------------------------------------------------------
// Jacobian assembly from the homogeneous pair (primitive B -> C).
// ---------------------------------------------------------------------------

/// The exact point Jacobian `DF = [F_u F_v F_s F_t]` of the homogeneous pair.
pub fn jacobian_point(pair: &HomogeneousPair, point: [f64; 4]) -> PointJacobian {
    let mut jacobian = [[0.0; 4]; 3];
    for axis in 0..4 {
        let derivative = pair.partial_eval(axis, point);
        for component in 0..3 {
            jacobian[component][axis] = derivative[component];
        }
    }
    jacobian
}

/// The certified interval Jacobian `DF` over the pair's parameter box: each
/// entry is the coefficient hull of the corresponding first-partial component.
pub fn jacobian_interval(pair: &HomogeneousPair) -> IntervalJacobian {
    let mut jacobian = [[[0.0, 0.0]; 4]; 3];
    for axis in 0..4 {
        let hull = pair.partial_hull(axis);
        for component in 0..3 {
            jacobian[component][axis] = hull[component];
        }
    }
    jacobian
}

/// The matrix-vector product `J v` of a point Jacobian and a 4-vector.
pub fn apply_point_jacobian(jacobian: &PointJacobian, vector: &[f64; 4]) -> [f64; 3] {
    let mut out = [0.0; 3];
    for component in 0..3 {
        for variable in 0..4 {
            out[component] += jacobian[component][variable] * vector[variable];
        }
    }
    out
}
