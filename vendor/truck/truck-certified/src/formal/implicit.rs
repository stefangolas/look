//! Exact implicit points and predicates for planar facets
//! (docs/EXACT_IDENTITY_AND_ARRANGEMENT_THEORY.md §2, PO-1..PO-3).
//!
//! Every point the realization creates from planar facets is an input
//! vertex, an LPI (the line through an edge meets the plane of a facet) or a
//! TPI (three facet planes meet). Such points are generally not
//! representable in `f64`, so they are kept **implicit**: exact homogeneous
//! coordinates `[X, Y, Z, W]` as [`Expansion`]s over the `f64` inputs, with
//! the point at `(X/W, Y/W, Z/W)`. Every predicate here multiplies through by
//! the denominators and so stays a polynomial in the inputs, evaluated
//! exactly (Shewchuk expansions). No tolerance appears anywhere.
//!
//! Degrees (inputs are coordinates): plane normal 2, offset 3; LPI numerator
//! 4, denominator 3; TPI numerator 7, denominator 6.
//!
//! This version always evaluates exactly. A float filter (an f64 estimate
//! with an error bound, escalating only when the sign is uncertain) is the
//! planned speed-up; it changes no answer.

use super::exact::{CertifiedSign, Expansion};

/// An input point (three `f64` coordinates).
pub type P3 = [f64; 3];

fn diff(a: f64, b: f64) -> Expansion {
    Expansion::from_sum(a, -b)
}

fn add(a: &Expansion, b: &Expansion) -> Expansion {
    a.merge(b)
}

fn sub(a: &Expansion, b: &Expansion) -> Expansion {
    a.merge(&b.negate())
}

fn mul(a: &Expansion, b: &Expansion) -> Expansion {
    a.mul_expansion(b)
}

fn constant(x: f64) -> Expansion {
    Expansion::zero().grow(x)
}

/// The exact 3-vector cross product of expansion vectors.
fn cross(u: &[Expansion; 3], v: &[Expansion; 3]) -> [Expansion; 3] {
    [
        sub(&mul(&u[1], &v[2]), &mul(&u[2], &v[1])),
        sub(&mul(&u[2], &v[0]), &mul(&u[0], &v[2])),
        sub(&mul(&u[0], &v[1]), &mul(&u[1], &v[0])),
    ]
}

fn dot(u: &[Expansion; 3], v: &[Expansion; 3]) -> Expansion {
    add(
        &add(&mul(&u[0], &v[0]), &mul(&u[1], &v[1])),
        &mul(&u[2], &v[2]),
    )
}

fn vector(a: P3, b: P3) -> [Expansion; 3] {
    [diff(b[0], a[0]), diff(b[1], a[1]), diff(b[2], a[2])]
}

fn point(p: P3) -> [Expansion; 3] {
    [constant(p[0]), constant(p[1]), constant(p[2])]
}

/// A plane through three input points, exactly: `normal . x = offset`.
#[derive(Debug, Clone)]
pub struct Plane {
    normal: [Expansion; 3],
    offset: Expansion,
}

impl Plane {
    /// The plane through `a`, `b`, `c` (normal `(b - a) x (c - a)`).
    /// Degenerate (collinear) input gives a zero normal; see [`Plane::is_degenerate`].
    pub fn through(a: P3, b: P3, c: P3) -> Self {
        let normal = cross(&vector(a, b), &vector(a, c));
        let offset = dot(&normal, &point(a));
        Plane { normal, offset }
    }

    /// Whether the three defining points were collinear (exactly).
    pub fn is_degenerate(&self) -> bool {
        self.normal.iter().all(Expansion::is_zero)
    }

    /// The exact side of `p`: the sign of `normal . p - offset`.
    pub fn side(&self, p: &ImplicitPoint) -> CertifiedSign {
        let h = p.homogeneous();
        // normal . (X/W) - offset, times W, times sign(W) for the true side.
        let value = sub(
            &dot(&self.normal, &[h[0].clone(), h[1].clone(), h[2].clone()]),
            &mul(&self.offset, &h[3]),
        );
        times_sign(value.sign(), h[3].sign())
    }
}

fn times_sign(a: CertifiedSign, b: CertifiedSign) -> CertifiedSign {
    use CertifiedSign::*;
    match (a, b) {
        (Zero, _) | (_, Zero) => Zero,
        (Positive, Positive) | (Negative, Negative) => Positive,
        _ => Negative,
    }
}

/// A point the realization creates, kept exact.
#[derive(Debug, Clone)]
pub enum ImplicitPoint {
    /// An input vertex.
    Explicit(P3),
    /// The line through `p`-`q` meets `plane` (LPI). Undefined (W = 0) when
    /// the line is parallel to the plane; see [`ImplicitPoint::is_defined`].
    Lpi {
        /// Edge start.
        p: P3,
        /// Edge end.
        q: P3,
        /// The facet plane.
        plane: Box<Plane>,
    },
    /// Three planes meet (TPI). Undefined when they do not meet in one point.
    Tpi(Box<[Plane; 3]>),
}

impl ImplicitPoint {
    /// The LPI of the line through `p`-`q` and `plane`.
    pub fn lpi(p: P3, q: P3, plane: Plane) -> Self {
        ImplicitPoint::Lpi {
            p,
            q,
            plane: Box::new(plane),
        }
    }

    /// The TPI of three planes.
    pub fn tpi(a: Plane, b: Plane, c: Plane) -> Self {
        ImplicitPoint::Tpi(Box::new([a, b, c]))
    }

    /// Exact homogeneous coordinates `[X, Y, Z, W]`.
    pub fn homogeneous(&self) -> [Expansion; 4] {
        match self {
            ImplicitPoint::Explicit(p) => [
                constant(p[0]),
                constant(p[1]),
                constant(p[2]),
                constant(1.0),
            ],
            ImplicitPoint::Lpi { p, q, plane } => {
                // x = p + t (q - p), t = (offset - n.p) / (n.(q - p)):
                // homogeneous p * W + (q - p) * (offset - n.p), W = n.(q - p).
                let d = vector(*p, *q);
                let w = dot(&plane.normal, &d);
                let t_num = sub(&plane.offset, &dot(&plane.normal, &point(*p)));
                let pp = point(*p);
                [
                    add(&mul(&pp[0], &w), &mul(&d[0], &t_num)),
                    add(&mul(&pp[1], &w), &mul(&d[1], &t_num)),
                    add(&mul(&pp[2], &w), &mul(&d[2], &t_num)),
                    w,
                ]
            }
            ImplicitPoint::Tpi(planes) => {
                // Cramer: n_i . x = o_i. W = det[n0; n1; n2],
                // X = det with column 0 replaced by o, etc.
                let [a, b, c] = &**planes;
                let w = dot(&a.normal, &cross(&b.normal, &c.normal));
                let column = |k: usize| -> Expansion {
                    let row = |plane: &Plane| -> [Expansion; 3] {
                        let mut r = plane.normal.clone();
                        r[k] = plane.offset.clone();
                        r
                    };
                    dot(&row(a), &cross(&row(b), &row(c)))
                };
                [column(0), column(1), column(2), w]
            }
        }
    }

    /// Whether the point exists (its denominator is nonzero), exactly.
    pub fn is_defined(&self) -> bool {
        !self.homogeneous()[3].is_zero()
    }

    /// An `f64` approximation (for display and broad phase only; never for
    /// a decision).
    pub fn approx(&self) -> Option<P3> {
        let h = self.homogeneous();
        let value = |e: &Expansion| -> f64 {
            let interval = super::exact::CertifiedInterval::from_expansion(e);
            0.5 * (interval.lo + interval.hi)
        };
        let w = value(&h[3]);
        (w != 0.0).then(|| [value(&h[0]) / w, value(&h[1]) / w, value(&h[2]) / w])
    }
}

/// Exact equality of two defined points: `X_a W_b = X_b W_a` for every
/// coordinate. `None` when either point is undefined.
pub fn same_point(a: &ImplicitPoint, b: &ImplicitPoint) -> Option<bool> {
    let (ha, hb) = (a.homogeneous(), b.homogeneous());
    if ha[3].is_zero() || hb[3].is_zero() {
        return None;
    }
    Some((0..3).all(|k| sub(&mul(&ha[k], &hb[3]), &mul(&hb[k], &ha[3])).is_zero()))
}

/// The exact orientation of `d` against the plane through `a`, `b`, `c`
/// (all possibly implicit): the sign of the 4x4 homogeneous determinant,
/// corrected by the signs of the four denominators. Positive means `d` is on
/// the side `(b - a) x (c - a)` points to. `None` if any point is undefined.
pub fn orient3d(
    a: &ImplicitPoint,
    b: &ImplicitPoint,
    c: &ImplicitPoint,
    d: &ImplicitPoint,
) -> Option<CertifiedSign> {
    let rows = [
        a.homogeneous(),
        b.homogeneous(),
        c.homogeneous(),
        d.homogeneous(),
    ];
    let mut w_sign = CertifiedSign::Positive;
    for row in &rows {
        let s = row[3].sign();
        if s == CertifiedSign::Zero {
            return None;
        }
        w_sign = times_sign(w_sign, s);
    }
    // det [[x_a y_a z_a w_a], ...] by cofactors along the w column. With
    // homogeneous rows (x*w, w) the determinant equals
    // -(w_a w_b w_c w_d) * orient(a, b, c, d) in the (b-a)x(c-a).(d-a)
    // convention; the sign flip is applied below.
    let det3 = |r: [&[Expansion; 4]; 3]| -> Expansion {
        let u = [r[0][0].clone(), r[0][1].clone(), r[0][2].clone()];
        let v = [r[1][0].clone(), r[1][1].clone(), r[1][2].clone()];
        let w = [r[2][0].clone(), r[2][1].clone(), r[2][2].clone()];
        dot(&u, &cross(&v, &w))
    };
    let [ra, rb, rc, rd] = &rows;
    // Laplace expansion along column 3 (w), signs (-1)^(i+3).
    let terms = [
        (mul(&ra[3], &det3([rb, rc, rd])), CertifiedSign::Negative),
        (mul(&rb[3], &det3([ra, rc, rd])), CertifiedSign::Positive),
        (mul(&rc[3], &det3([ra, rb, rd])), CertifiedSign::Negative),
        (mul(&rd[3], &det3([ra, rb, rc])), CertifiedSign::Positive),
    ];
    let mut det = Expansion::zero();
    for (term, sign) in terms {
        det = match sign {
            CertifiedSign::Negative => sub(&det, &term),
            _ => add(&det, &term),
        };
    }
    // det(homogeneous) = w_a w_b w_c w_d * det(affine rows [x 1]);
    // det(affine rows) = -[(b-a) x (c-a)] . (d-a).
    let affine = times_sign(det.sign(), w_sign);
    Some(match affine {
        CertifiedSign::Positive => CertifiedSign::Negative,
        CertifiedSign::Negative => CertifiedSign::Positive,
        CertifiedSign::Zero => CertifiedSign::Zero,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(p: P3) -> ImplicitPoint {
        ImplicitPoint::Explicit(p)
    }

    #[test]
    fn explicit_orient3d_matches_the_textbook_sign() {
        let (a, b, c) = (e([0.0, 0.0, 0.0]), e([1.0, 0.0, 0.0]), e([0.0, 1.0, 0.0]));
        assert_eq!(
            orient3d(&a, &b, &c, &e([0.0, 0.0, 1.0])),
            Some(CertifiedSign::Positive)
        );
        assert_eq!(
            orient3d(&a, &b, &c, &e([0.0, 0.0, -1.0])),
            Some(CertifiedSign::Negative)
        );
        assert_eq!(
            orient3d(&a, &b, &c, &e([0.3, 0.7, 0.0])),
            Some(CertifiedSign::Zero)
        );
    }

    #[test]
    fn a_point_one_ulp_off_the_plane_is_off_it() {
        // Falsifier for any tolerance: the smallest representable offset.
        let (a, b, c) = (e([0.1, 0.2, 0.3]), e([1.1, 0.2, 0.3]), e([0.1, 1.2, 0.3]));
        let z = 0.3f64;
        let above = f64::from_bits(z.to_bits() + 1);
        assert_eq!(
            orient3d(&a, &b, &c, &e([0.5, 0.5, z])),
            Some(CertifiedSign::Zero)
        );
        assert_eq!(
            orient3d(&a, &b, &c, &e([0.5, 0.5, above])),
            Some(CertifiedSign::Positive)
        );
    }

    #[test]
    fn two_lpis_through_one_point_are_equal_exactly() {
        // The plane through (0,0,0), (1,0,0), (0,1,3) is z = 3y. Two different,
        // non-parallel edges cross it at the same non-dyadic point (0, 1/3, 1):
        // (0,0,1)-(0,1,1) at t = 1/3 and (-1,0,1)-(5,2,1) at t = 1/6.
        let plane = || Plane::through([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 3.0]);
        let first = ImplicitPoint::lpi([0.0, 0.0, 1.0], [0.0, 1.0, 1.0], plane());
        let second = ImplicitPoint::lpi([-1.0, 0.0, 1.0], [5.0, 2.0, 1.0], plane());
        assert_eq!(same_point(&first, &second), Some(true));
        // Falsifier: the second edge's end nudged by one ulp crosses elsewhere.
        let nudged = ImplicitPoint::lpi(
            [-1.0, 0.0, 1.0],
            [5.0, 2.0, f64::from_bits(1.0f64.to_bits() + 1)],
            plane(),
        );
        assert_eq!(same_point(&first, &nudged), Some(false));
    }

    #[test]
    fn a_tpi_equals_the_lpi_on_its_line() {
        // Planes x = 1/3 (through three points), z = 3y and y + z = 4/3:
        // they meet where the LPI of the line x = 1/3, z = 1 meets z = 3y.
        let px = Plane::through(
            [1.0 / 3.0, 0.0, 0.0],
            [1.0 / 3.0, 1.0, 0.0],
            [1.0 / 3.0, 0.0, 1.0],
        );
        let pz = Plane::through([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 3.0]);
        let tpi = ImplicitPoint::tpi(
            px.clone(),
            pz.clone(),
            Plane::through([0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]),
        );
        let lpi = ImplicitPoint::lpi([1.0 / 3.0, 0.0, 1.0], [1.0 / 3.0, 1.0, 1.0], pz);
        assert!(tpi.is_defined() && lpi.is_defined());
        assert_eq!(same_point(&tpi, &lpi), Some(true));
        // An implicit point lies exactly on each of its defining planes.
        assert_eq!(px.side(&tpi), CertifiedSign::Zero);
    }

    #[test]
    fn parallel_line_and_plane_have_no_lpi() {
        let plane = Plane::through([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let lpi = ImplicitPoint::lpi([0.0, 0.0, 1.0], [1.0, 1.0, 1.0], plane);
        assert!(!lpi.is_defined());
        assert_eq!(same_point(&lpi, &e([0.0, 0.0, 0.0])), None);
    }

    #[test]
    fn orient3d_on_implicit_points_is_exact() {
        // The LPI (0, 1/3, 1) against the plane z = 1: on it; against z = 3y:
        // on it; against x = 0: on it. Moved by the plane z = 1 + 2^-52: below.
        let pz = Plane::through([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 3.0]);
        let lpi = ImplicitPoint::lpi([0.0, 0.0, 1.0], [0.0, 1.0, 1.0], pz);
        let (a, b, c) = (e([0.0, 0.0, 1.0]), e([1.0, 0.0, 1.0]), e([0.0, 1.0, 1.0]));
        assert_eq!(orient3d(&a, &b, &c, &lpi), Some(CertifiedSign::Zero));
        let up = 1.0 + f64::EPSILON;
        let (a2, b2, c2) = (e([0.0, 0.0, up]), e([1.0, 0.0, up]), e([0.0, 1.0, up]));
        assert_eq!(orient3d(&a2, &b2, &c2, &lpi), Some(CertifiedSign::Negative));
    }
}
