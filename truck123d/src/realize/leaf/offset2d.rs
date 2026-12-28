//! Planar offsets of regions bounded by lines and circular arcs.
//!
//! Two operations share one arrangement and differ only in the selector:
//!
//! - **Round** is the Euclidean offset `{x : sd(x) <= d}`. Its boundary lies
//!   in the union of the exact candidate curves (each line and arc moved `d`
//!   along its outward normal, and the radius-`|d|` circle about each corner);
//!   a candidate piece between two crossings is on the boundary exactly when
//!   its points are at signed distance `d` from the source.
//! - **Miter** and **bevel** are not distance level sets (a miter tip is
//!   farther than `|d|`). Each source loop gives one raw closed offset loop
//!   (the moved edges, joined at a diverging corner along both end tangents
//!   to their crossing, or by a chord); the result is the region of positive
//!   winding of the raw loops.
//!
//! Outer loops run counter-clockwise and holes clockwise, so the right normal
//! of every edge points out of the region and `d > 0` grows it. Inverted arcs
//! (radius reaching zero) are dropped: their points are never at distance
//! `|d|` from the source.
//!
//! The arithmetic is floating point; every kept piece is checked against its
//! selector at its midpoint and the worst residual is reported, so the result
//! is graded `FloatDecided`.

use std::f64::consts::TAU;

/// A point in the offset plane.
pub type P2 = [f64; 2];

/// One boundary curve of a planar region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    /// The segment from `a` to `b`.
    Line {
        /// Start point.
        a: P2,
        /// End point.
        b: P2,
    },
    /// The arc of the circle `(c, r)` from angle `a0`, turning `sweep`
    /// radians (positive counter-clockwise). `|sweep| = TAU` is a full circle.
    Arc {
        /// Center.
        c: P2,
        /// Radius.
        r: f64,
        /// Start angle (radians).
        a0: f64,
        /// Signed turn (radians).
        sweep: f64,
    },
}

/// The corner treatment of an offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// The Euclidean offset: corners become arcs of radius `|d|`.
    Round,
    /// Moved edges are extended to their crossing.
    Miter,
    /// Moved edges are joined by a straight chord.
    Bevel,
}

/// One face of an offset result: an outer loop and its holes.
#[derive(Clone, Debug, PartialEq)]
pub struct Face2 {
    /// Counter-clockwise outer loop.
    pub outer: Vec<Seg>,
    /// Clockwise hole loops.
    pub holes: Vec<Vec<Seg>>,
}

/// The offset of a region.
#[derive(Clone, Debug, PartialEq)]
pub struct Offset2 {
    /// The faces of the result (empty when the region vanishes).
    pub faces: Vec<Face2>,
    /// The largest selector residual over the kept pieces, in model units.
    pub max_residual: f64,
}

/// Why an offset was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum OffsetRefusal {
    /// A loop's edges do not chain end to start.
    OpenLoop,
    /// A loop with fewer than one edge, or a zero-length edge.
    Degenerate,
    /// The distance is not finite.
    BadDistance,
    /// A miter or bevel offset that inverts an arc (radius through zero).
    InvertedArc,
    /// The kept pieces did not close into loops.
    Unchained,
}

impl std::fmt::Display for OffsetRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::OpenLoop => "a loop does not close",
            Self::Degenerate => "a degenerate loop or edge",
            Self::BadDistance => "a non-finite offset distance",
            Self::InvertedArc => "a miter or bevel offset that inverts an arc",
            Self::Unchained => "the offset boundary did not close into loops",
        };
        f.write_str(text)
    }
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}
fn scale(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}
fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn norm(a: P2) -> f64 {
    dot(a, a).sqrt()
}
fn dist(a: P2, b: P2) -> f64 {
    norm(sub(a, b))
}
fn unit(a: P2) -> P2 {
    let n = norm(a);
    if n > 0.0 { scale(a, 1.0 / n) } else { a }
}
/// The right normal of a direction (outward for a counter-clockwise loop).
fn right(t: P2) -> P2 {
    [t[1], -t[0]]
}
fn polar(c: P2, r: f64, a: f64) -> P2 {
    [c[0] + r * a.cos(), c[1] + r * a.sin()]
}

impl Seg {
    /// The point at parameter `t` in `[0, 1]`.
    pub fn at(&self, t: f64) -> P2 {
        match *self {
            Self::Line { a, b } => add(a, scale(sub(b, a), t)),
            Self::Arc { c, r, a0, sweep } => polar(c, r, a0 + t * sweep),
        }
    }

    /// The start point.
    pub fn start(&self) -> P2 {
        self.at(0.0)
    }

    /// The end point.
    pub fn end(&self) -> P2 {
        self.at(1.0)
    }

    /// The unit tangent at parameter `t`, in the direction of travel.
    pub fn tangent(&self, t: f64) -> P2 {
        match *self {
            Self::Line { a, b } => unit(sub(b, a)),
            Self::Arc { a0, sweep, .. } => {
                let a = a0 + t * sweep;
                let s = sweep.signum();
                [-a.sin() * s, a.cos() * s]
            }
        }
    }

    /// The arc length.
    pub fn length(&self) -> f64 {
        match *self {
            Self::Line { a, b } => dist(a, b),
            Self::Arc { r, sweep, .. } => r * sweep.abs(),
        }
    }

    /// The same curve traversed the other way.
    pub fn reversed(&self) -> Self {
        match *self {
            Self::Line { a, b } => Self::Line { a: b, b: a },
            Self::Arc { c, r, a0, sweep } => Self::Arc {
                c,
                r,
                a0: a0 + sweep,
                sweep: -sweep,
            },
        }
    }

    fn is_full_circle(&self) -> bool {
        matches!(*self, Self::Arc { sweep, .. } if sweep.abs() >= TAU - 1.0e-12)
    }

    /// The sub-curve between parameters `t0 < t1`.
    fn piece(&self, t0: f64, t1: f64) -> Self {
        match *self {
            Self::Line { .. } => Self::Line {
                a: self.at(t0),
                b: self.at(t1),
            },
            Self::Arc { c, r, a0, sweep } => Self::Arc {
                c,
                r,
                a0: a0 + t0 * sweep,
                sweep: (t1 - t0) * sweep,
            },
        }
    }

    /// The parameter of a point known to lie on the curve, if it lies within
    /// the curve's extent (to `tol` in model units).
    fn param_of(&self, p: P2, tol: f64) -> Option<f64> {
        match *self {
            Self::Line { a, b } => {
                let d = sub(b, a);
                let l2 = dot(d, d);
                if l2 <= 0.0 {
                    return None;
                }
                let t = dot(sub(p, a), d) / l2;
                let slack = tol / l2.sqrt();
                (t >= -slack && t <= 1.0 + slack).then(|| t.clamp(0.0, 1.0))
            }
            Self::Arc { c, r, a0, sweep } => {
                let a = (p[1] - c[1]).atan2(p[0] - c[0]);
                let mut rel = (a - a0) * sweep.signum();
                rel = rel.rem_euclid(TAU);
                let span = sweep.abs();
                let slack = tol / r.max(f64::MIN_POSITIVE);
                if rel <= span + slack {
                    Some((rel / span).min(1.0))
                } else if rel >= TAU - slack {
                    Some(0.0)
                } else {
                    None
                }
            }
        }
    }

    /// The distance from `p` to the curve.
    fn distance(&self, p: P2) -> f64 {
        match *self {
            Self::Line { a, b } => {
                let d = sub(b, a);
                let l2 = dot(d, d);
                let t = if l2 > 0.0 {
                    (dot(sub(p, a), d) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                dist(p, add(a, scale(d, t)))
            }
            Self::Arc { c, r, a0, sweep } => {
                let a = (p[1] - c[1]).atan2(p[0] - c[0]);
                let rel = ((a - a0) * sweep.signum()).rem_euclid(TAU);
                if rel <= sweep.abs() {
                    (dist(p, c) - r).abs()
                } else {
                    dist(p, self.start()).min(dist(p, self.end()))
                }
            }
        }
    }

    /// Signed crossings of the ray `p + s u` (`s > 0`) with the curve: `+1`
    /// when the curve crosses the ray from right to left. The half-open
    /// parameter rule `[0, 1)` counts a shared loop vertex once.
    fn ray_winding(&self, p: P2, u: P2) -> i32 {
        let mut w = 0;
        let mut count = |t: f64, s: f64| {
            if s > 0.0 && (0.0..1.0).contains(&t) {
                let sign = cross(u, self.tangent(t));
                if sign > 0.0 {
                    w += 1;
                } else if sign < 0.0 {
                    w -= 1;
                }
            }
        };
        match *self {
            Self::Line { a, b } => {
                let d = sub(b, a);
                let den = cross(u, d);
                if den != 0.0 {
                    let ap = sub(a, p);
                    let s = cross(ap, d) / den;
                    let t = cross(ap, u) / den;
                    count(t, s);
                }
            }
            Self::Arc { c, r, .. } => {
                let f = sub(p, c);
                let bq = dot(f, u);
                let cq = dot(f, f) - r * r;
                let disc = bq * bq - cq;
                if disc > 0.0 {
                    let root = disc.sqrt();
                    for s in [-bq - root, -bq + root] {
                        let q = add(p, scale(u, s));
                        if let Some(t) = self.param_of(q, 0.0) {
                            count(t, s);
                        }
                    }
                }
            }
        }
        w
    }
}

/// The intersection points of two curves (their full extents).
fn intersections(x: &Seg, y: &Seg, tol: f64) -> Vec<P2> {
    let raw: Vec<P2> = match (*x, *y) {
        (Seg::Line { a, b }, Seg::Line { a: c, b: d }) => {
            let r = sub(b, a);
            let s = sub(d, c);
            let den = cross(r, s);
            if den.abs() <= 1.0e-15 * norm(r) * norm(s) {
                // Parallel: collinear overlaps meet at the overlap's ends.
                let mut out = Vec::new();
                if x.distance(c) <= tol {
                    for q in [a, b, c, d] {
                        if x.distance(q) <= tol && y.distance(q) <= tol {
                            out.push(q);
                        }
                    }
                }
                out
            } else {
                let t = cross(sub(c, a), s) / den;
                vec![add(a, scale(r, t))]
            }
        }
        (Seg::Line { a, b }, Seg::Arc { c, r, .. })
        | (Seg::Arc { c, r, .. }, Seg::Line { a, b }) => {
            let u = unit(sub(b, a));
            let f = sub(a, c);
            let bq = dot(f, u);
            let cq = dot(f, f) - r * r;
            let disc = bq * bq - cq;
            if disc < -tol * r {
                Vec::new()
            } else {
                let root = disc.max(0.0).sqrt();
                if root <= 100.0 * tol {
                    // Tangent: one touching point, not two rounding apart.
                    vec![add(a, scale(u, -bq))]
                } else {
                    vec![add(a, scale(u, -bq - root)), add(a, scale(u, -bq + root))]
                }
            }
        }
        (Seg::Arc { c: c0, r: r0, .. }, Seg::Arc { c: c1, r: r1, .. }) => {
            let d = sub(c1, c0);
            let l = norm(d);
            if l <= tol {
                // Concentric: equal circles overlap; their ends split them.
                if (r0 - r1).abs() <= tol {
                    [x.start(), x.end(), y.start(), y.end()].to_vec()
                } else {
                    Vec::new()
                }
            } else {
                let along = (l * l + r0 * r0 - r1 * r1) / (2.0 * l);
                let h2 = r0 * r0 - along * along;
                if h2 < -tol * r0.max(r1) {
                    Vec::new()
                } else {
                    let h = h2.max(0.0).sqrt();
                    let e = scale(d, 1.0 / l);
                    let m = add(c0, scale(e, along));
                    let n = [-e[1], e[0]];
                    if h <= 100.0 * tol {
                        vec![m]
                    } else {
                        vec![add(m, scale(n, h)), add(m, scale(n, -h))]
                    }
                }
            }
        }
    };
    raw.into_iter()
        .filter(|&p| x.param_of(p, tol).is_some() && y.param_of(p, tol).is_some())
        .collect()
}

/// A closed loop oriented so that consecutive edges chain end to start; the
/// first edge keeps its direction unless only its reverse chains.
fn chain_loop(edges: &[Seg], tol: f64) -> Result<Vec<Seg>, OffsetRefusal> {
    if edges.is_empty() {
        return Err(OffsetRefusal::Degenerate);
    }
    if edges.iter().any(|e| e.length() <= tol) {
        return Err(OffsetRefusal::Degenerate);
    }
    if edges.len() == 1 {
        return if edges[0].is_full_circle() || dist(edges[0].start(), edges[0].end()) <= tol {
            Ok(edges.to_vec())
        } else {
            Err(OffsetRefusal::OpenLoop)
        };
    }
    let mut first = edges[0];
    let second = edges[1];
    let meets = |p: P2| dist(p, second.start()) <= tol || dist(p, second.end()) <= tol;
    if !meets(first.end()) && meets(first.start()) {
        first = first.reversed();
    }
    let mut out = vec![first];
    for e in &edges[1..] {
        let at = out.last().map(Seg::end).unwrap_or(first.end());
        if dist(e.start(), at) <= tol {
            out.push(*e);
        } else if dist(e.end(), at) <= tol {
            out.push(e.reversed());
        } else {
            return Err(OffsetRefusal::OpenLoop);
        }
    }
    let last = out.last().map(Seg::end).unwrap_or(first.end());
    if dist(last, out[0].start()) > tol {
        return Err(OffsetRefusal::OpenLoop);
    }
    Ok(out)
}

/// Twice the signed area enclosed by a loop (positive counter-clockwise).
fn signed_area2(lp: &[Seg]) -> f64 {
    lp.iter()
        .map(|e| match *e {
            Seg::Line { a, b } => cross(a, b),
            // The integral of x dy - y dx along the arc.
            Seg::Arc { c, r, sweep, .. } => cross(c, sub(e.end(), e.start())) + r * r * sweep,
        })
        .sum()
}

/// The winding number of `p` with respect to closed loops.
fn winding(loops: &[Vec<Seg>], p: P2) -> i32 {
    // An irrational ray direction keeps tangencies and vertex hits off the
    // ray for all but measure-zero inputs.
    let a: f64 = 0.618_033_988_749_894_8;
    let u = [a.cos(), a.sin()];
    loops
        .iter()
        .flat_map(|lp| lp.iter())
        .map(|e| e.ray_winding(p, u))
        .sum()
}

/// The source region in canonical orientation: the first loop is the outer
/// boundary (made counter-clockwise), every other loop is a hole (made
/// clockwise).
fn orient(loops: &[Vec<Seg>], tol: f64) -> Result<Vec<Vec<Seg>>, OffsetRefusal> {
    let mut out = Vec::with_capacity(loops.len());
    for (i, lp) in loops.iter().enumerate() {
        let mut lp = chain_loop(lp, tol)?;
        let ccw = signed_area2(&lp) > 0.0;
        if ccw != (i == 0) {
            lp = lp.iter().rev().map(Seg::reversed).collect();
        }
        out.push(lp);
    }
    Ok(out)
}

/// The curve moved `d` along its right normal, or `None` when an arc's
/// radius reaches zero (the whole arc inverts).
fn moved(e: &Seg, d: f64, tol: f64) -> Option<Seg> {
    match *e {
        Seg::Line { a, b } => {
            let n = right(unit(sub(b, a)));
            Some(Seg::Line {
                a: add(a, scale(n, d)),
                b: add(b, scale(n, d)),
            })
        }
        Seg::Arc { c, r, a0, sweep } => {
            // Counter-clockwise travel has the center on the left, so the
            // right normal points away from it.
            let r2 = if sweep > 0.0 { r + d } else { r - d };
            (r2 > tol).then_some(Seg::Arc {
                c,
                r: r2,
                a0,
                sweep,
            })
        }
    }
}

/// The scale of a region (its bounding-box diagonal, at least 1).
fn extent(loops: &[Vec<Seg>]) -> f64 {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for e in loops.iter().flatten() {
        let mut pts = vec![e.start(), e.end(), e.at(0.5)];
        if let Seg::Arc { c, r, .. } = *e {
            pts.extend([[c[0] - r, c[1] - r], [c[0] + r, c[1] + r]]);
        }
        for p in pts {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    norm(sub(hi, lo)).max(1.0)
}

/// Splits every candidate at its crossings with every other candidate.
fn split_all(candidates: &[Seg], tol: f64) -> Vec<Seg> {
    let mut cuts: Vec<Vec<f64>> = candidates
        .iter()
        .map(|c| {
            if c.is_full_circle() {
                vec![0.0]
            } else {
                vec![0.0, 1.0]
            }
        })
        .collect();
    for i in 0..candidates.len() {
        for j in (i + 1)..candidates.len() {
            for p in intersections(&candidates[i], &candidates[j], tol) {
                if let Some(t) = candidates[i].param_of(p, tol) {
                    cuts[i].push(t);
                }
                if let Some(t) = candidates[j].param_of(p, tol) {
                    cuts[j].push(t);
                }
            }
        }
    }
    let mut pieces = Vec::new();
    for (c, ts) in candidates.iter().zip(cuts.iter_mut()) {
        ts.sort_by(f64::total_cmp);
        let len = c.length().max(f64::MIN_POSITIVE);
        ts.dedup_by(|b, a| (*b - *a) * len <= tol);
        if c.is_full_circle() {
            let first = ts.first().copied().unwrap_or(0.0);
            ts.push(first + 1.0);
        }
        for w in ts.windows(2) {
            if (w[1] - w[0]) * len > tol {
                pieces.push(c.piece(w[0], w[1]));
            }
        }
    }
    pieces
}

/// Chains directed pieces into closed loops. At a vertex with several exits
/// (two loops touching at a point) the exit is the first one clockwise from
/// the reversed arrival direction, so the region stays on the left.
fn chain_pieces(pieces: Vec<Seg>, tol: f64) -> Result<Vec<Vec<Seg>>, OffsetRefusal> {
    let mut used = vec![false; pieces.len()];
    let mut loops = Vec::new();
    for start in 0..pieces.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut lp = vec![pieces[start]];
        let origin = pieces[start].start();
        loop {
            let last = lp[lp.len() - 1];
            let at = last.end();
            if dist(at, origin) <= tol && !lp.is_empty() {
                break;
            }
            let back = scale(last.tangent(1.0), -1.0);
            let mut best: Option<(usize, f64)> = None;
            for (k, p) in pieces.iter().enumerate() {
                if used[k] || dist(p.start(), at) > tol {
                    continue;
                }
                let out = p.tangent(0.0);
                // Clockwise angle from `back` to `out`, in (0, TAU].
                let mut angle = -(cross(back, out).atan2(dot(back, out)));
                if angle <= 0.0 {
                    angle += TAU;
                }
                if best.is_none_or(|(_, a)| angle < a) {
                    best = Some((k, angle));
                }
            }
            let Some((k, _)) = best else {
                return Err(OffsetRefusal::Unchained);
            };
            used[k] = true;
            lp.push(pieces[k]);
            if lp.len() > pieces.len() {
                return Err(OffsetRefusal::Unchained);
            }
        }
        loops.push(merge_collinear(lp, tol));
    }
    Ok(loops)
}

/// Joins consecutive pieces of one carrier (split at crossings that the
/// selector removed on the other side) back into single edges.
fn merge_collinear(lp: Vec<Seg>, tol: f64) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::with_capacity(lp.len());
    for e in lp {
        let merged = match (out.last().copied(), e) {
            (Some(Seg::Line { a, b }), Seg::Line { a: b2, b: c }) => {
                let along = unit(sub(b, a));
                let next = unit(sub(c, b2));
                (cross(along, next).abs() * dist(b2, c) <= tol && dot(along, next) > 0.0)
                    .then_some(Seg::Line { a, b: c })
            }
            (
                Some(Seg::Arc { c, r, a0, sweep }),
                Seg::Arc {
                    c: c2,
                    r: r2,
                    sweep: s2,
                    ..
                },
            ) => (dist(c, c2) <= tol && (r - r2).abs() <= tol && sweep * s2 > 0.0).then_some(
                Seg::Arc {
                    c,
                    r,
                    a0,
                    sweep: sweep + s2,
                },
            ),
            _ => None,
        };
        match merged {
            Some(m) => {
                if let Some(last) = out.last_mut() {
                    *last = m;
                }
            }
            None => out.push(e),
        }
    }
    // The loop may also join across its seam.
    if out.len() > 1 {
        let first = out[0];
        let last = out[out.len() - 1];
        if let (Seg::Line { a, b }, Seg::Line { a: a2, b: b2 }) = (last, first) {
            let along = unit(sub(b, a));
            let next = unit(sub(b2, a2));
            if cross(along, next).abs() * dist(a2, b2) <= tol && dot(along, next) > 0.0 {
                out[0] = Seg::Line { a, b: b2 };
                out.pop();
            }
        }
    }
    out
}

/// Groups loops into faces: each counter-clockwise loop is an outer
/// boundary, each clockwise loop a hole of the smallest outer loop that
/// contains it.
fn faces_of(loops: Vec<Vec<Seg>>) -> Vec<Face2> {
    let (outers, holes): (Vec<_>, Vec<_>) =
        loops.into_iter().partition(|lp| signed_area2(lp) > 0.0);
    let mut faces: Vec<Face2> = outers
        .into_iter()
        .map(|outer| Face2 {
            outer,
            holes: Vec::new(),
        })
        .collect();
    for hole in holes {
        let probe = hole[0].at(0.5);
        let owner = faces
            .iter()
            .enumerate()
            .filter(|(_, f)| winding(std::slice::from_ref(&f.outer), probe) != 0)
            .min_by(|(_, f), (_, g)| signed_area2(&f.outer).total_cmp(&signed_area2(&g.outer)))
            .map(|(i, _)| i);
        if let Some(i) = owner {
            faces[i].holes.push(hole);
        }
    }
    faces
}

/// The signed distance from `p` to the region bounded by `loops`
/// (negative inside).
fn signed_distance(loops: &[Vec<Seg>], p: P2) -> f64 {
    let d = loops
        .iter()
        .flatten()
        .map(|e| e.distance(p))
        .fold(f64::INFINITY, f64::min);
    if winding(loops, p) != 0 { -d } else { d }
}

/// The offset of the region bounded by `loops` (outer first, then holes) by
/// `d` with the given join.
pub fn offset_region(loops: &[Vec<Seg>], d: f64, join: Join) -> Result<Offset2, OffsetRefusal> {
    if !d.is_finite() {
        return Err(OffsetRefusal::BadDistance);
    }
    let size = extent(loops);
    let tol = 1.0e-9 * size;
    let source = orient(loops, tol)?;
    if d == 0.0 {
        return Ok(Offset2 {
            faces: faces_of(source),
            max_residual: 0.0,
        });
    }
    match join {
        Join::Round => round_offset(&source, d, size),
        Join::Miter | Join::Bevel => joined_offset(&source, d, join, size),
    }
}

fn round_offset(source: &[Vec<Seg>], d: f64, size: f64) -> Result<Offset2, OffsetRefusal> {
    let tol = 1.0e-9 * size;
    let select = 1.0e-7 * size;
    let mut candidates: Vec<Seg> = Vec::new();
    for lp in source {
        for (i, e) in lp.iter().enumerate() {
            if let Some(m) = moved(e, d, tol) {
                candidates.push(m);
            }
            // The corner circle where the tangent turns.
            let next = &lp[(i + 1) % lp.len()];
            let turn = cross(e.tangent(1.0), next.tangent(0.0));
            if turn.abs() > 1.0e-12 || dot(e.tangent(1.0), next.tangent(0.0)) < 0.0 {
                candidates.push(Seg::Arc {
                    c: e.end(),
                    r: d.abs(),
                    a0: 0.0,
                    sweep: TAU,
                });
            }
        }
    }
    let mut kept = Vec::new();
    let mut worst = 0.0_f64;
    for piece in split_all(&candidates, tol) {
        let m = piece.at(0.5);
        let residual = (signed_distance(source, m) - d).abs();
        if residual > select {
            continue;
        }
        worst = worst.max(residual);
        // The result lies on the left of each kept piece.
        let probe = add(
            m,
            scale(
                [-piece.tangent(0.5)[1], piece.tangent(0.5)[0]],
                1.0e-5 * size,
            ),
        );
        let inside_left = signed_distance(source, probe) < d;
        kept.push(if inside_left { piece } else { piece.reversed() });
    }
    let loops = chain_pieces(kept, 1.0e-7 * size)?;
    Ok(Offset2 {
        faces: faces_of(loops),
        max_residual: worst,
    })
}

/// The raw loop of a miter or bevel offset of one source loop: the moved
/// edges, whole, with a connector at every corner where they do not meet.
/// Where they diverge, a miter runs out along both end tangents to their
/// crossing (an arc is extended along its tangent) and a bevel takes the
/// chord; where they overlap, the chord closes the loop and the overshoot
/// forms a lobe of non-positive winding that the selector drops.
fn raw_joined_loop(lp: &[Seg], d: f64, join: Join, tol: f64) -> Result<Vec<Seg>, OffsetRefusal> {
    let n = lp.len();
    let moved_edges: Vec<Seg> = lp
        .iter()
        .map(|e| moved(e, d, tol).ok_or(OffsetRefusal::InvertedArc))
        .collect::<Result<_, _>>()?;
    let mut out = Vec::with_capacity(3 * n);
    for i in 0..n {
        let (e, f) = (moved_edges[i], moved_edges[(i + 1) % n]);
        out.push(e);
        let (p, q) = (e.end(), f.start());
        if dist(p, q) <= tol {
            continue;
        }
        let (te, tf) = (e.tangent(1.0), f.tangent(0.0));
        let diverging = cross(lp[i].tangent(1.0), lp[(i + 1) % n].tangent(0.0)) * d > 0.0;
        let den = cross(te, tf);
        if join == Join::Miter && diverging && den.abs() > 1.0e-12 {
            // p + s te = q + u tf.
            let s = cross(sub(q, p), tf) / den;
            let tip = add(p, scale(te, s));
            if s > 0.0 && dist(tip, p) > tol && dist(tip, q) > tol {
                out.push(Seg::Line { a: p, b: tip });
                out.push(Seg::Line { a: tip, b: q });
                continue;
            }
        }
        out.push(Seg::Line { a: p, b: q });
    }
    Ok(out)
}

fn joined_offset(
    source: &[Vec<Seg>],
    d: f64,
    join: Join,
    size: f64,
) -> Result<Offset2, OffsetRefusal> {
    let tol = 1.0e-9 * size;
    let raw: Vec<Vec<Seg>> = source
        .iter()
        .map(|lp| raw_joined_loop(lp, d, join, tol))
        .collect::<Result<_, _>>()?;
    let candidates: Vec<Seg> = raw.iter().flatten().copied().collect();
    let step = 1.0e-6 * size;
    let mut kept = Vec::new();
    for piece in split_all(&candidates, tol) {
        let m = piece.at(0.5);
        let t = piece.tangent(0.5);
        let left = add(m, scale([-t[1], t[0]], step));
        let rightp = add(m, scale([t[1], -t[0]], step));
        let (wl, wr) = (winding(&raw, left) > 0, winding(&raw, rightp) > 0);
        match (wl, wr) {
            (true, false) => kept.push(piece),
            (false, true) => kept.push(piece.reversed()),
            _ => {}
        }
    }
    let loops = chain_pieces(kept, 1.0e-7 * size)?;
    Ok(Offset2 {
        faces: faces_of(loops),
        max_residual: 0.0,
    })
}

/// The area of a face (outer minus holes).
pub fn face_area(face: &Face2) -> f64 {
    let outer = signed_area2(&face.outer) / 2.0;
    let holes: f64 = face.holes.iter().map(|h| signed_area2(h) / 2.0).sum();
    outer + holes
}

#[cfg(test)]
mod tests {
    fn must_ok<T, E: std::fmt::Debug>(r: Result<T, E>, msg: &str) -> T {
        match r {
            Ok(v) => v,
            Err(e) => panic!("{msg}: {e:?}"),
        }
    }

    fn must_some<T>(o: Option<T>, msg: &str) -> T {
        match o {
            Some(v) => v,
            None => panic!("{msg}"),
        }
    }

    use super::*;
    use std::f64::consts::PI;

    fn rect(w: f64, h: f64) -> Vec<Seg> {
        let p = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
        (0..4)
            .map(|i| Seg::Line {
                a: p[i],
                b: p[(i + 1) % 4],
            })
            .collect()
    }

    fn total_area(o: &Offset2) -> f64 {
        o.faces.iter().map(face_area).sum()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1.0e-9 * b.abs().max(1.0)
    }

    #[test]
    fn a_rectangle_grows_round_by_the_steiner_formula() {
        // Area of the outer parallel set of a convex body: A + P d + pi d^2.
        let (w, h, d) = (4.0, 3.0, 0.5);
        let o = must_ok(offset_region(&[rect(w, h)], d, Join::Round), "offset");
        assert_eq!(o.faces.len(), 1);
        assert_eq!(o.faces[0].outer.len(), 8);
        assert!(close(
            total_area(&o),
            w * h + 2.0 * (w + h) * d + PI * d * d
        ));
    }

    #[test]
    fn a_rectangle_grows_mitered_and_beveled() {
        let (w, h, d) = (4.0, 3.0, 0.5);
        let miter = must_ok(offset_region(&[rect(w, h)], d, Join::Miter), "miter");
        assert!(close(total_area(&miter), (w + 2.0 * d) * (h + 2.0 * d)));
        let bevel = must_ok(offset_region(&[rect(w, h)], d, Join::Bevel), "bevel");
        assert!(close(
            total_area(&bevel),
            (w + 2.0 * d) * (h + 2.0 * d) - 2.0 * d * d
        ));
    }

    #[test]
    fn a_rectangle_shrinks_to_a_rectangle_and_vanishes() {
        let o = must_ok(
            offset_region(&[rect(4.0, 3.0)], -0.5, Join::Round),
            "shrink",
        );
        assert!(close(total_area(&o), 3.0 * 2.0));
        let gone = must_ok(
            offset_region(&[rect(4.0, 3.0)], -2.0, Join::Round),
            "vanish",
        );
        assert!(gone.faces.is_empty());
    }

    #[test]
    fn a_disk_offsets_to_a_disk() {
        let disk = vec![Seg::Arc {
            c: [1.0, 2.0],
            r: 2.0,
            a0: 0.0,
            sweep: TAU,
        }];
        let o = must_ok(offset_region(&[disk.clone()], 0.5, Join::Round), "grow");
        assert!(close(total_area(&o), PI * 2.5 * 2.5));
        let o = must_ok(offset_region(&[disk], -0.5, Join::Round), "shrink");
        assert!(close(total_area(&o), PI * 1.5 * 1.5));
    }

    #[test]
    fn a_hole_grows_inward_and_disappears() {
        let hole = vec![Seg::Arc {
            c: [2.0, 1.5],
            r: 0.5,
            a0: 0.0,
            sweep: TAU,
        }];
        let o = must_ok(
            offset_region(&[rect(4.0, 3.0), hole.clone()], 0.25, Join::Round),
            "grow",
        );
        // The outer grows by the Steiner formula and the hole's radius drops
        // to 0.25: 12 + 14 * 0.25 + pi 0.25^2 - pi 0.25^2.
        let expect = 12.0 + 14.0 * 0.25;
        assert!(
            close(total_area(&o), expect),
            "{} vs {expect}",
            total_area(&o)
        );
        assert_eq!(o.faces[0].holes.len(), 1);
        let o = must_ok(
            offset_region(&[rect(4.0, 3.0), hole], 0.6, Join::Round),
            "fill",
        );
        assert!(o.faces[0].holes.is_empty());
    }

    #[test]
    fn a_dumbbell_splits_at_its_neck() {
        // Two 2 x 2 squares joined by a 2 x 0.4 bar.
        let p = [
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 0.8],
            [4.0, 0.8],
            [4.0, 0.0],
            [6.0, 0.0],
            [6.0, 2.0],
            [4.0, 2.0],
            [4.0, 1.2],
            [2.0, 1.2],
            [2.0, 2.0],
            [0.0, 2.0],
        ];
        let lp: Vec<Seg> = (0..p.len())
            .map(|i| Seg::Line {
                a: p[i],
                b: p[(i + 1) % p.len()],
            })
            .collect();
        let o = must_ok(offset_region(&[lp], -0.3, Join::Round), "split");
        assert_eq!(o.faces.len(), 2);
        // Each half is the 1.4 square plus a small lens toward the old bar,
        // bounded by the reflex corners' arcs; the halves are mirror images.
        let (a, b) = (face_area(&o.faces[0]), face_area(&o.faces[1]));
        assert!(close(a, b), "{a} vs {b}");
        assert!(a > 1.96 && a < 1.96 + 0.05, "{a}");
    }

    #[test]
    fn an_inward_corner_is_rounded_concave() {
        // An L: on an inward offset the reflex corner becomes a concave arc
        // and the convex corners stay sharp.
        let p = [
            [0.0, 0.0],
            [3.0, 0.0],
            [3.0, 1.0],
            [1.0, 1.0],
            [1.0, 3.0],
            [0.0, 3.0],
        ];
        let lp: Vec<Seg> = (0..6)
            .map(|i| Seg::Line {
                a: p[i],
                b: p[(i + 1) % 6],
            })
            .collect();
        let d = 0.25;
        let o = must_ok(offset_region(&[lp], -d, Join::Round), "L");
        // Two 2.5 x 0.5 arms overlapping in a 0.5 square (2.25), plus the
        // d x d square at the reflex corner less its quarter disk.
        let expect = 2.25 + d * d - PI * d * d / 4.0;
        assert!(
            close(total_area(&o), expect),
            "{} vs {expect}",
            total_area(&o)
        );
    }

    fn d_shape(r: f64) -> Vec<Seg> {
        // A half disk: the arc over the top, then the diameter back.
        vec![
            Seg::Arc {
                c: [0.0, 0.0],
                r,
                a0: 0.0,
                sweep: PI,
            },
            Seg::Line {
                a: [-r, 0.0],
                b: [r, 0.0],
            },
        ]
    }

    #[test]
    fn curved_corners_miter_along_the_tangent_and_bevel_by_a_chord() {
        let (r, d) = (2.0, 0.5);
        let half = PI * (r + d) * (r + d) / 2.0;
        let miter = must_ok(offset_region(&[d_shape(r)], d, Join::Miter), "miter");
        assert!(
            close(total_area(&miter), half + 2.0 * (r + d) * d),
            "{}",
            total_area(&miter)
        );
        let bevel = must_ok(offset_region(&[d_shape(r)], d, Join::Bevel), "bevel");
        assert!(
            close(total_area(&bevel), half + 2.0 * r * d + d * d),
            "{}",
            total_area(&bevel)
        );
    }

    #[test]
    fn a_rectangle_shrinks_mitered_like_round() {
        let o = must_ok(
            offset_region(&[rect(4.0, 3.0)], -0.5, Join::Miter),
            "shrink",
        );
        assert!(close(total_area(&o), 3.0 * 2.0));
    }

    /// The offset commutes with rigid motions and scales with the region.
    #[test]
    fn offsets_follow_rigid_motions_and_scaling() {
        let (r, l) = (1.0, 3.0);
        let stadium = |m: &dyn Fn(P2) -> P2, k: f64| {
            let c0 = m([0.0, 0.0]);
            let c1 = m([l, 0.0]);
            let rot = {
                let o = m([0.0, 0.0]);
                let x = m([1.0, 0.0]);
                (x[1] - o[1]).atan2(x[0] - o[0])
            };
            vec![
                Seg::Line {
                    a: m([0.0, -r]),
                    b: m([l, -r]),
                },
                Seg::Arc {
                    c: c1,
                    r: r * k,
                    a0: rot - PI / 2.0,
                    sweep: PI,
                },
                Seg::Line {
                    a: m([l, r]),
                    b: m([0.0, r]),
                },
                Seg::Arc {
                    c: c0,
                    r: r * k,
                    a0: rot + PI / 2.0,
                    sweep: PI,
                },
            ]
        };
        let id = |p: P2| p;
        let base = must_ok(
            offset_region(&[stadium(&id, 1.0)], 0.3, Join::Round),
            "base",
        );
        let (cth, sth) = (0.7_f64.cos(), 0.7_f64.sin());
        let rigid = move |p: P2| [cth * p[0] - sth * p[1] + 5.0, sth * p[0] + cth * p[1] - 2.0];
        let moved = must_ok(
            offset_region(&[stadium(&rigid, 1.0)], 0.3, Join::Round),
            "rigid",
        );
        assert!(close(total_area(&moved), total_area(&base)));
        assert_eq!(moved.faces[0].outer.len(), base.faces[0].outer.len());
        let k = 7.5;
        let grown = move |p: P2| [k * p[0], k * p[1]];
        let scaled = must_ok(
            offset_region(&[stadium(&grown, k)], 0.3 * k, Join::Round),
            "scaled",
        );
        assert!(close(total_area(&scaled), k * k * total_area(&base)));
    }

    #[test]
    fn a_rounded_slot_offsets_exactly() {
        // A stadium: two lines and two half circles; its round offset is a
        // stadium of radius r + d.
        let (l, r, d) = (3.0, 1.0, 0.4);
        let lp = vec![
            Seg::Line {
                a: [0.0, -r],
                b: [l, -r],
            },
            Seg::Arc {
                c: [l, 0.0],
                r,
                a0: -PI / 2.0,
                sweep: PI,
            },
            Seg::Line {
                a: [l, r],
                b: [0.0, r],
            },
            Seg::Arc {
                c: [0.0, 0.0],
                r,
                a0: PI / 2.0,
                sweep: PI,
            },
        ];
        let o = must_ok(offset_region(&[lp], d, Join::Round), "stadium");
        let rr = r + d;
        assert!(close(total_area(&o), 2.0 * rr * l + PI * rr * rr));
    }

    #[test]
    fn m6_track_a2_curvature_singularities_prop24_trimming_and_biarc_fit() {
        // 1. Even-multiplicity curvature singularity: parabola y = 0.5 * x^2 over x in [-1, 1].
        //    Exact quadratic Bezier: P0=(-1, 0.5), P1=(0, -0.5), P2=(1, 0.5).
        //    At x = 0 (t = 0.5), curvature kappa = +1.0 (maximum!).
        //    For d = -1.0, 1 + d*kappa(t) = 1 - (1 + x^2)^(-3/2) >= 0 with an
        //    EVEN-MULTIPLICITY ZERO at t = 0.5 (touches 0 without crossing!).
        let parab = must_some(
            Spline2::from_points(
                2,
                vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                &[[-1.0, 0.5], [0.0, -0.5], [1.0, 0.5]],
            ),
            "parabola",
        );
        let roots_even = isolate_curvature_singularities(&parab, -1.0, 64);
        assert!(
            roots_even.iter().any(|&t| (t - 0.5).abs() < 1.0e-4),
            "must isolate even-multiplicity curvature root at t = 0.5, got {roots_even:?}"
        );

        // For d = -2.0, 1 + d*kappa < 0 near t = 0.5 -> Theorem 2.1 MUST reject the inverted middle branch!
        let intervals = surviving_regular_intervals(&parab, -2.0, 64);
        assert_eq!(
            intervals.len(),
            2,
            "inverted middle branch must be pruned into two outer regular branches: {intervals:?}"
        );
        assert!(intervals[0][1] < 0.5 && intervals[1][0] > 0.5);

        // 2. Proposition 2.4 source-domain trimming + bounded-error G1 biarc realization:
        //    Offset parabola outward (d = +0.3, right normal points -Y for left->right curve -> use -0.3 for +Y).
        //    Place a competing line segment above the middle of the parabola at y = 0.25
        //    so Prop 2.4 discards the middle candidate spans BEFORE fitting!
        let competing = [Seg::Line {
            a: [-0.4, 0.25],
            b: [0.4, 0.25],
        }];
        let trimmed = offset_spline_to_biarcs(&parab, -0.3, &competing, 1.0e-4, 6);
        assert!(
            trimmed.spans_discarded > 0,
            "Prop 2.4 must discard competing-occluded spans before fitting: {trimmed:?}"
        );

        // Unobstructed offset of the parabola: biarc realization achieves e0 <= 1e-4!
        let full = offset_spline_to_biarcs(&parab, 0.3, &[], 1.0e-4, 8);
        assert!(!full.segments.is_empty());
        assert!(
            full.e0_measured <= 1.0e-4,
            "biarc fit must meet e0 <= 1e-4, got {}",
            full.e0_measured
        );
        assert!(
            full.e1_measured <= 1.0e-2,
            "biarc G1 tangent error must be tight, got {}",
            full.e1_measured
        );
    }
}

// ============================================================================
// M6 (Track A Phase 2): 2-D Spline Offset Source-Domain Trimming & G1 Biarcs
// ============================================================================

/// Clamped rational 2-D B-spline curve `C(t) = (X(t), Y(t)) / W(t)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Spline2 {
    /// Polynomial degree `p >= 1`.
    pub degree: usize,
    /// Clamped non-decreasing knot vector (`len == ctrl.len() + degree + 1`).
    pub knots: Vec<f64>,
    /// Homogeneous control points `[wx, wy, w]`.
    pub ctrl: Vec<[f64; 3]>,
}

/// 2-D spline differential jet `(C, C', C'', T, n_right, kappa)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spline2Jet {
    /// Point `C(t)`.
    pub point: P2,
    /// First derivative `C'(t)`.
    pub d1: P2,
    /// Second derivative `C''(t)`.
    pub d2: P2,
    /// Unit tangent `T(t)`.
    pub tangent: P2,
    /// Unit right normal `n(t) = (T_y, -T_x)` (outward for CCW loops).
    pub right_normal: P2,
    /// Signed curvature `κ(t) = (C'_x C''_y - C'_y C''_x) / ‖C'‖³` (`dT/ds = -κ n`).
    pub kappa: f64,
}

impl Spline2 {
    /// Constructs a validated non-rational 2-D B-spline curve (`w = 1`).
    pub fn from_points(degree: usize, knots: Vec<f64>, points: &[P2]) -> Option<Self> {
        let ctrl = points.iter().map(|p| [p[0], p[1], 1.0]).collect();
        Self::new(degree, knots, ctrl)
    }

    /// Constructs a validated rational 2-D B-spline curve.
    pub fn new(degree: usize, knots: Vec<f64>, ctrl: Vec<[f64; 3]>) -> Option<Self> {
        if degree == 0 || ctrl.len() < degree + 1 || knots.len() != ctrl.len() + degree + 1 {
            return None;
        }
        Some(Self {
            degree,
            knots,
            ctrl,
        })
    }

    /// Parameter domain `[t0, t1]`.
    pub fn domain(&self) -> [f64; 2] {
        [self.knots[self.degree], self.knots[self.ctrl.len()]]
    }

    /// Evaluates exact 0/1/2 derivatives and curvature at parameter `t`.
    pub fn eval_jet(&self, t: f64) -> Option<Spline2Jet> {
        let n = self.ctrl.len();
        let p = self.degree;
        let (b0, b1, b2) = bspline2_derivs2(&self.knots, p, n, t);
        let mut h = [0.0_f64; 3];
        let mut h1 = [0.0_f64; 3];
        let mut h2 = [0.0_f64; 3];
        for i in 0..n {
            let c = self.ctrl[i];
            for k in 0..3 {
                h[k] += b0[i] * c[k];
                h1[k] += b1[i] * c[k];
                h2[k] += b2[i] * c[k];
            }
        }
        let w = h[2];
        if !(w.abs() > 1.0e-15 && w.is_finite()) {
            return None;
        }
        let inv = 1.0 / w;
        let pt = [h[0] * inv, h[1] * inv];
        let d1 = [(h1[0] - h1[2] * pt[0]) * inv, (h1[1] - h1[2] * pt[1]) * inv];
        let d2 = [
            (h2[0] - 2.0 * h1[2] * d1[0] - h2[2] * pt[0]) * inv,
            (h2[1] - 2.0 * h1[2] * d1[1] - h2[2] * pt[1]) * inv,
        ];
        let speed = norm(d1);
        if !(speed > 1.0e-14 && speed.is_finite()) {
            return None;
        }
        let tangent = scale(d1, 1.0 / speed);
        let right_normal = right(tangent);
        let kappa = cross(d1, d2) / (speed * speed * speed);
        Some(Spline2Jet {
            point: pt,
            d1,
            d2,
            tangent,
            right_normal,
            kappa,
        })
    }

    /// Evaluates the intended Euclidean offset point `C(t) + d * n(t)`.
    pub fn offset_point(&self, t: f64, d: f64) -> Option<P2> {
        let j = self.eval_jet(t)?;
        Some(add(j.point, scale(j.right_normal, d)))
    }
}

/// Isolates zeros of `f(t) = 1 + d * κ(t)` on `curve.domain()`, handling BOTH
/// simple sign-changing roots AND even-multiplicity tangent roots (where `f`
/// touches zero at a local extremum `f' = 0` without changing sign).
pub fn isolate_curvature_singularities(curve: &Spline2, d: f64, samples: usize) -> Vec<f64> {
    let [t0, t1] = curve.domain();
    let n = samples.max(16);
    let dt = (t1 - t0) / (n as f64);
    let f = |t: f64| -> Option<f64> { curve.eval_jet(t).map(|j| 1.0 + d * j.kappa) };
    let df = |t: f64| -> Option<f64> {
        let h = (1.0e-6 * (t1 - t0)).max(1.0e-9);
        let ta = (t - h).max(t0);
        let tb = (t + h).min(t1);
        if tb <= ta {
            return None;
        }
        Some((f(tb)? - f(ta)?) / (tb - ta))
    };

    let mut roots: Vec<f64> = Vec::new();
    let mut push_root = |r: f64| {
        if !roots
            .iter()
            .any(|&prev| (prev - r).abs() <= 1.0e-6 * (t1 - t0))
        {
            roots.push(r);
        }
    };

    let mut prev_t = t0;
    let mut prev_f = f(t0);
    let mut prev_df = df(t0);
    for i in 1..=n {
        let cur_t = if i == n { t1 } else { t0 + (i as f64) * dt };
        let cur_f = f(cur_t);
        let cur_df = df(cur_t);
        if let (Some(fa), Some(fb)) = (prev_f, cur_f) {
            if fa.abs() <= 1.0e-11 {
                push_root(prev_t);
            }
            if fb.abs() <= 1.0e-11 {
                push_root(cur_t);
            }
            if fa * fb < 0.0 {
                // Simple odd-multiplicity root by bisection.
                let (mut a, mut b, mut va) = (prev_t, cur_t, fa);
                for _ in 0..48 {
                    let m = 0.5 * (a + b);
                    let Some(vm) = f(m) else { break };
                    if va * vm <= 0.0 {
                        b = m;
                    } else {
                        a = m;
                        va = vm;
                    }
                }
                push_root(0.5 * (a + b));
            } else if let (Some(dfa), Some(dfb)) = (prev_df, cur_df) {
                // Even-multiplicity tangent root check: f' changes sign inside [prev_t, cur_t]!
                if dfa * dfb <= 0.0 {
                    let (mut a, mut b, mut va) = (prev_t, cur_t, dfa);
                    for _ in 0..40 {
                        let m = 0.5 * (a + b);
                        let Some(vm) = df(m) else { break };
                        if va * vm <= 0.0 {
                            b = m;
                        } else {
                            a = m;
                            va = vm;
                        }
                    }
                    let tm = 0.5 * (a + b);
                    if let Some(fm) = f(tm) {
                        if fm.abs() <= 1.0e-6 {
                            push_root(tm);
                        }
                    }
                }
            }
        }
        prev_t = cur_t;
        prev_f = cur_f;
        prev_df = cur_df;
    }
    roots.sort_by(|a, b| a.total_cmp(b));
    roots
}

/// Theorem 2.1: Splits `curve.domain()` at all curvature singularities and
/// discards every inverted branch where `1 + d * κ(t) < 0` (Euclidean offsets).
pub fn surviving_regular_intervals(curve: &Spline2, d: f64, samples: usize) -> Vec<[f64; 2]> {
    let [t0, t1] = curve.domain();
    let mut cuts = vec![t0];
    for r in isolate_curvature_singularities(curve, d, samples) {
        if r > t0 + 1.0e-9 && r < t1 - 1.0e-9 {
            cuts.push(r);
        }
    }
    cuts.push(t1);
    let mut out = Vec::new();
    for w in cuts.windows(2) {
        let mid = 0.5 * (w[0] + w[1]);
        if let Some(j) = curve.eval_jet(mid) {
            if 1.0 + d * j.kappa > 1.0e-9 {
                out.push([w[0], w[1]]);
            }
        }
    }
    out
}

/// Realized 2-D spline offset output with recorded `(e0, e1)` error bounds and
/// source-domain trimming counts (M6 Track A Phase 2).
#[derive(Clone, Debug)]
pub struct SplineBiarcOffset {
    /// Realized exact `Seg::Line` / `Seg::Arc` pieces (`G¹` biarcs).
    pub segments: Vec<Seg>,
    /// Measured positional error `e0 = max ‖C̃_d - (C + d n)‖`.
    pub e0_measured: f64,
    /// Measured unit-tangent error `e1 = max ‖T̃ - T‖`.
    pub e1_measured: f64,
    /// Source-domain candidate spans attempted.
    pub spans_attempted: usize,
    /// Spans discarded before fitting via Theorem 2.1 or Proposition 2.4.
    pub spans_discarded: usize,
    /// Spans surviving into realized `G¹` biarcs.
    pub spans_surviving: usize,
}

/// Offsets a 2-D spline curve using Theorem 2.1 inverted-branch rejection,
/// Proposition 2.4 source-domain trimming (`D(s, q) = ‖C(s) - Q(q)‖² + 2d n(s)·(C(s) - Q(q)) < 0`)
/// against `competing`, and adaptive bounded-error `G¹` biarc realization.
pub fn offset_spline_to_biarcs(
    curve: &Spline2,
    d: f64,
    competing: &[Seg],
    tol: f64,
    max_depth: usize,
) -> SplineBiarcOffset {
    let regular = surviving_regular_intervals(curve, d, 64);
    let mut segments = Vec::new();
    let mut e0 = 0.0_f64;
    let mut e1 = 0.0_f64;
    let mut attempted = 0usize;
    let mut discarded = 0usize;
    let mut surviving = 0usize;

    // Subdivide each regular interval into initial Prop 2.4 trimming spans,
    // discard occluded spans BEFORE fitting, and fit surviving spans with G1 biarcs.
    for [a, b] in regular {
        let init_n = 8usize;
        for k in 0..init_n {
            let s0 = a + (b - a) * (k as f64 / init_n as f64);
            let s1 = a + (b - a) * ((k + 1) as f64 / init_n as f64);
            attempted += 1;
            if span_rejected_by_prop24(curve, d, s0, s1, competing) {
                discarded += 1;
                continue;
            }
            surviving += 1;
            fit_biarc_recursive(
                curve,
                d,
                s0,
                s1,
                tol,
                0,
                max_depth,
                &mut segments,
                &mut e0,
                &mut e1,
            );
        }
    }

    SplineBiarcOffset {
        segments,
        e0_measured: e0,
        e1_measured: e1,
        spans_attempted: attempted,
        spans_discarded: discarded,
        spans_surviving: surviving,
    }
}

/// Proposition 2.4: Returns `true` when every sample of `[s0, s1]` satisfies
/// `D(s, q) = ‖x(s) - Q(q)‖² - d² < 0` against some competing segment `Q`
/// (with conservative cell-radius margin so partially-surviving spans are kept).
fn span_rejected_by_prop24(curve: &Spline2, d: f64, s0: f64, s1: f64, competing: &[Seg]) -> bool {
    if competing.is_empty() {
        return false;
    }
    let (Some(p0), Some(pm), Some(p1)) = (
        curve.offset_point(s0, d),
        curve.offset_point(0.5 * (s0 + s1), d),
        curve.offset_point(s1, d),
    ) else {
        return false;
    };
    let cell_rad = dist(pm, p0).max(dist(pm, p1)) * 1.15;
    let d_abs = d.abs();
    if cell_rad >= d_abs {
        return false;
    }
    // 1-Lipschitz cell exclusion: if dist(pm, Q) + cell_rad < |d|, entire span is occluded!
    for seg in competing {
        if dist_point_seg(pm, *seg) + cell_rad < d_abs - 1.0e-9 {
            return true;
        }
    }
    false
}

fn dist_point_seg(p: P2, seg: Seg) -> f64 {
    match seg {
        Seg::Line { a, b } => {
            let ab = sub(b, a);
            let l2 = dot(ab, ab);
            let t = if l2 > 0.0 {
                (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            dist(p, add(a, scale(ab, t)))
        }
        Seg::Arc { c, r, a0, sweep } => {
            let v = sub(p, c);
            let ang = v[1].atan2(v[0]);
            let rel = if sweep >= 0.0 {
                (ang - a0).rem_euclid(TAU)
            } else {
                (a0 - ang).rem_euclid(TAU)
            };
            if rel <= sweep.abs() {
                (norm(v) - r).abs()
            } else {
                dist(p, seg.start()).min(dist(p, seg.end()))
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fit_biarc_recursive(
    curve: &Spline2,
    d: f64,
    s0: f64,
    s1: f64,
    tol: f64,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<Seg>,
    e0_max: &mut f64,
    e1_max: &mut f64,
) {
    let (Some(j0), Some(j1)) = (curve.eval_jet(s0), curve.eval_jet(s1)) else {
        return;
    };
    let p0 = add(j0.point, scale(j0.right_normal, d));
    let p1 = add(j1.point, scale(j1.right_normal, d));
    let t0 = j0.tangent;
    let t1 = j1.tangent;
    let biarc = construct_g1_biarc(p0, t0, p1, t1);

    // Measure (e0, e1) at 5 interior sample points along [s0, s1].
    let mut local_e0 = 0.0_f64;
    let mut local_e1 = 0.0_f64;
    for k in 1..=5 {
        let s = s0 + (s1 - s0) * (k as f64 / 6.0);
        let Some(jk) = curve.eval_jet(s) else {
            continue;
        };
        let pk = add(jk.point, scale(jk.right_normal, d));
        let mut best_d = f64::INFINITY;
        let mut best_t = jk.tangent;
        for &seg in &biarc {
            let d_seg = dist_point_seg(pk, seg);
            if d_seg < best_d {
                best_d = d_seg;
                best_t = closest_seg_tangent(pk, seg);
            }
        }
        local_e0 = local_e0.max(best_d);
        local_e1 = local_e1.max(norm(sub(best_t, jk.tangent)));
    }
    if local_e0 <= tol || depth >= max_depth {
        *e0_max = (*e0_max).max(local_e0);
        *e1_max = (*e1_max).max(local_e1);
        out.extend(biarc);
    } else {
        let sm = 0.5 * (s0 + s1);
        fit_biarc_recursive(
            curve,
            d,
            s0,
            sm,
            tol,
            depth + 1,
            max_depth,
            out,
            e0_max,
            e1_max,
        );
        fit_biarc_recursive(
            curve,
            d,
            sm,
            s1,
            tol,
            depth + 1,
            max_depth,
            out,
            e0_max,
            e1_max,
        );
    }
}

/// Exact equal-chord `G¹` biarc interpolating `(p0, t0)` to `(p1, t1)`
/// (falls back to single arc or line segment when collinear/circular).
fn construct_g1_biarc(p0: P2, t0: P2, p1: P2, t1: P2) -> Vec<Seg> {
    let v = sub(p1, p0);
    let v_len = norm(v);
    if v_len <= 1.0e-12 {
        return Vec::new();
    }
    let t_sum = add(t0, t1);
    let denom = 2.0 * (1.0 - dot(t0, t1));
    let v_dot_tsum = dot(v, t_sum);
    let v_sq = v_len * v_len;

    // Nearly straight: emit one exact line segment.
    if denom.abs() <= 1.0e-12 && cross(v, t0).abs() <= 1.0e-9 * v_len {
        return vec![Seg::Line { a: p0, b: p1 }];
    }

    // Equal-chord biarc parameter d_biarc > 0 solving
    // d^2 * 2(1 - t0·t1) + 2 d (v · (t0 + t1)) - v^2 = 0 (Wait: standard sign:
    // J = (p0 + d t0 + p1 - d t1) / 2 -> |p0 + d t0 - (p1 - d t1)|^2 = 4 d^2 =>
    // |v - d(t0 + t1)|^2 = 4 d^2 => v^2 - 2 d v·(t0+t1) + d^2 (2 + 2 t0·t1 - 4) = 0
    // => (2 - 2 t0·t1) d^2 + 2 (v·(t0+t1)) d - v^2 = 0 !).
    let d_biarc = if denom.abs() <= 1.0e-12 {
        if v_dot_tsum.abs() > 1.0e-12 {
            v_sq / (2.0 * v_dot_tsum)
        } else {
            return vec![Seg::Line { a: p0, b: p1 }];
        }
    } else {
        let disc = (v_dot_tsum * v_dot_tsum + denom * v_sq).max(0.0).sqrt();
        (-v_dot_tsum + disc) / denom
    };
    if !d_biarc.is_finite() || d_biarc <= 1.0e-12 {
        return vec![Seg::Line { a: p0, b: p1 }];
    }
    let q0 = add(p0, scale(t0, d_biarc));
    let q1 = sub(p1, scale(t1, d_biarc));
    let j = scale(add(q0, q1), 0.5);
    let mut segs = Vec::with_capacity(2);
    segs.push(arc_from_endpoints_and_tangent(p0, t0, j));
    segs.push(arc_from_endpoints_and_tangent(j, unit(sub(q1, q0)), p1));
    segs
}

fn arc_from_endpoints_and_tangent(p0: P2, t0: P2, p1: P2) -> Seg {
    let chord = sub(p1, p0);
    let len = norm(chord);
    if len <= 1.0e-12 {
        return Seg::Line { a: p0, b: p1 };
    }
    let c_cross = cross(t0, chord);
    if c_cross.abs() <= 1.0e-9 * len {
        return Seg::Line { a: p0, b: p1 };
    }
    // Normal pointing toward center: n_left = (-t0_y, t0_x), center = p0 + r_signed * n_left.
    let n_left = [-t0[1], t0[0]];
    let r_signed = (len * len) / (2.0 * c_cross);
    let center = add(p0, scale(n_left, r_signed));
    let r = r_signed.abs();
    let a0 = (p0[1] - center[1]).atan2(p0[0] - center[0]);
    let a1 = (p1[1] - center[1]).atan2(p1[0] - center[0]);
    let sweep = if r_signed > 0.0 {
        (a1 - a0).rem_euclid(TAU)
    } else {
        -((a0 - a1).rem_euclid(TAU))
    };
    Seg::Arc {
        c: center,
        r,
        a0,
        sweep,
    }
}

fn closest_seg_tangent(p: P2, seg: Seg) -> P2 {
    match seg {
        Seg::Line { a, b } => unit(sub(b, a)),
        Seg::Arc { c, sweep, .. } => {
            let rad = unit(sub(p, c));
            if sweep >= 0.0 {
                [-rad[1], rad[0]]
            } else {
                [rad[1], -rad[0]]
            }
        }
    }
}

fn bspline2_derivs2(
    knots: &[f64],
    p: usize,
    count: usize,
    t: f64,
) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut val = vec![0.0; count];
    let mut d1 = vec![0.0; count];
    let mut d2 = vec![0.0; count];
    let tc = t.clamp(knots[p], knots[count]);
    let mut span = p;
    while span + 1 < count && knots[span + 1] <= tc {
        span += 1;
    }
    let m = p + 1;
    let mut ndu = vec![vec![0.0_f64; m]; m];
    ndu[0][0] = 1.0;
    let mut left = vec![0.0_f64; m];
    let mut right_k = vec![0.0_f64; m];
    for j in 1..=p {
        left[j] = tc - knots[span + 1 - j];
        right_k[j] = knots[span + j] - tc;
        let mut saved = 0.0;
        for r in 0..j {
            ndu[j][r] = right_k[r + 1] + left[j - r];
            let temp = if ndu[j][r] != 0.0 {
                ndu[r][j - 1] / ndu[j][r]
            } else {
                0.0
            };
            ndu[r][j] = saved + right_k[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        ndu[j][j] = saved;
    }
    let max_k = 2.min(p);
    let mut ders = vec![vec![0.0_f64; m]; 3];
    for j in 0..=p {
        ders[0][j] = ndu[j][p];
    }
    let mut a = [vec![0.0_f64; m], vec![0.0_f64; m]];
    for r in 0..=p {
        let mut s1 = 0usize;
        let mut s2 = 1usize;
        a[0][0] = 1.0;
        for k in 1..=max_k {
            let mut d = 0.0;
            let rk = r as isize - k as isize;
            let pk = (p - k) as isize;
            if r >= k {
                let denom = ndu[(pk + 1) as usize][rk as usize];
                a[s2][0] = if denom != 0.0 { a[s1][0] / denom } else { 0.0 };
                d = a[s2][0] * ndu[rk as usize][pk as usize];
            }
            let j1 = if rk >= -1 { 1usize } else { (-rk) as usize };
            let j2 = if (r as isize - 1) <= pk { k - 1 } else { p - r };
            for j in j1..=j2 {
                let denom = ndu[(pk + 1) as usize][(rk + j as isize) as usize];
                a[s2][j] = if denom != 0.0 {
                    (a[s1][j] - a[s1][j - 1]) / denom
                } else {
                    0.0
                };
                d += a[s2][j] * ndu[(rk + j as isize) as usize][pk as usize];
            }
            if (r as isize) <= pk {
                let denom = ndu[(pk + 1) as usize][r];
                a[s2][k] = if denom != 0.0 {
                    -a[s1][k - 1] / denom
                } else {
                    0.0
                };
                d += a[s2][k] * ndu[r][pk as usize];
            }
            ders[k][r] = d;
            std::mem::swap(&mut s1, &mut s2);
        }
    }
    let mut r_fac = p as f64;
    for k in 1..=max_k {
        for j in 0..=p {
            ders[k][j] *= r_fac;
        }
        r_fac *= (p - k) as f64;
    }
    for j in 0..=p {
        let idx = span - p + j;
        val[idx] = ders[0][j];
        d1[idx] = ders[1][j];
        d2[idx] = ders[2][j];
    }
    (val, d1, d2)
}
