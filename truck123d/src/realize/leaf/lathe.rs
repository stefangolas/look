#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Lathe / SectionLathe leaf family (RZ-22a, absorbing RZ-22b).
//!
//! The profile ring segments are revolved into bands; adjacency is AUTHORED
//! through the shared [`super::AuthoredK`] edge interner, never recovered by a
//! tolerance stitch (`stitch.rs`'s 0.1 mm interning is exactly what this
//! replaces). The revolution seam is one edge shared by both incident faces
//! because the station wrap reuses the same edge object; axis-contact
//! degenerate segments (a profile point at `x == 0`) are EXPLICIT in `K` as a
//! shared axis vertex and sweep a disk cap, never a welded seam.
//!
//! A `SectionLathe` hole is a second contour whose revolved carrier is
//! appended with its orientation reversed (the void's normals point into the
//! removed material). The holed partial-arc case is an honest construction gap
//! and refuses typed rather than healing.

use truck_epistemics::realize::RefusalKind;

use crate::bd_bridge::{LatheEdge, SolidSpec};

use super::{Cause, EdgeGeom, LeafBuilt, P3, RING_SEGMENTS, refuse, revolve_profile};

/// Sample the same oriented, capped revolution at the requested display density.
pub(crate) fn display_triangles(
    spec: &SolidSpec,
    deflection: f64,
) -> Result<Option<Vec<[f64; 9]>>, String> {
    use std::f64::consts::{PI, TAU};
    let mut arc = 360.;
    let mut start = 0.;
    let mut axis = "z";
    let ring = match spec {
        SolidSpec::Lathe {
            profile,
            arc_deg,
            start_deg,
        } => {
            arc = *arc_deg;
            start = *start_deg;
            contour(profile)
                .map_err(|e| format!("display profile: {e:?}"))?
                .0
        }
        SolidSpec::Cylinder {
            radius,
            height,
            axis: dir,
        } => {
            axis = dir;
            vec![
                (0., -height / 2.),
                (*radius, -height / 2.),
                (*radius, height / 2.),
                (0., height / 2.),
            ]
        }
        SolidSpec::Cone {
            bottom_radius,
            top_radius,
            height,
        } => {
            let mut r = vec![
                (0., -height / 2.),
                (*bottom_radius, -height / 2.),
                (*top_radius, height / 2.),
                (0., height / 2.),
            ];
            r.dedup();
            r
        }
        SolidSpec::Sphere { radius } => {
            let n = crate::bd_bridge::sweep_segments(*radius, Some(deflection / 2.)).div_ceil(2);
            (0..=n)
                .map(|i| {
                    let angle = PI * i as f64 / n as f64;
                    (
                        if i == 0 || i == n {
                            0.
                        } else {
                            radius * angle.sin()
                        },
                        -radius * angle.cos(),
                    )
                })
                .collect()
        }
        SolidSpec::Torus { major, minor } => {
            let n = crate::bd_bridge::sweep_segments(*minor, Some(deflection / 2.));
            (0..n)
                .map(|i| {
                    let angle = TAU * i as f64 / n as f64;
                    (major + minor * angle.cos(), minor * angle.sin())
                })
                .collect()
        }
        _ => return Ok(None),
    };
    let edges = vec![EdgeGeom::Line; ring.len()];
    let radius = ring.iter().map(|p| p.0).fold(0., f64::max);
    let full = crate::bd_bridge::sweep_segments(radius, Some(deflection));
    let n = ((full as f64 * arc / 360.).ceil() as usize).max(3);
    if n.saturating_mul(ring.len()) > 2_000_000 {
        return Err("display deflection exceeds the per-member mesh budget".into());
    }
    let boundary = revolve_profile(&ring, &edges, arc, start, n)
        .boundary()
        .ok_or("invalid display revolution")?;
    let vertices = boundary.vertices();
    let mut result = Vec::new();
    for face in boundary.faces() {
        for [a, b, c] in truck_shapeops::boolean::nassemble::triangulate_leaf_face(vertices, face) {
            let [a, b, c] = [a, b, c].map(|i| {
                let [x, y, z] = vertices[i];
                match axis {
                    "x" => [z, y, -x],
                    "y" => [x, z, -y],
                    _ => [x, y, z],
                }
            });
            result.push([a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]);
        }
    }
    Ok(Some(result))
}

/// Builds a Lathe or SectionLathe `K`.
pub(crate) fn build(spec: &SolidSpec) -> Result<LeafBuilt, Cause> {
    match spec {
        SolidSpec::Lathe {
            profile,
            arc_deg,
            start_deg,
        } => lathe(profile, &[], *arc_deg, *start_deg),
        SolidSpec::SectionLathe {
            profile,
            holes,
            arc_deg,
            start_deg,
        } => lathe(profile, holes, *arc_deg, *start_deg),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. }
        | SolidSpec::Loft { .. } => Err(refuse(
            RefusalKind::ProfileCollapse,
            "lathe builder dispatched a non-lathe recipe",
        )),
    }
}

fn lathe(
    outer: &[LatheEdge],
    holes: &[Vec<LatheEdge>],
    arc_deg: f64,
    start_deg: f64,
) -> Result<LeafBuilt, Cause> {
    if !(arc_deg > 0.0 && arc_deg <= 360.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "lathe arc is outside (0, 360]",
        ));
    }
    let (op, og) = contour(outer)?;
    if op.len() < 3 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "lathe outer profile has fewer than three points",
        ));
    }
    if let Some((i, j)) = super::touching_edges_2d(&op) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            &format!(
                "lathe profile touches itself: edges {i} and {j} meet, so the revolved wall is pinched to zero thickness there"
            ),
        ));
    }
    let full = arc_deg >= 360.0;
    if !full && !holes.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "partial-arc SectionLathe (holed wedge) is not authored yet",
        ));
    }

    let mut k = revolve_profile(&op, &og, arc_deg, start_deg, RING_SEGMENTS);
    let outer_chi = k.euler();
    let outer_vol = revolve_volume(&op, arc_deg);

    let mut hole_vol = 0.0;
    let mut chi = outer_chi;
    for hole in holes {
        let (hp, hg) = contour(hole)?;
        if hp.len() < 3 {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                "section-lathe hole has fewer than three points",
            ));
        }
        let hk = revolve_profile(&hp, &hg, 360.0, 0.0, RING_SEGMENTS);
        chi += hk.euler();
        hole_vol += revolve_volume(&hp, 360.0);
        k.merge(&hk.flipped());
    }
    if chi < 2 {
        chi = 2;
    }

    let (rc, zc) = area_centroid(&op);
    let mut probes = vec![[rc, 0.0, zc], [0.0, 0.0, 1.0e3]];
    if let Some(hole) = holes.first() {
        let (hp, _) = contour(hole)?;
        let (hr, hz) = area_centroid(&hp);
        probes.push([hr, 0.0, hz]);
    }

    let vol = outer_vol - hole_vol;
    Ok(LeafBuilt {
        k,
        chi,
        volume: [vol * 0.9, vol * 1.1],
        probes,
    })
}

/// The largest distance between a lathe leaf as built and the revolution its
/// recipe names: the chord sag of a faceted ring (none when the revolution is
/// built from exact conics) and of each profile arc. A spline profile edge is
/// built from chords between its recorded samples, whose sag is not bounded
/// here: infinity. Zero for any other recipe.
pub(crate) fn chord_fit_error(spec: &SolidSpec) -> f64 {
    let (outer, holes, arc_deg) = match spec {
        SolidSpec::Lathe {
            profile, arc_deg, ..
        } => (profile, &[][..], *arc_deg),
        SolidSpec::SectionLathe {
            profile,
            holes,
            arc_deg,
            ..
        } => (profile, &holes[..], *arc_deg),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. }
        | SolidSpec::Loft { .. } => return 0.0,
    };
    let half_arc_chord = (crate::bd_bridge::LATHE_ARC_CHORD_DEG / 2.0).to_radians();
    let mut worst = 0.0_f64;
    // Holes are revolved through the full turn.
    for (edges, arc) in
        std::iter::once((&outer[..], arc_deg)).chain(holes.iter().map(|h| (&h[..], 360.0)))
    {
        for edge in edges {
            match edge {
                LatheEdge::Line { .. } => {}
                LatheEdge::Arc { radius, .. } => {
                    worst = worst.max(radius.abs() * (1.0 - half_arc_chord.cos()));
                }
                LatheEdge::Spline { .. } => return f64::INFINITY,
            }
        }
        let Ok((points, _)) = contour(edges) else {
            return f64::INFINITY;
        };
        if super::exact_revolution_chunks(&points, arc, RING_SEGMENTS).is_none() {
            let radius = points.iter().map(|p| p.0.abs()).fold(0.0_f64, f64::max);
            let half_step = (arc / (2.0 * RING_SEGMENTS as f64)).to_radians();
            worst = worst.max(radius * (1.0 - half_step.cos()));
        }
    }
    worst
}

/// The recipe's own membership predicate: revolve of the outer contour minus
/// the holes, at the point's `(radius, z)` projection and (for a wedge) its
/// angular sector.
pub(crate) fn contains(spec: &SolidSpec, p: P3) -> Option<bool> {
    let (profile, holes, arc_deg, start_deg) = match spec {
        SolidSpec::Lathe {
            profile,
            arc_deg,
            start_deg,
        } => (profile, &[][..], *arc_deg, *start_deg),
        SolidSpec::SectionLathe {
            profile,
            holes,
            arc_deg,
            start_deg,
        } => (profile, &holes[..], *arc_deg, *start_deg),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. }
        | SolidSpec::Loft { .. } => return None,
    };
    let (op, _) = match contour(profile) {
        Ok(v) => v,
        Err(_) => return None,
    };
    let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
    let z = p[2];
    if arc_deg < 360.0 {
        let theta = p[1].atan2(p[0]).to_degrees();
        let rel = (theta - start_deg).rem_euclid(360.0);
        if rel > arc_deg {
            return Some(false);
        }
    }
    if !point_in_polygon(&op, (r, z)) {
        return Some(false);
    }
    for hole in holes {
        let (hp, _) = match contour(hole) {
            Ok(v) => v,
            Err(_) => return None,
        };
        if point_in_polygon(&hp, (r, z)) {
            return Some(false);
        }
    }
    Some(true)
}

/// Converts a recorded lathe boundary into a closed 2-D polyline plus the
/// carrier class of each resulting segment.
fn contour(edges: &[LatheEdge]) -> Result<(Vec<(f64, f64)>, Vec<EdgeGeom>), Cause> {
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut geoms: Vec<EdgeGeom> = Vec::new();
    let mut chorded = 0u64;
    let mut arcs = 0u64;
    let push = |pts: &mut Vec<(f64, f64)>, p: (f64, f64)| {
        if pts.last() != Some(&p) {
            pts.push(p);
        }
    };
    for edge in edges {
        match edge {
            LatheEdge::Line { a, b } => {
                let pa = (a[0], a[1]);
                let pb = (b[0], b[1]);
                if pts.is_empty() {
                    pts.push(pa);
                }
                if pts.last() != Some(&pb) {
                    pts.push(pb);
                    geoms.push(EdgeGeom::Line);
                }
            }
            LatheEdge::Spline { points, .. } => {
                // The revolve is built from straight chords between the
                // recorded samples (the same faceting as the 32-step ring),
                // so each chord is a Line carrier. Tagging it Spline claimed
                // a spline surface this leaf never builds, and R2 then asked
                // for a rational net no face of the leaf can use.
                chorded += 1;
                for p in points {
                    let before = pts.len();
                    push(&mut pts, (p[0], p[1]));
                    if pts.len() > before && pts.len() >= 2 {
                        geoms.push(EdgeGeom::Line);
                    }
                }
            }
            LatheEdge::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                // Chorded at the ring's angular density, like the spline
                // samples: each chord is a Line carrier of this faceted leaf.
                arcs += 1;
                let samples =
                    crate::bd_bridge::lathe_arc_samples(*center, *radius, *start_angle, *end_angle);
                for p in samples {
                    let before = pts.len();
                    push(&mut pts, (p[0], p[1]));
                    if pts.len() > before && pts.len() >= 2 {
                        geoms.push(EdgeGeom::Line);
                    }
                }
            }
        }
    }
    if chorded > 0 {
        truck_shapeops::boolean::witness::event_by("leaf", "lathe_spline_chorded", chorded);
        // @witness(leaf.lathe_spline_chorded)
    }
    if arcs > 0 {
        truck_shapeops::boolean::witness::event_by("leaf", "lathe_arc_chorded", arcs);
        // @witness(leaf.lathe_arc_chorded)
    }
    if pts.len() >= 2 && pts.first() == pts.last() {
        pts.pop();
        let _ = geoms.pop();
    }
    // Realign the carrier tags to one per segment (a mixed contour is padded
    // with the last authored carrier class rather than dropped).
    if geoms.len() < pts.len() {
        let fallback = geoms.last().copied().unwrap_or(EdgeGeom::Line);
        while geoms.len() < pts.len() {
            geoms.push(fallback);
        }
    }
    geoms.truncate(pts.len());
    if pts.iter().any(|p| p.0 < 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "lathe profile has a negative radius",
        ));
    }
    Ok((pts, geoms))
}

/// The smooth volume of a solid of revolution of a profile over `arc_deg`
/// degrees (Pappus's centroid theorem).
fn revolve_volume(poly: &[(f64, f64)], arc_deg: f64) -> f64 {
    let (rc, _) = area_centroid(poly);
    let area = unsigned_area(poly);
    let theta = arc_deg.to_radians();
    theta * rc * area
}

fn unsigned_area(poly: &[(f64, f64)]) -> f64 {
    let n = poly.len();
    let mut a = 0.0;
    for i in 0..n {
        let (x0, y0) = poly[i];
        let (x1, y1) = poly[(i + 1) % n];
        a += x0 * y1 - x1 * y0;
    }
    (a * 0.5).abs()
}

/// The area centroid radius `(r, z)` of a closed polyline.
fn area_centroid(poly: &[(f64, f64)]) -> (f64, f64) {
    let n = poly.len();
    let mut a = 0.0;
    let mut cx = 0.0;
    let mut cz = 0.0;
    for i in 0..n {
        let (x0, z0) = poly[i];
        let (x1, z1) = poly[(i + 1) % n];
        let cross = x0 * z1 - x1 * z0;
        a += cross;
        cx += (x0 + x1) * cross;
        cz += (z0 + z1) * cross;
    }
    if a.abs() <= f64::MIN_POSITIVE {
        return poly.first().copied().unwrap_or((0.0, 0.0));
    }
    (cx / (3.0 * a), cz / (3.0 * a))
}

/// Even-odd point-in-polygon on a closed 2-D polyline.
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

#[cfg(test)]
mod tests {
    use super::*;
    use truck_epistemics::realize::ClaimVerdict;

    trait TestExpect<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T;
    }

    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Some(v) => v,
                None => panic!("{msg}"),
            }
        }
    }

    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }
    fn line(a: [f64; 2], b: [f64; 2]) -> LatheEdge {
        LatheEdge::Line { a, b }
    }

    fn rectangle() -> Vec<LatheEdge> {
        vec![
            line([1.0, -1.0], [1.0, 1.0]),
            line([1.0, 1.0], [0.0, 1.0]),
            line([0.0, 1.0], [0.0, -1.0]),
            line([0.0, -1.0], [1.0, -1.0]),
        ]
    }

    #[test]
    fn a_full_rectangle_lathe_is_a_cylinder() {
        let spec = SolidSpec::Lathe {
            profile: rectangle(),
            arc_deg: 360.0,
            start_deg: 0.0,
        };
        let b = build(&spec).must("lathe builds");
        assert_eq!(b.chi, 2);
        assert!(b.k.validate().is_ok());
        let v = b.k.signed_volume();
        assert!((b.volume[0]..=b.volume[1]).contains(&v));
        assert_eq!(contains(&spec, [0.0, 0.0, 0.0]), Some(true));
        assert_eq!(contains(&spec, [0.0, 0.0, 5.0]), Some(false));
    }

    #[test]
    fn a_partial_wedge_is_closed_with_two_caps() {
        let spec = SolidSpec::Lathe {
            profile: rectangle(),
            arc_deg: 90.0,
            start_deg: 0.0,
        };
        let b = build(&spec).must("wedge builds");
        assert!(b.k.validate().is_ok());
        let v = b.k.signed_volume();
        assert!(v > 0.0);
        assert!((b.volume[0]..=b.volume[1]).contains(&v), "wedge volume {v}");
        assert_eq!(contains(&spec, [0.5, 0.0, 0.0]), Some(true));
        assert_eq!(contains(&spec, [-0.5, 0.0, 0.0]), Some(false));
    }

    #[test]
    fn a_section_lathe_with_a_hole_subtracts_the_void() {
        let hole = vec![
            line([0.2, -0.5], [0.2, 0.5]),
            line([0.2, 0.5], [0.0, 0.5]),
            line([0.0, 0.5], [0.0, -0.5]),
            line([0.0, -0.5], [0.2, -0.5]),
        ];
        let spec = SolidSpec::SectionLathe {
            profile: rectangle(),
            holes: vec![hole],
            arc_deg: 360.0,
            start_deg: 0.0,
        };
        let b = build(&spec).must("section lathe builds");
        assert!(b.k.validate().is_ok());
        assert_eq!(contains(&spec, [0.1, 0.0, 0.0]), Some(false));
        assert_eq!(contains(&spec, [0.6, 0.0, 0.0]), Some(true));
    }

    #[test]
    fn the_checker_proves_a_clean_lathe() {
        use crate::csg::{Placement, Recipe};
        let recipe = Recipe::Solid(SolidSpec::Lathe {
            profile: rectangle(),
            arc_deg: 360.0,
            start_deg: 0.0,
        });
        let place: Placement = serde_json::from_value(serde_json::json!({
            "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                           [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "det_sign": 1
        }))
        .must("identity placement");
        let leaf = super::super::build_leaf(&recipe, &place).must("leaf builds");
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
    }
}
