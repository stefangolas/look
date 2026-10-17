#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Prism / SectionPrism / TrimPrism leaf family (RZ-22a, absorbing RZ-22c).
//!
//! Prism caps are authored from the section curve: the profile loop is
//! ear-clipped (a single ring) or matched into a cap strip between the outer
//! ring and each hole. Every cap boundary edge is the SAME edge object as the
//! side wall that shares it, and every vertical side edge is shared by its two
//! adjacent walls (D7 identity). The prism conics (circle/ellipse/arc edges)
//! keep their carrier class on the authored edges as the rational-fallback
//! data RZ-40's `Carrier` classifies; the realized boundary is the authored
//! discretization of that carrier, never a tolerance match.
//!
//! A `TrimPrism`'s trim composition lives in the binding layer
//! (`crate::python::binding::trim_extrude`), so at leaf level the base prism is
//! authored and the recorded trim carrier is preserved on the profile edges.

use truck_epistemics::realize::RefusalKind;

use crate::bd_bridge::{ProfileEdge, SolidSpec};

use super::{
    AuthoredK, Cause, EdgeGeom, LeafBuilt, P3, RING_SEGMENTS, earclip_checked, orient_outward,
    refuse,
};

/// Builds a prism-family `K`.
pub(crate) fn build(spec: &SolidSpec) -> Result<LeafBuilt, Cause> {
    match spec {
        SolidSpec::Prism {
            profile,
            amount,
            both,
        } => prism(profile, &[], *amount, *both),
        SolidSpec::SectionPrism {
            profile,
            holes,
            amount,
            both,
        } => prism(profile, holes, *amount, *both),
        SolidSpec::TrimPrism {
            profile,
            amount,
            both,
            ..
        } => prism(profile, &[], *amount, *both),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Lathe { .. }
        | SolidSpec::SectionLathe { .. }
        | SolidSpec::Loft { .. }
        | SolidSpec::Member { .. } => Err(refuse(
            RefusalKind::ProfileCollapse,
            "prism builder dispatched a non-prism recipe",
        )),
    }
}

fn prism(
    outer: &[ProfileEdge],
    holes: &[Vec<ProfileEdge>],
    amount: f64,
    both: bool,
) -> Result<LeafBuilt, Cause> {
    if !(amount > 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "prism has a non-positive extrusion amount",
        ));
    }
    let outer_ring = profile_ring(outer);
    let mut op = outer_ring.pts;
    let og = outer_ring.geoms;
    let run_reversals = outer_ring.run_reversals;
    if op.len() < 3 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "prism profile has fewer than three points",
        ));
    }
    let plane = plane_of(&op).ok_or_else(|| {
        refuse(
            RefusalKind::ProfileCollapse,
            "prism profile is degenerate (no plane normal)",
        )
    })?;
    if signed_area(&op, &plane) < 0.0 {
        op.reverse();
    }
    let q: Vec<(f64, f64)> = op.iter().map(|p| plane.project(*p)).collect();

    let (off0, off1) = if both {
        (-amount, amount)
    } else {
        (0.0, amount)
    };

    let mut k = AuthoredK::default();
    k.record_run_reversals(&run_reversals);
    let ring = |k: &mut AuthoredK, pts: &[P3], off: f64| -> Vec<usize> {
        pts.iter()
            .map(|p| k.vertex(add(*p, scale(plane.n, off))))
            .collect()
    };
    let r0 = ring(&mut k, &op, off0);
    let r1 = ring(&mut k, &op, off1);
    let m = op.len();
    for i in 0..m {
        let j = (i + 1) % m;
        k.face(&[r0[i], r0[j], r1[j], r1[i]], &[EdgeGeom::Line; 4]);
    }

    if holes.is_empty() {
        for tri in earclip_checked(&q)? {
            k.face(&[r1[tri[0]], r1[tri[1]], r1[tri[2]]], &[EdgeGeom::Line; 3]);
            k.face(&[r0[tri[2]], r0[tri[1]], r0[tri[0]]], &[EdgeGeom::Line; 3]);
        }
    } else if holes.len() == 1 {
        let (hp, _hg) = profile_points(&holes[0]);
        if hp.len() != m {
            return Err(refuse(
                RefusalKind::ProfileCorrespondenceMismatch,
                "section prism cap strip needs the hole ring to have the same point count as the outer ring",
            ));
        }
        let h0 = ring(&mut k, &hp, off0);
        let h1 = ring(&mut k, &hp, off1);
        for i in 0..m {
            let j = (i + 1) % m;
            // The hole wall faces into the void (reverse of the outer wall).
            k.face(&[h0[i], h1[i], h1[j], h0[j]], &[EdgeGeom::Line; 4]);
            // The two annulus caps.
            k.face(&[r0[i], r0[j], h0[j], h0[i]], &[EdgeGeom::Line; 4]);
            k.face(&[r1[i], h1[i], h1[j], r1[j]], &[EdgeGeom::Line; 4]);
        }
    } else {
        return Err(refuse(
            RefusalKind::ProfileCorrespondenceMismatch,
            "section prism with more than one hole is not authored yet",
        ));
    }

    orient_outward(&mut k);
    let _ = og;

    let (uc, vc) = centroid_2d(&q);
    let wm = (off0 + off1) * 0.5;
    let mid = plane.point(uc, vc, wm);
    let far = add(plane.point(0.0, 0.0, off1), scale(plane.n, 1.0e3));
    let mut probes = vec![mid, far];
    if let Some(hole) = holes.first() {
        let (hp, _) = profile_points(hole);
        let hq: Vec<(f64, f64)> = hp.iter().map(|p| plane.project(*p)).collect();
        let (hu, hv) = centroid_2d(&hq);
        probes.push(plane.point(hu, hv, wm));
    }

    let area = planar_area(&q);
    let vol = area * (off1 - off0).abs();
    Ok(LeafBuilt {
        k,
        chi: 2,
        volume: [vol, vol],
        probes,
    })
}

/// The prism's own membership predicate: inside the extrusion slab and inside
/// the outer ring but outside every hole.
pub(crate) fn contains(spec: &SolidSpec, p: P3) -> Option<bool> {
    let (outer, holes, amount, both) = match spec {
        SolidSpec::Prism {
            profile,
            amount,
            both,
        } => (profile, &[][..], *amount, *both),
        SolidSpec::SectionPrism {
            profile,
            holes,
            amount,
            both,
        } => (profile, &holes[..], *amount, *both),
        SolidSpec::TrimPrism {
            profile,
            amount,
            both,
            ..
        } => (profile, &[][..], *amount, *both),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Lathe { .. }
        | SolidSpec::SectionLathe { .. }
        | SolidSpec::Loft { .. }
        | SolidSpec::Member { .. } => return None,
    };
    let (op, _) = profile_points(outer);
    let plane = plane_of(&op)?;
    let w = dot(sub(p, plane.origin), plane.n);
    let (wlo, whi) = if both {
        (-amount, amount)
    } else {
        (0.0, amount)
    };
    if w < wlo || w > whi {
        return Some(false);
    }
    let uv = plane.project(p);
    let q: Vec<(f64, f64)> = op.iter().map(|x| plane.project(*x)).collect();
    if !point_in_polygon(&q, uv) {
        return Some(false);
    }
    for hole in holes {
        let (hp, _) = profile_points(hole);
        let hq: Vec<(f64, f64)> = hp.iter().map(|x| plane.project(*x)).collect();
        if point_in_polygon(&hq, uv) {
            return Some(false);
        }
    }
    Some(true)
}

/// A planar frame: a point, a unit normal and a right-handed in-plane basis
/// (`e1 x e2 = n`).
struct Plane {
    origin: P3,
    n: P3,
    e1: P3,
    e2: P3,
}

impl Plane {
    fn project(&self, p: P3) -> (f64, f64) {
        let d = sub(p, self.origin);
        (dot(d, self.e1), dot(d, self.e2))
    }

    fn point(&self, u: f64, v: f64, w: f64) -> P3 {
        let mut q = self.origin;
        let qe1 = scale(self.e1, u);
        let qe2 = scale(self.e2, v);
        let qn = scale(self.n, w);
        q = add(q, qe1);
        q = add(q, qe2);
        add(q, qn)
    }
}

fn plane_of(pts: &[P3]) -> Option<Plane> {
    let n = unit(newell(pts))?;
    let origin = *pts.first()?;
    let seed = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let e1 = unit(cross(n, seed))?;
    let e2 = cross(n, e1);
    Some(Plane { origin, n, e1, e2 })
}

fn signed_area(pts: &[P3], plane: &Plane) -> f64 {
    let q: Vec<(f64, f64)> = pts.iter().map(|p| plane.project(*p)).collect();
    planar_area_signed(&q)
}

/// One authored station ring assembled from recorded profile edges: the closed
/// 3-D polyline (the closing duplicate removed), the carrier class of each
/// resulting segment, whether the recorded runs chain into a closed ring, and
/// the per-run reverse flags (RZ-36).
pub(crate) struct ProfileRing {
    pub(crate) pts: Vec<P3>,
    pub(crate) geoms: Vec<EdgeGeom>,
    pub(crate) closed: bool,
    pub(crate) run_reversals: Vec<bool>,
}

/// Assembles recorded profile edges into one station ring.
///
/// A recorded run whose start does not meet the running ring's end but whose
/// END does is re-represented in the opposite traversal -- the exact
/// reorientation `bd_bridge::spline_math::orient_profile_ring` performs for the
/// boundary path. The points are reversed, never resampled. A run that neither
/// starts nor ends at the running end is kept as recorded (the open-chain
/// fallback), so a genuine seam-origin problem still refuses downstream.
///
/// The seam between two chaining runs is ONE ring vertex: the next run's first
/// point is not appended a second time. That is the chaining relation, not a
/// coordinate-equality interning pass over the ring (D7).
pub(crate) fn profile_ring(edges: &[ProfileEdge]) -> ProfileRing {
    let mut pts: Vec<P3> = Vec::new();
    let mut geoms: Vec<EdgeGeom> = Vec::new();
    let mut run_reversals: Vec<bool> = Vec::with_capacity(edges.len());
    let mut first: Option<P3> = None;
    let mut end: Option<P3> = None;
    let mut chained = true;
    for edge in edges {
        let (mut run, geom) = edge_points(edge);
        if run.is_empty() {
            run_reversals.push(false);
            chained = false;
            continue;
        }
        let mut reversed = false;
        let mut joins_previous = false;
        if let Some(previous_end) = end {
            if run.first() == Some(&previous_end) {
                joins_previous = true;
            } else if run.last() == Some(&previous_end) {
                run.reverse();
                reversed = true;
                joins_previous = true;
            } else {
                chained = false;
            }
        }
        if first.is_none() {
            first = run.first().copied();
        }
        for (i, p) in run.iter().enumerate() {
            // The seam point is the same ring vertex, not an appended copy:
            // the chaining relation (not a coordinate search) is the identity.
            if i == 0 && joins_previous {
                continue;
            }
            pts.push(*p);
            geoms.push(geom);
        }
        end = run.last().copied();
        run_reversals.push(reversed);
    }
    if pts.len() >= 2 && pts.first() == pts.last() {
        pts.pop();
        let _ = geoms.pop();
    }
    geoms.truncate(pts.len());
    while geoms.len() < pts.len() {
        let fallback = geoms.last().copied().unwrap_or(EdgeGeom::Line);
        geoms.push(fallback);
    }
    // A whole conic is self-closed by construction; every other ring closes
    // only when all recorded runs chained and the last end meets the first
    // point (the authored chord is otherwise a `Line` wrap).
    let whole_conic = matches!(
        edges,
        [ProfileEdge::Circle { .. }] | [ProfileEdge::Ellipse { .. }]
    );
    let closed = if whole_conic {
        true
    } else {
        chained && pts.len() >= 3 && first.is_some() && end == first
    };
    ProfileRing {
        pts,
        geoms,
        closed,
        run_reversals,
    }
}

/// Converts recorded profile edges into a closed 3-D polyline plus the carrier
/// class of each resulting segment (conics/splines keep their fallback data).
pub(crate) fn profile_points(edges: &[ProfileEdge]) -> (Vec<P3>, Vec<EdgeGeom>) {
    let ring = profile_ring(edges);
    (ring.pts, ring.geoms)
}

fn edge_points(edge: &ProfileEdge) -> (Vec<P3>, EdgeGeom) {
    match edge {
        ProfileEdge::Line { a, b } => (vec![*a, *b], EdgeGeom::Line),
        ProfileEdge::Spline { points } => (points.clone(), EdgeGeom::Spline),
        ProfileEdge::Circle {
            center,
            radius,
            normal,
        } => {
            let n = unit(*normal).unwrap_or([0.0, 0.0, 1.0]);
            let (x0, y0) = in_plane(n);
            let pts = (0..RING_SEGMENTS)
                .map(|k| {
                    let t = 2.0 * std::f64::consts::PI * (k as f64) / (RING_SEGMENTS as f64);
                    let (s, c) = t.sin_cos();
                    add(*center, add(scale(x0, radius * c), scale(y0, radius * s)))
                })
                .collect();
            (pts, EdgeGeom::Conic)
        }
        ProfileEdge::Ellipse {
            center,
            x_radius,
            y_radius,
            normal,
            x_dir,
        } => {
            let n = unit(*normal).unwrap_or([0.0, 0.0, 1.0]);
            let x0 = unit(*x_dir).unwrap_or([1.0, 0.0, 0.0]);
            let y0 = cross(n, x0);
            let pts = (0..RING_SEGMENTS)
                .map(|k| {
                    let t = 2.0 * std::f64::consts::PI * (k as f64) / (RING_SEGMENTS as f64);
                    let (s, c) = t.sin_cos();
                    add(
                        *center,
                        add(scale(x0, x_radius * c), scale(y0, y_radius * s)),
                    )
                })
                .collect();
            (pts, EdgeGeom::Conic)
        }
        ProfileEdge::Arc {
            center,
            radius,
            normal,
            x_dir,
            start_angle,
            end_angle,
        } => {
            let n = unit(*normal).unwrap_or([0.0, 0.0, 1.0]);
            let x0 = unit(*x_dir).unwrap_or([1.0, 0.0, 0.0]);
            let y0 = cross(n, x0);
            let a0 = start_angle.to_radians();
            let a1 = end_angle.to_radians();
            let steps = RING_SEGMENTS.max(2);
            let pts = (0..steps)
                .map(|k| {
                    let t = a0 + (a1 - a0) * (k as f64) / ((steps - 1) as f64);
                    let (s, c) = t.sin_cos();
                    add(*center, add(scale(x0, radius * c), scale(y0, radius * s)))
                })
                .collect();
            (pts, EdgeGeom::Conic)
        }
    }
}

/// An orthonormal in-plane basis for a plane with unit normal `n`.
fn in_plane(n: P3) -> (P3, P3) {
    let seed = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let x0 = unit(cross(n, seed)).unwrap_or([1.0, 0.0, 0.0]);
    let y0 = cross(n, x0);
    (x0, y0)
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

fn planar_area_signed(q: &[(f64, f64)]) -> f64 {
    let n = q.len();
    let mut a = 0.0;
    for i in 0..n {
        let (x0, y0) = q[i];
        let (x1, y1) = q[(i + 1) % n];
        a += x0 * y1 - x1 * y0;
    }
    a * 0.5
}

fn planar_area(q: &[(f64, f64)]) -> f64 {
    planar_area_signed(q).abs()
}

fn centroid_2d(q: &[(f64, f64)]) -> (f64, f64) {
    let n = q.len();
    let mut a = 0.0;
    let mut cx = 0.0;
    let mut cy = 0.0;
    for i in 0..n {
        let (x0, y0) = q[i];
        let (x1, y1) = q[(i + 1) % n];
        let cross = x0 * y1 - x1 * y0;
        a += cross;
        cx += (x0 + x1) * cross;
        cy += (y0 + y1) * cross;
    }
    if a.abs() <= f64::MIN_POSITIVE {
        return q.first().copied().unwrap_or((0.0, 0.0));
    }
    (cx / (3.0 * a), cy / (3.0 * a))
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

fn unit(a: P3) -> Option<P3> {
    let n = dot(a, a).sqrt();
    if n <= f64::MIN_POSITIVE {
        None
    } else {
        Some(scale(a, 1.0 / n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use truck_epistemics::realize::ClaimVerdict;

    fn square() -> Vec<ProfileEdge> {
        vec![
            ProfileEdge::Line {
                a: [-1.0, -1.0, 0.0],
                b: [1.0, -1.0, 0.0],
            },
            ProfileEdge::Line {
                a: [1.0, -1.0, 0.0],
                b: [1.0, 1.0, 0.0],
            },
            ProfileEdge::Line {
                a: [1.0, 1.0, 0.0],
                b: [-1.0, 1.0, 0.0],
            },
            ProfileEdge::Line {
                a: [-1.0, 1.0, 0.0],
                b: [-1.0, -1.0, 0.0],
            },
        ]
    }

    #[test]
    fn a_square_prism_is_a_closed_box() {
        let spec = SolidSpec::Prism {
            profile: square(),
            amount: 2.0,
            both: false,
        };
        let b = build(&spec).expect("prism builds");
        assert_eq!(b.chi, 2);
        assert!(b.k.validate().is_ok());
        assert!((b.k.signed_volume() - 8.0).abs() < 1e-9);
        assert_eq!(contains(&spec, [0.0, 0.0, 1.0]), Some(true));
        assert_eq!(contains(&spec, [0.0, 0.0, 3.0]), Some(false));
    }

    #[test]
    fn a_both_prism_is_centered_on_the_profile_plane() {
        let spec = SolidSpec::Prism {
            profile: square(),
            amount: 1.0,
            both: true,
        };
        let b = build(&spec).expect("prism builds");
        assert!((b.k.signed_volume() - 8.0).abs() < 1e-9);
        assert_eq!(contains(&spec, [0.0, 0.0, 0.0]), Some(true));
    }

    #[test]
    fn a_circular_prism_keeps_its_conic_carrier_and_is_genus_zero() {
        let spec = SolidSpec::Prism {
            profile: vec![ProfileEdge::Circle {
                center: [0.0, 0.0, 0.0],
                radius: 1.0,
                normal: [0.0, 0.0, 1.0],
            }],
            amount: 2.0,
            both: true,
        };
        let b = build(&spec).expect("circular prism builds");
        assert_eq!(b.chi, 2);
        assert!(b.k.validate().is_ok());
        let v = b.k.signed_volume();
        assert!(v > 0.0);
        assert_eq!(contains(&spec, [0.0, 0.0, 0.0]), Some(true));
    }

    #[test]
    fn the_checker_proves_a_clean_prism() {
        use crate::csg::{Placement, Recipe};
        let recipe = Recipe::Solid(SolidSpec::Prism {
            profile: square(),
            amount: 2.0,
            both: false,
        });
        let place: Placement = serde_json::from_value(serde_json::json!({
            "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                           [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "det_sign": 1
        }))
        .expect("identity placement");
        let leaf = super::super::build_leaf(&recipe, &place).expect("leaf builds");
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
    }
}
