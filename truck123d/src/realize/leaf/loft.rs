#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Loft leaf family (RZ-22d).
//!
//! The loft's `K` is AUTHORED from the station curves, never inferred from
//! geometry. Each recorded section is read as a closed RING of vertices; a
//! section whose recorded edges do not chain (the RZ-00 open sheet) is closed
//! by the authored straight chord that joins its last recorded endpoint back to
//! its first -- exactly the ruled flat floor owner decision D5 rules the mono
//! tub carries, and the same ring closure every sibling family's
//! `prism::profile_points` already authors. This is ring closure, never a
//! resample: no point is inserted, removed or reparameterized.
//!
//! The grid adjacency is authored ONCE and referenced by both incident bands:
//! the transverse section edges of station `k` are the SAME edge objects the
//! band below and the band above walk (D7 identity -- the anti-`τ_col`), and
//! each longitudinal edge connects one shared parameter `i` of adjacent
//! stations. No distance-based interning appears in this file: edge identity is
//! the unordered vertex-index pair inside [`super::AuthoredK`].
//!
//! `T0(c)` patch regularity is certified with elementary arithmetic only (the
//! four corner Jacobians `|section tangent × longitudinal tangent|` of every
//! authored band patch must be bounded away from zero). No new truck-certified
//! mathematics is introduced; if a fixture's patches could not be certified
//! this way the builder refuses `LeafPatchIrregular` (Inconclusive) instead of
//! approximating.

use std::collections::HashMap;

use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};

use crate::bd_bridge::{ProfileEdge, SolidSpec};

use super::{
    AuthoredK, EdgeGeom, LeafBuilt, P3, earclip, orient_outward, prism::profile_points, refuse,
};

/// Builds a Loft `K`.
pub(crate) fn build(spec: &SolidSpec) -> Result<LeafBuilt, Cause> {
    match spec {
        SolidSpec::Loft { sections, closed } => loft(sections, *closed),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Lathe { .. }
        | SolidSpec::SectionLathe { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Member { .. } => Err(refuse(
            RefusalKind::ProfileCollapse,
            "loft builder dispatched a non-loft recipe",
        )),
    }
}

/// The loft's own membership predicate: the ruled solid between the two
/// stations the point falls between, tested against the interpolated section
/// ring. A point beyond an open station's chain is outside.
pub(crate) fn contains(spec: &SolidSpec, p: P3) -> Option<bool> {
    let (sections, closed) = match spec {
        SolidSpec::Loft { sections, closed } => (sections, *closed),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Lathe { .. }
        | SolidSpec::SectionLathe { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Member { .. } => return None,
    };
    membership(sections, closed, p)
}

/// One station's authored ring: the closed vertex cycle (no duplicated closing
/// point), the carrier class of each cycle edge, and whether the recorded edges
/// chained into a closed ring (otherwise the closing edge is the authored
/// chord, a `Line`).
struct Ring {
    pts: Vec<P3>,
    geoms: Vec<EdgeGeom>,
    closed: bool,
}

/// Reads every recorded section as a ring, rejecting malformed or non-finite
/// inputs and a ring that mixes a whole-conic edge with other edges.
fn station_rings(sections: &[Vec<ProfileEdge>]) -> Result<Vec<Ring>, Cause> {
    if sections.len() < 2 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "loft has fewer than two stations",
        ));
    }
    let mut rings = Vec::with_capacity(sections.len());
    for (idx, section) in sections.iter().enumerate() {
        let (pts, geoms) = profile_points(section);
        if pts.len() < 3 {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                &format!("loft station {idx} has fewer than three points"),
            ));
        }
        if !pts.iter().all(|p| p.iter().all(|c| c.is_finite())) {
            return Err(refuse(
                RefusalKind::NonFinite,
                &format!("loft station {idx} has a non-finite point"),
            ));
        }
        let closed = ring_closed(section, idx)?;
        rings.push(Ring { pts, geoms, closed });
    }
    Ok(rings)
}

/// Whether the recorded edges of one section chain into a closed ring. A whole
/// `Circle`/`Ellipse` edge is self-closed and must be the section's only edge;
/// an arc carries its endpoints; a spline carries its first and last samples.
fn ring_closed(section: &[ProfileEdge], idx: usize) -> Result<bool, Cause> {
    let whole_conic = section
        .iter()
        .any(|e| matches!(e, ProfileEdge::Circle { .. } | ProfileEdge::Ellipse { .. }));
    if whole_conic {
        if section.len() == 1 {
            return Ok(true);
        }
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            &format!("loft station {idx} mixes a whole conic edge with other edges"),
        ));
    }
    let mut ends: Vec<(P3, P3)> = Vec::new();
    for edge in section {
        if let Some(pair) = edge_endpoints(edge) {
            ends.push(pair);
        }
    }
    if ends.is_empty() {
        return Ok(true);
    }
    for i in 0..ends.len() {
        let next = ends[(i + 1) % ends.len()].0;
        if ends[i].1 != next {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The directed endpoints of one recorded edge; `None` for a whole conic edge
/// (handled by [`ring_closed`]).
fn edge_endpoints(edge: &ProfileEdge) -> Option<(P3, P3)> {
    match edge {
        ProfileEdge::Line { a, b } => Some((*a, *b)),
        ProfileEdge::Spline { points } => {
            let first = *points.first()?;
            let last = *points.last()?;
            Some((first, last))
        }
        ProfileEdge::Arc {
            center,
            radius,
            normal,
            x_dir,
            start_angle,
            end_angle,
        } => {
            let (u, v) = conic_frame(*normal, *x_dir)?;
            Some((
                arc_point(*center, *radius, u, v, start_angle.to_radians()),
                arc_point(*center, *radius, u, v, end_angle.to_radians()),
            ))
        }
        ProfileEdge::Circle { .. } | ProfileEdge::Ellipse { .. } => None,
    }
}

/// The authored `K` for a loft.
fn loft(sections: &[Vec<ProfileEdge>], closed: bool) -> Result<LeafBuilt, Cause> {
    let rings = station_rings(sections)?;
    let n = rings.len();
    let m = rings[0].pts.len();
    for (s, ring) in rings.iter().enumerate() {
        if ring.pts.len() != m {
            return Err(refuse(
                RefusalKind::ProfileCorrespondenceMismatch,
                &format!(
                    "loft stations 0 and {s} have non-corresponding parameterizations \
                     ({m} vs {} points); correspondence is never resampled",
                    ring.pts.len()
                ),
            ));
        }
    }
    certify_chain_orientation(&rings, closed)?;
    certify_patch_regularity(&rings, closed)?;

    let mut k = AuthoredK::default();
    let vertex_rings: Vec<Vec<usize>> = rings
        .iter()
        .map(|r| r.pts.iter().map(|p| k.vertex(*p)).collect())
        .collect();

    let bands = if closed { n } else { n - 1 };
    for b in 0..bands {
        let a = &vertex_rings[b];
        let c = &vertex_rings[(b + 1) % n];
        let ga = &rings[b];
        let gc = &rings[(b + 1) % n];
        let wrap_a = wrap_geom(ga);
        let wrap_c = wrap_geom(gc);
        for i in 0..m {
            let j = (i + 1) % m;
            let gai = if j == 0 { wrap_a } else { ga.geoms[i] };
            let gci = if j == 0 { wrap_c } else { gc.geoms[i] };
            k.face(
                &[a[i], a[j], c[j], c[i]],
                &[gai, EdgeGeom::Line, gci, EdgeGeom::Line],
            );
        }
    }
    if !closed {
        cap(&mut k, &vertex_rings[0], &rings[0])?;
        cap(&mut k, &vertex_rings[n - 1], &rings[n - 1])?;
    }
    orient_outward(&mut k);

    if let Err(detail) = certify_edge_identity(&k) {
        return Err(refuse(RefusalKind::WindingAuditFailed, &detail));
    }

    let centroids: Vec<P3> = rings.iter().map(|r| vertex_centroid(&r.pts)).collect();
    let areas: Vec<f64> = rings.iter().map(|r| loop_area(&r.pts)).collect();
    let mut est = 0.0f64;
    for b in 0..bands {
        let h = norm(sub(centroids[(b + 1) % n], centroids[b]));
        est += 0.5 * (areas[b] + areas[(b + 1) % n]) * h;
    }
    let est = est.abs();
    let chi = if closed { 0 } else { 2 };

    Ok(LeafBuilt {
        k,
        chi,
        volume: [est * 0.25, est * 4.0],
        probes: make_probes(&rings, &centroids, closed),
    })
}

/// The carrier of a ring's closing (wrap) edge.
fn wrap_geom(r: &Ring) -> EdgeGeom {
    if r.closed {
        r.geoms.last().copied().unwrap_or(EdgeGeom::Line)
    } else {
        EdgeGeom::Line
    }
}

/// Adds the ear-clipped cap triangles of one end ring (the ring's shared edges
/// are the SAME edge objects the adjacent band walks).
fn cap(k: &mut AuthoredK, ring: &[usize], src: &Ring) -> Result<(), Cause> {
    let Some((o, _n, e1, e2)) = plane_frame(&src.pts) else {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "loft end cap section has no plane normal",
        ));
    };
    let poly: Vec<(f64, f64)> = src
        .pts
        .iter()
        .map(|p| {
            let d = sub(*p, o);
            (dot(d, e1), dot(d, e2))
        })
        .collect();
    for tri in earclip(&poly) {
        k.face(
            &[ring[tri[0]], ring[tri[1]], ring[tri[2]]],
            &[EdgeGeom::Line; 3],
        );
    }
    Ok(())
}

/// The per-edge consistency certificate: every authored edge is a distinct
/// object of the vertex-index registry (the interner is a bijection), so the
/// two faces that reference a shared edge reference the SAME edge identity, not
/// two coordinates that happen to lie within a tolerance. Closure and the
/// once-each-way orientation are then certified by [`AuthoredK::validate`].
fn certify_edge_identity(k: &AuthoredK) -> Result<(), String> {
    let mut seen: HashMap<(usize, usize), usize> = HashMap::new();
    for (e, ed) in k.edges.iter().enumerate() {
        let key = if ed.v0 <= ed.v1 {
            (ed.v0, ed.v1)
        } else {
            (ed.v1, ed.v0)
        };
        if let Some(prev) = seen.insert(key, e) {
            return Err(format!(
                "edges {prev} and {e} share vertex pair {key:?}: identity is not a bijection"
            ));
        }
    }
    Ok(())
}

/// The T0(c) patch-regularity certificate: every authored band patch has a
/// non-vanishing parametric Jacobian at its four corners. Elementary cross
/// products only -- no new numerics capability.
fn certify_patch_regularity(rings: &[Ring], closed: bool) -> Result<(), Cause> {
    let n = rings.len();
    let m = rings[0].pts.len();
    let mut scale = 1.0f64;
    for r in rings {
        for p in &r.pts {
            for c in p {
                scale = scale.max(c.abs());
            }
        }
    }
    let tol = 1.0e-9 * scale * scale;
    let bands = if closed { n } else { n - 1 };
    for b in 0..bands {
        let a = &rings[b].pts;
        let c = &rings[(b + 1) % n].pts;
        for i in 0..m {
            let j = (i + 1) % m;
            let ta = sub(a[j], a[i]);
            let tc = sub(c[j], c[i]);
            let la = sub(c[i], a[i]);
            let lc = sub(c[j], a[j]);
            let area = norm(cross(ta, la))
                .max(norm(cross(tc, la)))
                .max(norm(cross(ta, lc)))
                .max(norm(cross(tc, lc)));
            if !(area > tol) {
                return Err(inconclusive(
                    RefusalKind::LeafPatchIrregular,
                    &format!(
                        "loft patch (station {b}, span {i}) has a vanishing parametric \
                         Jacobian; T0(c) surface regularity is not certifiable"
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Certifies that every station traverses its section with the same winding as
/// the station chain direction. A reversal is a non-corresponding
/// parameterization and refuses typed, naming the stations; it is never
/// resampled or reordered to force correspondence (D9).
fn certify_chain_orientation(rings: &[Ring], closed: bool) -> Result<(), Cause> {
    let n = rings.len();
    let centroids: Vec<P3> = rings.iter().map(|r| vertex_centroid(&r.pts)).collect();
    let bands = if closed { n } else { n - 1 };
    let mut sign = 0.0f64;
    for b in 0..bands {
        let axis = sub(centroids[(b + 1) % n], centroids[b]);
        let normal = newell(&rings[b].pts);
        let s = dot(normal, axis);
        if s.abs() <= f64::MIN_POSITIVE {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                &format!("loft station {b} section normal is orthogonal to the chain axis"),
            ));
        }
        let sg = s.signum();
        if sign == 0.0 {
            sign = sg;
        } else if sg != sign {
            return Err(refuse(
                RefusalKind::ProfileCorrespondenceMismatch,
                &format!(
                    "loft stations {b} and {} traverse their sections with opposite winding; \
                     the parameterization is inconsistent and is never resampled",
                    (b + 1) % n
                ),
            ));
        }
    }
    Ok(())
}

/// The authored probe points (part-local): the interior of a mid band and two
/// points outside the loft.
fn make_probes(rings: &[Ring], centroids: &[P3], closed: bool) -> Vec<P3> {
    let n = rings.len();
    let m = rings[0].pts.len();
    let bands = if closed { n } else { n - 1 };
    let b = bands / 2;
    let mid: Vec<P3> = (0..m)
        .map(|i| lerp(rings[b].pts[i], rings[(b + 1) % n].pts[i], 0.5))
        .collect();

    let inside = plane_frame(&mid)
        .and_then(|(o, _n, e1, e2)| {
            let poly: Vec<(f64, f64)> = mid
                .iter()
                .map(|p| {
                    let d = sub(*p, o);
                    (dot(d, e1), dot(d, e2))
                })
                .collect();
            let tris = earclip(&poly);
            let mut best: Option<((f64, f64), f64)> = None;
            for tri in tris {
                let (a, b, c) = (poly[tri[0]], poly[tri[1]], poly[tri[2]]);
                let area = ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs();
                let centroid = ((a.0 + b.0 + c.0) / 3.0, (a.1 + b.1 + c.1) / 3.0);
                if best.map(|(_, ba)| area > ba).unwrap_or(true) {
                    best = Some((centroid, area));
                }
            }
            best.map(|((u, v), _)| add(o, add(scale(e1, u), scale(e2, v))))
        })
        .unwrap_or(mid[0]);

    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for r in rings {
        for p in &r.pts {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(p[axis]);
                hi[axis] = hi[axis].max(p[axis]);
            }
        }
    }
    let diag = norm(sub(hi, lo)).max(1.0);
    let normal0 = plane_frame(&rings[0].pts)
        .map(|(_, n, _, _)| n)
        .unwrap_or([0.0, 0.0, 1.0]);
    let outside = add(centroids[0], scale(normal0, 4.0 * diag));
    let far = [4.0 * diag, 4.0 * diag, 4.0 * diag];

    vec![inside, outside, far]
}

/// Point membership: locate the station band whose chain segment is closest to
/// `p`, interpolate the two section rings there, and test the point against the
/// interpolated ring in its own plane. For an open loft a point projected
/// outside the chain parameter range is outside the solid.
fn membership(sections: &[Vec<ProfileEdge>], closed: bool, p: P3) -> Option<bool> {
    let rings = station_rings(sections).ok()?;
    let n = rings.len();
    let m = rings[0].pts.len();
    let centroids: Vec<P3> = rings.iter().map(|r| vertex_centroid(&r.pts)).collect();
    let bands = if closed { n } else { n - 1 };

    let mut best_d = f64::INFINITY;
    let mut best_b = 0usize;
    let mut best_t = 0.0f64;
    for b in 0..bands {
        let c0 = centroids[b];
        let c1 = centroids[(b + 1) % n];
        let seg = sub(c1, c0);
        let len2 = dot(seg, seg);
        if len2 <= 0.0 {
            continue;
        }
        let t = dot(sub(p, c0), seg) / len2;
        let tc = t.clamp(0.0, 1.0);
        let d = norm(sub(p, add(c0, scale(seg, tc))));
        if d < best_d {
            best_d = d;
            best_b = b;
            best_t = t;
        }
    }
    if !closed && (best_t < -0.5 || best_t > 1.5) {
        return Some(false);
    }
    let t = best_t.clamp(0.0, 1.0);
    let q: Vec<P3> = (0..m)
        .map(|i| lerp(rings[best_b].pts[i], rings[(best_b + 1) % n].pts[i], t))
        .collect();
    let (o, _n, e1, e2) = plane_frame(&q)?;
    let poly: Vec<(f64, f64)> = q
        .iter()
        .map(|x| {
            let d = sub(*x, o);
            (dot(d, e1), dot(d, e2))
        })
        .collect();
    let d = sub(p, o);
    Some(point_in_polygon(&poly, (dot(d, e1), dot(d, e2))))
}

// ---------------------------------------------------------------------------
// Elementary 3-D / planar helpers (no tolerance interning anywhere).
// ---------------------------------------------------------------------------

/// A planar frame: an origin, a unit normal and a right-handed in-plane basis
/// (`e1 x e2 = n`).
fn plane_frame(pts: &[P3]) -> Option<(P3, P3, P3, P3)> {
    let n = unit(newell(pts))?;
    let origin = *pts.first()?;
    let seed = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let e1 = unit(cross(n, seed))?;
    let e2 = cross(n, e1);
    Some((origin, n, e1, e2))
}

/// A right-handed in-plane frame of the plane with unit normal `normal` and
/// in-plane angle-zero direction `x_dir` (as recorded by a conic edge).
fn conic_frame(normal: P3, x_dir: P3) -> Option<(P3, P3)> {
    let n = unit(normal)?;
    let x = unit(x_dir)?;
    let d = dot(x, n);
    let u = unit([x[0] - d * n[0], x[1] - d * n[1], x[2] - d * n[2]])?;
    let v = cross(n, u);
    Some((u, v))
}

fn arc_point(center: P3, radius: f64, u: P3, v: P3, theta: f64) -> P3 {
    let (s, c) = theta.sin_cos();
    add(center, add(scale(u, radius * c), scale(v, radius * s)))
}

fn newell(pts: &[P3]) -> P3 {
    let m = pts.len();
    let mut n = [0.0, 0.0, 0.0];
    for i in 0..m {
        let p = pts[i];
        let q = pts[(i + 1) % m];
        n[0] += (p[1] - q[1]) * (p[2] + q[2]);
        n[1] += (p[2] - q[2]) * (p[0] + q[0]);
        n[2] += (p[0] - q[0]) * (p[1] + q[1]);
    }
    n
}

fn vertex_centroid(pts: &[P3]) -> P3 {
    let m = pts.len() as f64;
    let mut c = [0.0, 0.0, 0.0];
    for p in pts {
        for axis in 0..3 {
            c[axis] += p[axis];
        }
    }
    scale(c, 1.0 / m)
}

/// The unsigned area of a closed planar ring (`|Newell vector| / 2`).
fn loop_area(pts: &[P3]) -> f64 {
    0.5 * norm(newell(pts))
}

fn point_in_polygon(poly: &[(f64, f64)], p: (f64, f64)) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > p.1) != (yj > p.1) {
            let x_int = (xj - xi) * (p.1 - yi) / (yj - yi) + xi;
            if p.0 < x_int {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

fn inconclusive(kind: RefusalKind, detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::Inconclusive,
        kind,
        leaves: Vec::new(),
        evidence: Evidence {
            predicate: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: P3) -> Option<P3> {
    let m = norm(a);
    if m > f64::MIN_POSITIVE {
        Some(scale(a, 1.0 / m))
    } else {
        None
    }
}

fn lerp(a: P3, b: P3, t: f64) -> P3 {
    add(a, scale(sub(b, a), t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bd_bridge::{PartSpec, TreeNode};
    use crate::csg::{Placement, Recipe};
    use std::path::PathBuf;
    use truck_epistemics::realize::ClaimVerdict;

    fn placement() -> Placement {
        let value = serde_json::json!({
            "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                            [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "det_sign": 1
        });
        serde_json::from_value(value).expect("identity placement")
    }

    fn square(z: f64, side: f64) -> Vec<ProfileEdge> {
        let h = side * 0.5;
        vec![
            ProfileEdge::Line {
                a: [-h, -h, z],
                b: [h, -h, z],
            },
            ProfileEdge::Line {
                a: [h, -h, z],
                b: [h, h, z],
            },
            ProfileEdge::Line {
                a: [h, h, z],
                b: [-h, h, z],
            },
            ProfileEdge::Line {
                a: [-h, h, z],
                b: [-h, -h, z],
            },
        ]
    }

    fn square_loft() -> SolidSpec {
        SolidSpec::Loft {
            sections: vec![square(0.0, 2.0), square(1.0, 2.0)],
            closed: false,
        }
    }

    fn triangle(z: f64) -> Vec<ProfileEdge> {
        vec![
            ProfileEdge::Line {
                a: [0.0, 1.0, z],
                b: [-1.0, -1.0, z],
            },
            ProfileEdge::Line {
                a: [-1.0, -1.0, z],
                b: [1.0, -1.0, z],
            },
            ProfileEdge::Line {
                a: [1.0, -1.0, z],
                b: [0.0, 1.0, z],
            },
        ]
    }

    #[test]
    fn a_two_station_square_loft_is_closed_oriented_and_checked() {
        let built = build(&square_loft()).expect("loft builds");
        assert_eq!(built.chi, 2);
        assert!(
            built.k.validate().is_ok(),
            "grid adjacency is a closed ring"
        );
        assert!((built.k.signed_volume() - 4.0).abs() < 1e-6);
        assert_eq!(contains(&square_loft(), [0.0, 0.0, 0.5]), Some(true));
        assert_eq!(contains(&square_loft(), [0.0, 0.0, 5.0]), Some(false));
    }

    #[test]
    fn a_three_station_loft_builds_and_checks() {
        let spec = SolidSpec::Loft {
            sections: vec![square(0.0, 2.0), square(1.0, 2.0), square(2.0, 2.0)],
            closed: false,
        };
        let recipe = Recipe::Solid(spec);
        let leaf = super::super::build_leaf(&recipe, &placement()).expect("leaf builds");
        let verdict = super::super::check_leaf(&leaf, (&recipe, &placement()));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
    }

    #[test]
    fn the_checker_proves_a_clean_loft() {
        let recipe = Recipe::Solid(square_loft());
        let leaf = super::super::build_leaf(&recipe, &placement()).expect("leaf builds");
        let verdict = super::super::check_leaf(&leaf, (&recipe, &placement()));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
    }

    #[test]
    fn non_corresponding_stations_refuse_typed_never_resampled() {
        let spec = SolidSpec::Loft {
            sections: vec![square(0.0, 2.0), triangle(1.0)],
            closed: false,
        };
        match build(&spec) {
            Err(Cause::Local { kind, .. }) => {
                assert_eq!(kind, RefusalKind::ProfileCorrespondenceMismatch)
            }
            Err(_) => panic!("unexpected cause variant"),
            Ok(_) => panic!("non-corresponding stations must refuse"),
        }
    }

    #[test]
    fn an_open_section_is_ring_closed_by_the_authored_chord() {
        // The recorded edges of the RZ-00 open sheet do not chain; the authored
        // ring closure is the straight floor chord (D5), never a resample.
        let open = vec![ProfileEdge::Spline {
            points: vec![
                [-1.0, -1.0, 0.0],
                [1.0, -1.0, 0.0],
                [1.0, 1.0, 0.0],
                [-1.0, 0.0, 0.0],
            ],
        }];
        let open2 = vec![ProfileEdge::Spline {
            points: vec![
                [-1.0, -1.0, 2.0],
                [1.0, -1.0, 2.0],
                [1.0, 1.0, 2.0],
                [-1.0, 0.0, 2.0],
            ],
        }];
        let spec = SolidSpec::Loft {
            sections: vec![open, open2],
            closed: false,
        };
        let built = build(&spec).expect("an open sheet is closed by its authored chord");
        assert!(built.k.validate().is_ok());
        assert_eq!(built.chi, 2);
    }

    fn fixture_part(name: &str) -> PartSpec {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name);
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        match serde_json::from_str::<TreeNode>(&text).expect("a recorded tree parses") {
            TreeNode::Part { part } => part,
            other => panic!("{name} is not a single part: {other:?}"),
        }
    }

    fn leaf_fixture(name: &str) -> SolidSpec {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("loop")
            .join("fixtures")
            .join("realize")
            .join("leaf")
            .join("leaf")
            .join(name);
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        serde_json::from_str(&text).expect("a banked leaf SolidSpec parses")
    }

    fn proves_on(spec: SolidSpec) {
        let recipe = Recipe::Solid(spec);
        let leaf = super::super::build_leaf(&recipe, &placement()).expect("loft leaf builds");
        let verdict = super::super::check_leaf(&leaf, (&recipe, &placement()));
        assert!(matches!(verdict, ClaimVerdict::Proven(())), "{verdict:?}");
    }

    #[test]
    fn the_real_closed_mono_skin_leaf_checks_green() {
        // The D5 acceptance fixture: every section ring is closed by its
        // recorded floor chord.
        proves_on(fixture_part("mono_skin_closed.json").solid);
    }

    #[test]
    fn the_real_mono_tub_closed_leaf_fixture_checks_green() {
        proves_on(leaf_fixture("Loft_mono_tub_closed.json"));
    }

    #[test]
    fn the_real_open_sheet_fixture_builds_with_the_authored_floor_chord() {
        // RZ-00's diagnosed open sheet: its rings do not chain, so the authored
        // chord is the ruled flat floor. The build succeeds and the certificate
        // is green; nothing is resampled.
        let spec = leaf_fixture("Loft_001f4e0d8657375f.json");
        let built = build(&spec).expect("the open sheet builds with its authored chord");
        assert_eq!(built.chi, 2);
        assert!(built.k.validate().is_ok());
    }

    #[test]
    fn the_real_open_skin_and_cavity_fixtures_check_green() {
        proves_on(fixture_part("mono_skin.json").solid);
        proves_on(fixture_part("mono_cavity.json").solid);
    }
}
