//! Bernstein enclosures of rational B-spline faces and the incidence
//! predicates built on them.
//!
//! A face surface is decomposed once into rational Bézier patches
//! (homogeneous control points, `bezier_decomposition` along u then v, the
//! construction `truck_certified::certified_map` uses for polynomial maps).
//! The enclosure of the surface over a uv rectangle is the box of the
//! projected control points of the patches restricted to that rectangle (de
//! Casteljau on the homogeneous coefficients). With every weight positive
//! the surface lies in the convex hull of the projected points (the rational
//! convex-hull property), so the box encloses it; the box is widened by
//! [`ROUNDING_PAD`] of scale for the floating-point evaluation. A rectangle
//! where some weight is not positive has no enclosure (`None`): its
//! predicates report `Unresolved`, never a guess.
//!
//! Predicates (branch and bound over parameter intervals): a candidate
//! interval's box gives a certified LOWER bound of the distance, an
//! evaluated point gives an UPPER bound. A decision is `On` when some
//! evaluated point lies within `exact` of the target, `Off` when every
//! remaining box is farther than `exact`, `Unresolved` when the box budget
//! runs out between the two. Newton convergence is never a certificate here.

use super::geomap::dist3;
use truck_base::cgmath64::Vector4;
use truck_geometry::prelude::{BSplineCurve, NurbsSurface, ParametricSurface};

/// Outward pad of every enclosure, per unit of `1 + |coordinate|`: covers
/// the rounding of de Casteljau and of the projection (a handful of ulps at
/// the degrees in use, with margin).
pub(super) const ROUNDING_PAD: f64 = 1.0e-13;

/// Boxes a predicate may examine before it reports `Unresolved`.
pub(super) const BOX_BUDGET: usize = 4096;

type Aabb = ([f64; 3], [f64; 3]);

/// The three-valued answer of an incidence predicate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Decision {
    /// Some point of the object lies within `exact` of the target (`gap`
    /// is that point's distance).
    On { gap: f64 },
    /// Every point of the object is farther than `exact` from the target;
    /// `lower` is the certified lower bound of the distance.
    Off { lower: f64 },
    /// Neither was proved within the budget (or an enclosure was
    /// unavailable): the certified bracket of the distance.
    Unresolved { lower: f64, upper: f64 },
}

/// One rational Bézier patch: its knot box and homogeneous coefficients,
/// `grid[a][b]` with `a` along u (udegree + 1) and `b` along v.
#[derive(Clone, Debug)]
pub(super) struct BezierPatchData {
    pub(super) u: (f64, f64),
    pub(super) v: (f64, f64),
    pub(super) grid: Vec<Vec<[f64; 4]>>,
}

/// Extracted rational Bézier span grid of a B-spline / NURBS surface.
#[derive(Clone, Debug)]
pub(super) struct BezierGrid {
    pub(super) patches: Vec<BezierPatchData>,
}

/// Decomposes `surface` into a row-major (`iu * nv + iv`) grid of rational
/// Bézier patches via `BSplineCurve::bezier_decomposition` along `u` then `v`.
pub(super) fn decompose_bezier_grid(surface: &NurbsSurface<Vector4>) -> Option<BezierGrid> {
    let bsp = surface.non_rationalized();
    let ctrl = bsp.control_points();
    let first_row = ctrl.first()?;
    if first_row.is_empty() {
        return None;
    }
    let (u_knots, _) = bsp.uknot_vec().to_single_multi();
    let (v_knots, _) = bsp.vknot_vec().to_single_multi();
    let nu = u_knots.len().checked_sub(1)?;
    let nv = v_knots.len().checked_sub(1)?;
    if nu == 0 || nv == 0 {
        return None;
    }
    let cols = first_row.len();
    // rows of the u-direction: for each v index, the curve over i
    let mut along_u: Vec<Vec<BSplineCurve<Vector4>>> = Vec::with_capacity(cols);
    for j in 0..cols {
        let points: Vec<Vector4> = ctrl
            .iter()
            .map(|row| row.get(j).copied())
            .collect::<Option<Vec<_>>>()?;
        let curve = BSplineCurve::try_new(bsp.uknot_vec().clone(), points).ok()?;
        let pieces = curve.bezier_decomposition();
        if pieces.len() != nu {
            return None;
        }
        along_u.push(pieces);
    }
    let mut patches = Vec::with_capacity(nu * nv);
    for (iu, u_span) in u_knots.windows(2).enumerate() {
        let [u0, u1] = *u_span else {
            return None;
        };
        let degree_u = along_u.first()?.get(iu)?.control_points().len();
        let mut columns: Vec<Vec<BSplineCurve<Vector4>>> = Vec::with_capacity(degree_u);
        for a in 0..degree_u {
            let points: Vec<Vector4> = along_u
                .iter()
                .map(|col_pieces| col_pieces.get(iu)?.control_points().get(a).copied())
                .collect::<Option<Vec<_>>>()?;
            let curve = BSplineCurve::try_new(bsp.vknot_vec().clone(), points).ok()?;
            let pieces = curve.bezier_decomposition();
            if pieces.len() != nv {
                return None;
            }
            columns.push(pieces);
        }
        for (iv, v_span) in v_knots.windows(2).enumerate() {
            let [v0, v1] = *v_span else {
                return None;
            };
            let grid: Vec<Vec<[f64; 4]>> = columns
                .iter()
                .map(|column| Some(column.get(iv)?.control_points().iter().map(h).collect()))
                .collect::<Option<Vec<_>>>()?;
            patches.push(BezierPatchData {
                u: (u0, u1),
                v: (v0, v1),
                grid,
            });
        }
    }
    Some(BezierGrid { patches })
}

/// The Bézier patch table of one face surface.
#[derive(Clone, Debug)]
pub(super) struct FaceEncloser {
    patches: Vec<BezierPatchData>,
}

fn h(v: &Vector4) -> [f64; 4] {
    [v.x, v.y, v.z, v.w]
}

impl FaceEncloser {
    /// Decomposes `surface` into rational Bézier patches. `None` when the
    /// decomposition is inconsistent (piece counts differ between rows).
    pub(super) fn new(surface: &NurbsSurface<Vector4>) -> Option<Self> {
        let grid = decompose_bezier_grid(surface)?;
        Some(Self {
            patches: grid.patches,
        })
    }

    /// The certified box of the surface over `[u0, u1] x [v0, v1]` (the
    /// union over the patches the rectangle meets), widened by the rounding
    /// pad. `None` when a weight is not positive there (no enclosure).
    pub(super) fn enclose(&self, u: (f64, f64), v: (f64, f64)) -> Option<Aabb> {
        let (ulo, uhi) = (u.0.min(u.1), u.0.max(u.1));
        let (vlo, vhi) = (v.0.min(v.1), v.0.max(v.1));
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        let mut any = false;
        for patch in &self.patches {
            let (a0, a1) = (ulo.max(patch.u.0), uhi.min(patch.u.1));
            let (b0, b1) = (vlo.max(patch.v.0), vhi.min(patch.v.1));
            if a0 > a1 || b0 > b1 {
                continue;
            }
            let local = |x: f64, k: (f64, f64)| {
                let span = k.1 - k.0;
                if span > 0.0 {
                    ((x - k.0) / span).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            };
            let (s0, s1) = (local(a0, patch.u), local(a1, patch.u));
            let (t0, t1) = (local(b0, patch.v), local(b1, patch.v));
            // restrict along u (index a) for every v column b, then along v
            let degree_v = patch.grid[0].len();
            let mut grid = patch.grid.clone();
            for b in 0..degree_v {
                let mut column: Vec<[f64; 4]> = grid.iter().map(|row| row[b]).collect();
                restrict(&mut column, s0, s1);
                for (row, value) in grid.iter_mut().zip(column) {
                    row[b] = value;
                }
            }
            for row in grid.iter_mut() {
                restrict(row, t0, t1);
            }
            for row in &grid {
                for c in row {
                    if !(c[3] > 0.0) {
                        return None;
                    }
                    for k in 0..3 {
                        let x = c[k] / c[3];
                        lo[k] = lo[k].min(x);
                        hi[k] = hi[k].max(x);
                    }
                }
            }
            any = true;
        }
        if !any {
            return None;
        }
        let scale = 1.0 + (0..3).fold(0.0f64, |m, k| m.max(lo[k].abs()).max(hi[k].abs()));
        let pad = ROUNDING_PAD * scale;
        Some((
            [lo[0] - pad, lo[1] - pad, lo[2] - pad],
            [hi[0] + pad, hi[1] + pad, hi[2] + pad],
        ))
    }
}

/// Restricts Bézier coefficients on `[0, 1]` to `[t0, t1]` (de Casteljau:
/// keep the left part at `t1`, then the right part at `t0 / t1`).
fn restrict(coeffs: &mut [[f64; 4]], t0: f64, t1: f64) {
    let n = coeffs.len();
    if n < 2 {
        return;
    }
    let (t0, t1) = (t0.clamp(0.0, 1.0), t1.clamp(0.0, 1.0));
    if t1 <= 0.0 {
        if let Some(&first) = coeffs.first() {
            coeffs.fill(first);
        }
        return;
    }
    if t1 < 1.0 {
        split_keep_left(coeffs, t1);
    }
    let s = t0 / t1;
    if s > 0.0 {
        split_keep_right(coeffs, s.min(1.0));
    }
}

fn lerp(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    [
        a[0] + t * (b[0] - a[0]),
        a[1] + t * (b[1] - a[1]),
        a[2] + t * (b[2] - a[2]),
        a[3] + t * (b[3] - a[3]),
    ]
}

/// Coefficients of the piece over `[0, t]`.
fn split_keep_left(coeffs: &mut [[f64; 4]], t: f64) {
    let n = coeffs.len();
    let mut work = coeffs.to_vec();
    for level in 1..n {
        for i in (level..n).rev() {
            let prev = work.get(i - 1).copied();
            if let (Some(prev), Some(curr)) = (prev, work.get_mut(i)) {
                *curr = lerp(prev, *curr, t);
            }
        }
        if let (Some(dst), Some(&val)) = (coeffs.get_mut(level), work.get(level)) {
            *dst = val;
        }
    }
}

/// Coefficients of the piece over `[t, 1]`.
fn split_keep_right(coeffs: &mut [[f64; 4]], t: f64) {
    let n = coeffs.len();
    for level in 1..n {
        for i in 0..n - level {
            let next = coeffs.get(i + 1).copied();
            if let (Some(curr), Some(next)) = (coeffs.get_mut(i), next) {
                *curr = lerp(*curr, next, t);
            }
        }
    }
}

fn box_point_gap(b: &Aabb, p: [f64; 3]) -> f64 {
    let mut s = 0.0;
    for ((&lo, &hi), &pk) in b.0.iter().zip(b.1.iter()).zip(p.iter()) {
        let d = (lo - pk).max(0.0).max(pk - hi);
        s += d * d;
    }
    s.sqrt()
}

fn box_box_gap(a: &Aabb, b: &Aabb) -> f64 {
    let mut s = 0.0;
    for (((&alo, &ahi), &blo), &bhi) in a.0.iter().zip(a.1.iter()).zip(b.0.iter()).zip(b.1.iter()) {
        let d = (alo - bhi).max(0.0).max(blo - ahi);
        s += d * d;
    }
    s.sqrt()
}

/// A straight uv segment of one face (an authored edge's side), with its
/// encloser and surface: the edge curve `C(t) = S(a + t (b - a))`.
pub(super) struct SideCurve<'a> {
    pub(super) encloser: &'a FaceEncloser,
    pub(super) surface: &'a NurbsSurface<Vector4>,
    pub(super) a: [f64; 2],
    pub(super) b: [f64; 2],
}

impl SideCurve<'_> {
    fn uv(&self, t: f64) -> [f64; 2] {
        [
            self.a[0] + t * (self.b[0] - self.a[0]),
            self.a[1] + t * (self.b[1] - self.a[1]),
        ]
    }
    fn eval(&self, t: f64) -> [f64; 3] {
        let uv = self.uv(t);
        let p = self.surface.subs(uv[0], uv[1]);
        [p.x, p.y, p.z]
    }
    /// The box of the curve over `[t0, t1]`: the surface over the uv
    /// rectangle spanned by the segment's two ends (it contains the
    /// sub-segment; for an iso side the rectangle is a line).
    pub(super) fn enclose(&self, t0: f64, t1: f64) -> Option<Aabb> {
        let (p, q) = (self.uv(t0), self.uv(t1));
        self.encloser.enclose((p[0], q[0]), (p[1], q[1]))
    }
}

/// Whether `p` lies on the side curve within `exact` (branch and bound over
/// the curve parameter).
pub(super) fn point_on_curve(curve: &SideCurve<'_>, p: [f64; 3], exact: f64) -> Decision {
    let mut upper = f64::INFINITY;
    let mut open: Vec<(f64, f64, f64)> = Vec::new(); // (lower, t0, t1)
    match curve.enclose(0.0, 1.0) {
        Some(b) => open.push((box_point_gap(&b, p), 0.0, 1.0)),
        None => {
            return Decision::Unresolved {
                lower: 0.0,
                upper: dist3(curve.eval(0.5), p),
            }
        }
    }
    let mut examined = 0usize;
    while let Some(index) = open
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.0.total_cmp(&b.0))
        .map(|(i, _)| i)
    {
        let (lower, t0, t1) = open.swap_remove(index);
        if lower > exact {
            // every remaining box is at least this far (popped in order)
            return if upper <= exact {
                Decision::On { gap: upper }
            } else {
                Decision::Off { lower }
            };
        }
        let tm = 0.5 * (t0 + t1);
        upper = upper.min(dist3(curve.eval(tm), p));
        if upper <= exact {
            return Decision::On { gap: upper };
        }
        examined += 1;
        if examined >= BOX_BUDGET {
            let floor = open.iter().map(|o| o.0).fold(lower, f64::min);
            return Decision::Unresolved {
                lower: floor,
                upper,
            };
        }
        for (a, b) in [(t0, tm), (tm, t1)] {
            match curve.enclose(a, b) {
                Some(bx) => open.push((box_point_gap(&bx, p), a, b)),
                None => return Decision::Unresolved { lower: 0.0, upper },
            }
        }
    }
    Decision::Off {
        lower: f64::INFINITY,
    }
}

/// Whether two side curves come within `exact` of each other (branch and
/// bound over pairs of parameter intervals): `On` for a crossing, `Off` for
/// a certified near miss. With the decision, the midpoint of the closest
/// pair of evaluated points found (the crossing, when `On`).
pub(super) fn curves_meet(
    a: &SideCurve<'_>,
    b: &SideCurve<'_>,
    exact: f64,
) -> (Decision, [f64; 3]) {
    let mut upper = f64::INFINITY;
    let mid = |p: [f64; 3], q: [f64; 3]| {
        [
            0.5 * (p[0] + q[0]),
            0.5 * (p[1] + q[1]),
            0.5 * (p[2] + q[2]),
        ]
    };
    let mut at = mid(a.eval(0.5), b.eval(0.5));
    let (Some(ba), Some(bb)) = (a.enclose(0.0, 1.0), b.enclose(0.0, 1.0)) else {
        return (
            Decision::Unresolved {
                lower: 0.0,
                upper: dist3(a.eval(0.5), b.eval(0.5)),
            },
            at,
        );
    };
    // (lower, s0, s1, t0, t1)
    let mut open: Vec<(f64, f64, f64, f64, f64)> =
        vec![(box_box_gap(&ba, &bb), 0.0, 1.0, 0.0, 1.0)];
    let mut examined = 0usize;
    while let Some(index) = open
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.0.total_cmp(&b.0))
        .map(|(i, _)| i)
    {
        let (lower, s0, s1, t0, t1) = open.swap_remove(index);
        if lower > exact {
            return if upper <= exact {
                (Decision::On { gap: upper }, at)
            } else {
                (Decision::Off { lower }, at)
            };
        }
        let (sm, tm) = (0.5 * (s0 + s1), 0.5 * (t0 + t1));
        let (pa, pb) = (a.eval(sm), b.eval(tm));
        let gap = dist3(pa, pb);
        if gap < upper {
            upper = gap;
            at = mid(pa, pb);
        }
        if upper <= exact {
            return (Decision::On { gap: upper }, at);
        }
        examined += 1;
        if examined >= BOX_BUDGET {
            let floor = open.iter().map(|o| o.0).fold(lower, f64::min);
            return (
                Decision::Unresolved {
                    lower: floor,
                    upper,
                },
                at,
            );
        }
        for (p0, p1) in [(s0, sm), (sm, s1)] {
            for (q0, q1) in [(t0, tm), (tm, t1)] {
                let (Some(x), Some(y)) = (a.enclose(p0, p1), b.enclose(q0, q1)) else {
                    return (Decision::Unresolved { lower: 0.0, upper }, at);
                };
                open.push((box_box_gap(&x, &y), p0, p1, q0, q1));
            }
        }
    }
    (
        Decision::Off {
            lower: f64::INFINITY,
        },
        at,
    )
}

/// Whether `p` lies on the face surface within `exact` over the uv
/// rectangle `domain` (branch and bound over uv rectangles). The trim is
/// the caller's: this decides the surface only.
pub(super) fn point_on_surface(
    encloser: &FaceEncloser,
    surface: &NurbsSurface<Vector4>,
    domain: ((f64, f64), (f64, f64)),
    p: [f64; 3],
    exact: f64,
) -> (Decision, [f64; 2]) {
    let eval = |u: f64, v: f64| {
        let q = surface.subs(u, v);
        [q.x, q.y, q.z]
    };
    let mut upper = f64::INFINITY;
    let mut at = [domain.0 .0, domain.1 .0];
    let Some(whole) = encloser.enclose(domain.0, domain.1) else {
        return (Decision::Unresolved { lower: 0.0, upper }, at);
    };
    // (lower, u0, u1, v0, v1)
    let mut open: Vec<(f64, f64, f64, f64, f64)> = vec![(
        box_point_gap(&whole, p),
        domain.0 .0,
        domain.0 .1,
        domain.1 .0,
        domain.1 .1,
    )];
    let mut examined = 0usize;
    while let Some(index) = open
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.0.total_cmp(&b.0))
        .map(|(i, _)| i)
    {
        let (lower, u0, u1, v0, v1) = open.swap_remove(index);
        if lower > exact {
            return if upper <= exact {
                (Decision::On { gap: upper }, at)
            } else {
                (Decision::Off { lower }, at)
            };
        }
        let (um, vm) = (0.5 * (u0 + u1), 0.5 * (v0 + v1));
        let gap = dist3(eval(um, vm), p);
        if gap < upper {
            upper = gap;
            at = [um, vm];
        }
        if upper <= exact {
            return (Decision::On { gap: upper }, at);
        }
        examined += 1;
        if examined >= BOX_BUDGET {
            let floor = open.iter().map(|o| o.0).fold(lower, f64::min);
            return (
                Decision::Unresolved {
                    lower: floor,
                    upper,
                },
                at,
            );
        }
        for (a0, a1) in [(u0, um), (um, u1)] {
            for (b0, b1) in [(v0, vm), (vm, v1)] {
                let Some(bx) = encloser.enclose((a0, a1), (b0, b1)) else {
                    return (Decision::Unresolved { lower: 0.0, upper }, at);
                };
                open.push((box_point_gap(&bx, p), a0, a1, b0, b1));
            }
        }
    }
    (
        Decision::Off {
            lower: f64::INFINITY,
        },
        at,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use truck_geometry::prelude::{BSplineSurface, KnotVec};

    trait IsOn {
        fn is_on_(&self) -> bool;
    }
    impl IsOn for Decision {
        fn is_on_(&self) -> bool {
            matches!(self, Decision::On { .. })
        }
    }

    /// A bilinear flat patch z = 0 over [0, 2] x [0, 1] (weights 1).
    fn flat() -> NurbsSurface<Vector4> {
        let knots = KnotVec::bezier_knot(1);
        let cps = vec![
            vec![
                Vector4::new(0.0, 0.0, 0.0, 1.0),
                Vector4::new(0.0, 1.0, 0.0, 1.0),
            ],
            vec![
                Vector4::new(2.0, 0.0, 0.0, 1.0),
                Vector4::new(2.0, 1.0, 0.0, 1.0),
            ],
        ];
        NurbsSurface::new(BSplineSurface::new((knots.clone(), knots), cps))
    }

    /// A rational quarter cylinder: u along the arc (radius 1, weights
    /// 1, sqrt(2)/2, 1), v along z in [0, 1].
    fn quarter_cylinder() -> NurbsSurface<Vector4> {
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let uk = KnotVec::bezier_knot(2);
        let vk = KnotVec::bezier_knot(1);
        let arc = [[1.0, 0.0, 1.0], [1.0, 1.0, w], [0.0, 1.0, 1.0]];
        let cps = arc
            .iter()
            .map(|c| {
                vec![
                    Vector4::new(c[0] * c[2], c[1] * c[2], 0.0, c[2]),
                    Vector4::new(c[0] * c[2], c[1] * c[2], c[2], c[2]),
                ]
            })
            .collect();
        NurbsSurface::new(BSplineSurface::new((uk, vk), cps))
    }

    #[test]
    fn enclosure_contains_sampled_points_and_shrinks() -> Result<(), String> {
        let s = quarter_cylinder();
        let e = FaceEncloser::new(&s).ok_or_else(|| "decomposes".to_string())?;
        let whole = e
            .enclose((0.0, 1.0), (0.0, 1.0))
            .ok_or_else(|| "encloses".to_string())?;
        let small = e
            .enclose((0.4, 0.45), (0.2, 0.25))
            .ok_or_else(|| "encloses".to_string())?;
        for i in 0..=20 {
            for j in 0..=20 {
                let (u, v) = (i as f64 / 20.0, j as f64 / 20.0);
                let p = s.subs(u, v);
                assert_eq!(box_point_gap(&whole, [p.x, p.y, p.z]), 0.0);
            }
        }
        for i in 0..=10 {
            let (u, v) = (0.4 + 0.005 * i as f64, 0.2 + 0.005 * i as f64);
            let p = s.subs(u, v);
            assert_eq!(box_point_gap(&small, [p.x, p.y, p.z]), 0.0);
        }
        let width = |b: &Aabb| {
            b.1.iter()
                .zip(b.0.iter())
                .map(|(&hi, &lo)| hi - lo)
                .fold(0.0f64, f64::max)
        };
        assert!(
            width(&small) < 0.2 * width(&whole),
            "the sub-box encloses tighter"
        );
        Ok(())
    }

    #[test]
    fn point_on_curve_returns_all_three_outcomes() -> Result<(), String> {
        let s = quarter_cylinder();
        let e = FaceEncloser::new(&s).ok_or_else(|| "decomposes".to_string())?;
        // the arc at z = 0 (v = 0 side)
        let side = SideCurve {
            encloser: &e,
            surface: &s,
            a: [0.0, 0.0],
            b: [1.0, 0.0],
        };
        let on = s.subs(0.3, 0.0);
        assert!(point_on_curve(&side, [on.x, on.y, on.z], 1.0e-9).is_on_());
        // 1e-5 off the arc, radially: certified off at exact 1e-9
        let r = (on.x * on.x + on.y * on.y).sqrt();
        let off = [on.x * (r + 1.0e-5) / r, on.y * (r + 1.0e-5) / r, 0.0];
        assert!(matches!(
            point_on_curve(&side, off, 1.0e-9),
            Decision::Off { .. }
        ));
        // 1e-9 off with exact just under it: not decidable inside the budget
        // is allowed, but it must never answer On.
        let close = [on.x * (r + 2.0e-9) / r, on.y * (r + 2.0e-9) / r, 0.0];
        assert!(!point_on_curve(&side, close, 1.0e-9).is_on_());
        Ok(())
    }

    #[test]
    fn curves_meet_separates_a_near_miss_from_a_crossing() -> Result<(), String> {
        let s = flat();
        let e = FaceEncloser::new(&s).ok_or_else(|| "decomposes".to_string())?;
        // diagonal across the flat patch
        let diag = SideCurve {
            encloser: &e,
            surface: &s,
            a: [0.0, 0.0],
            b: [1.0, 1.0],
        };
        let cross = SideCurve {
            encloser: &e,
            surface: &s,
            a: [0.0, 1.0],
            b: [1.0, 0.0],
        };
        assert!(curves_meet(&diag, &cross, 1.0e-9).0.is_on_());
        // a parallel side 1e-4 away (in v) never meets the u-axis side
        let bottom = SideCurve {
            encloser: &e,
            surface: &s,
            a: [0.0, 0.0],
            b: [1.0, 0.0],
        };
        let near = SideCurve {
            encloser: &e,
            surface: &s,
            a: [0.0, 1.0e-4],
            b: [1.0, 1.0e-4],
        };
        assert!(matches!(
            curves_meet(&bottom, &near, 1.0e-9).0,
            Decision::Off { .. }
        ));
        Ok(())
    }

    #[test]
    fn point_on_surface_decides_on_and_off() -> Result<(), String> {
        let s = quarter_cylinder();
        let e = FaceEncloser::new(&s).ok_or_else(|| "decomposes".to_string())?;
        let q = s.subs(0.7, 0.4);
        let (d, uv) = point_on_surface(&e, &s, ((0.0, 1.0), (0.0, 1.0)), [q.x, q.y, q.z], 1.0e-9);
        assert!(d.is_on_(), "{d:?}");
        assert!((uv[1] - 0.4).abs() < 1.0e-3);
        let r = (q.x * q.x + q.y * q.y).sqrt();
        let out = [q.x * (r + 1.0e-4) / r, q.y * (r + 1.0e-4) / r, q.z];
        let (d, _) = point_on_surface(&e, &s, ((0.0, 1.0), (0.0, 1.0)), out, 1.0e-9);
        assert!(matches!(d, Decision::Off { .. }), "{d:?}");
        Ok(())
    }

    #[test]
    fn restrict_reproduces_the_sub_curve() -> Result<(), String> {
        // a quadratic Bezier, restricted to [0.25, 0.75], evaluated at its
        // ends, equals the original at 0.25 and 0.75
        let mut c = vec![
            [0.0, 0.0, 0.0, 1.0],
            [1.0, 2.0, 0.0, 1.0],
            [2.0, 0.0, 0.0, 1.0],
        ];
        let eval = |c: &[[f64; 4]], t: f64| -> Result<[f64; 4], String> {
            let mut w = c.to_vec();
            split_keep_right(&mut w, t);
            w.first().copied().ok_or_else(|| "empty curve".to_string())
        };
        let (a, b) = (eval(&c, 0.25)?, eval(&c, 0.75)?);
        restrict(&mut c, 0.25, 0.75);
        const TOL: f64 = 1.0e-14; // H-3: de Casteljau restriction tolerance
        let [c0, _, c2] = c.as_slice() else {
            return Err(format!("expected 3 control points, got {}", c.len()));
        };
        for ((&ak, &bk), (&c0k, &c2k)) in a.iter().zip(b.iter()).zip(c0.iter().zip(c2.iter())) {
            assert!((c0k - ak).abs() < TOL);
            assert!((c2k - bk).abs() < TOL);
        }
        Ok(())
    }
}
