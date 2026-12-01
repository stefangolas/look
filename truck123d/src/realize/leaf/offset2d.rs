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
        let o = offset_region(&[rect(w, h)], d, Join::Round).expect("offset");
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
        let miter = offset_region(&[rect(w, h)], d, Join::Miter).expect("miter");
        assert!(close(total_area(&miter), (w + 2.0 * d) * (h + 2.0 * d)));
        let bevel = offset_region(&[rect(w, h)], d, Join::Bevel).expect("bevel");
        assert!(close(
            total_area(&bevel),
            (w + 2.0 * d) * (h + 2.0 * d) - 2.0 * d * d
        ));
    }

    #[test]
    fn a_rectangle_shrinks_to_a_rectangle_and_vanishes() {
        let o = offset_region(&[rect(4.0, 3.0)], -0.5, Join::Round).expect("shrink");
        assert!(close(total_area(&o), 3.0 * 2.0));
        let gone = offset_region(&[rect(4.0, 3.0)], -2.0, Join::Round).expect("vanish");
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
        let o = offset_region(&[disk.clone()], 0.5, Join::Round).expect("grow");
        assert!(close(total_area(&o), PI * 2.5 * 2.5));
        let o = offset_region(&[disk], -0.5, Join::Round).expect("shrink");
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
        let o = offset_region(&[rect(4.0, 3.0), hole.clone()], 0.25, Join::Round).expect("grow");
        // The outer grows by the Steiner formula and the hole's radius drops
        // to 0.25: 12 + 14 * 0.25 + pi 0.25^2 - pi 0.25^2.
        let expect = 12.0 + 14.0 * 0.25;
        assert!(
            close(total_area(&o), expect),
            "{} vs {expect}",
            total_area(&o)
        );
        assert_eq!(o.faces[0].holes.len(), 1);
        let o = offset_region(&[rect(4.0, 3.0), hole], 0.6, Join::Round).expect("fill");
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
        let o = offset_region(&[lp], -0.3, Join::Round).expect("split");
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
        let o = offset_region(&[lp], -d, Join::Round).expect("L");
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
        let miter = offset_region(&[d_shape(r)], d, Join::Miter).expect("miter");
        assert!(
            close(total_area(&miter), half + 2.0 * (r + d) * d),
            "{}",
            total_area(&miter)
        );
        let bevel = offset_region(&[d_shape(r)], d, Join::Bevel).expect("bevel");
        assert!(
            close(total_area(&bevel), half + 2.0 * r * d + d * d),
            "{}",
            total_area(&bevel)
        );
    }

    #[test]
    fn a_rectangle_shrinks_mitered_like_round() {
        let o = offset_region(&[rect(4.0, 3.0)], -0.5, Join::Miter).expect("shrink");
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
        let base = offset_region(&[stadium(&id, 1.0)], 0.3, Join::Round).expect("base");
        let (cth, sth) = (0.7_f64.cos(), 0.7_f64.sin());
        let rigid = move |p: P2| [cth * p[0] - sth * p[1] + 5.0, sth * p[0] + cth * p[1] - 2.0];
        let moved = offset_region(&[stadium(&rigid, 1.0)], 0.3, Join::Round).expect("rigid");
        assert!(close(total_area(&moved), total_area(&base)));
        assert_eq!(moved.faces[0].outer.len(), base.faces[0].outer.len());
        let k = 7.5;
        let grown = move |p: P2| [k * p[0], k * p[1]];
        let scaled = offset_region(&[stadium(&grown, k)], 0.3 * k, Join::Round).expect("scaled");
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
        let o = offset_region(&[lp], d, Join::Round).expect("stadium");
        let rr = r + d;
        assert!(close(total_area(&o), 2.0 * rr * l + PI * rr * rr));
    }
}
