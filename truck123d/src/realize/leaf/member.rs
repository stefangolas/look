#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Member leaf family (RZ-22a, absorbing RZ-22e's member half).
//!
//! A member is the plate profile placed by each recorded [`StationFrame`] and
//! ruled through the station chain: consecutive station rings are joined by
//! authored side quads sharing the SAME ring edge objects, and the first and
//! last rings are capped. A smooth (`ruled = false`) member with more than two
//! stations has no landed smooth carrier and refuses typed (never a linear
//! heal).

use truck_epistemics::realize::RefusalKind;

use crate::bd_bridge::{SolidSpec, StationFrame};

use super::{
    AuthoredK, Cause, EdgeGeom, LeafBuilt, P3, earclip, orient_outward, prism::profile_points,
    refuse,
};

/// Builds a Member `K`.
pub(crate) fn build(spec: &SolidSpec) -> Result<LeafBuilt, Cause> {
    match spec {
        SolidSpec::Member {
            profile,
            stations,
            ruled,
        } => member(profile, stations, *ruled),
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
        | SolidSpec::Loft { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. } => Err(refuse(
            RefusalKind::ProfileCollapse,
            "member builder dispatched a non-member recipe",
        )),
    }
}

fn member(
    profile: &[crate::bd_bridge::ProfileEdge],
    stations: &[StationFrame],
    ruled: bool,
) -> Result<LeafBuilt, Cause> {
    if stations.len() < 2 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "member has fewer than two stations",
        ));
    }
    if !ruled && stations.len() > 2 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "smooth multi-station member has no landed carrier",
        ));
    }
    if !stations.iter().all(is_finite) {
        return Err(refuse(
            RefusalKind::NonFinite,
            "member station frame is not finite",
        ));
    }
    let (local, geoms) = profile_points(profile);
    if local.len() < 3 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "member profile has fewer than three points",
        ));
    }
    let q2: Vec<(f64, f64)> = local.iter().map(|p| (p[0], p[1])).collect();

    let mut k = AuthoredK::default();
    let mut rings: Vec<Vec<usize>> = Vec::with_capacity(stations.len());
    for station in stations {
        let ring = local
            .iter()
            .map(|p| k.vertex(place_station(*station, *p)))
            .collect();
        rings.push(ring);
    }
    let m = local.len();
    for w in rings.windows(2) {
        let a = &w[0];
        let b = &w[1];
        for i in 0..m {
            let j = (i + 1) % m;
            k.face(
                &[a[i], a[j], b[j], b[i]],
                &[
                    EdgeGeom::Line,
                    geoms.get(j).copied().unwrap_or(EdgeGeom::Line),
                    EdgeGeom::Line,
                    geoms.get(i).copied().unwrap_or(EdgeGeom::Line),
                ],
            );
        }
    }
    if let Some(first) = rings.first() {
        for tri in earclip(&q2) {
            k.face(
                &[first[tri[0]], first[tri[2]], first[tri[1]]],
                &[EdgeGeom::Line; 3],
            );
        }
    }
    if let Some(last) = rings.last() {
        for tri in earclip(&q2) {
            k.face(
                &[last[tri[0]], last[tri[1]], last[tri[2]]],
                &[EdgeGeom::Line; 3],
            );
        }
    }
    orient_outward(&mut k);

    let s0 = stations[0];
    let s1 = stations[stations.len() - 1];
    let mid = lerp(s0.origin, s1.origin, 0.5);
    let far = [1.0e3, 1.0e3, 1.0e3];
    let length = norm(sub(s1.origin, s0.origin)).max(norm(sub(stations[1].origin, s0.origin)));
    let area = polygon_area(&q2);
    let approx = area * length;
    let probes = vec![mid, far];
    Ok(LeafBuilt {
        k,
        chi: 2,
        volume: [approx * 0.5, approx * 2.0],
        probes,
    })
}

/// The member's own membership predicate: project `p` into the nearest station
/// frame and test the plate profile there.
pub(crate) fn contains(spec: &SolidSpec, p: P3) -> Option<bool> {
    let (profile, stations) = match spec {
        SolidSpec::Member {
            profile, stations, ..
        } => (profile, stations),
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
        | SolidSpec::Loft { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. } => return None,
    };
    if stations.len() < 2 {
        return None;
    }
    let (local, _) = profile_points(profile);
    let q2: Vec<(f64, f64)> = local.iter().map(|x| (x[0], x[1])).collect();
    let mut best = 0usize;
    let mut best_d = f64::INFINITY;
    for (i, s) in stations.iter().enumerate() {
        let d = norm(sub(p, s.origin));
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    let s = stations[best];
    let d = sub(p, s.origin);
    let lx = dot(d, s.x_dir);
    let ly = dot(d, s.y_dir);
    Some(point_in_polygon(&q2, (lx, ly)))
}

/// Places a profile-local point by a station frame (`p -> o + X x + Y y + Z z`).
fn place_station(s: StationFrame, p: P3) -> P3 {
    add(
        s.origin,
        add(
            add(scale(s.x_dir, p[0]), scale(s.y_dir, p[1])),
            scale(s.z_dir, p[2]),
        ),
    )
}

fn is_finite(s: &StationFrame) -> bool {
    s.origin.iter().all(|c| c.is_finite())
        && s.x_dir.iter().all(|c| c.is_finite())
        && s.y_dir.iter().all(|c| c.is_finite())
        && s.z_dir.iter().all(|c| c.is_finite())
}

fn polygon_area(q: &[(f64, f64)]) -> f64 {
    let n = q.len();
    let mut a = 0.0;
    for i in 0..n {
        let (x0, y0) = q[i];
        let (x1, y1) = q[(i + 1) % n];
        a += x0 * y1 - x1 * y0;
    }
    (a * 0.5).abs()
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

fn lerp(a: P3, b: P3, t: f64) -> P3 {
    add(a, scale(sub(b, a), t))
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

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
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

    fn plate() -> Vec<crate::bd_bridge::ProfileEdge> {
        use crate::bd_bridge::ProfileEdge;
        vec![
            ProfileEdge::Line {
                a: [-1.0, -0.5, 0.0],
                b: [1.0, -0.5, 0.0],
            },
            ProfileEdge::Line {
                a: [1.0, -0.5, 0.0],
                b: [1.0, 0.5, 0.0],
            },
            ProfileEdge::Line {
                a: [1.0, 0.5, 0.0],
                b: [-1.0, 0.5, 0.0],
            },
            ProfileEdge::Line {
                a: [-1.0, 0.5, 0.0],
                b: [-1.0, -0.5, 0.0],
            },
        ]
    }

    fn frame(origin: P3) -> StationFrame {
        StationFrame {
            origin,
            x_dir: [1.0, 0.0, 0.0],
            y_dir: [0.0, 1.0, 0.0],
            z_dir: [0.0, 0.0, 1.0],
        }
    }

    #[test]
    fn a_ruled_member_between_two_stations_is_closed() {
        let spec = SolidSpec::Member {
            profile: plate(),
            stations: vec![frame([0.0, 0.0, 0.0]), frame([0.0, 0.0, 4.0])],
            ruled: true,
        };
        let b = build(&spec).must("member builds");
        assert_eq!(b.chi, 2);
        assert!(b.k.validate().is_ok());
        assert_eq!(contains(&spec, [0.0, 0.0, 2.0]), Some(true));
        assert_eq!(contains(&spec, [0.0, 5.0, 2.0]), Some(false));
    }

    #[test]
    fn a_smooth_three_station_member_refuses_typed() {
        let spec = SolidSpec::Member {
            profile: plate(),
            stations: vec![
                frame([0.0, 0.0, 0.0]),
                frame([0.5, 0.0, 2.0]),
                frame([0.0, 0.0, 4.0]),
            ],
            ruled: false,
        };
        assert!(build(&spec).is_err());
    }

    #[test]
    fn the_checker_proves_a_clean_member() {
        use crate::csg::{Placement, Recipe};
        let recipe = Recipe::Solid(SolidSpec::Member {
            profile: plate(),
            stations: vec![frame([0.0, 0.0, 0.0]), frame([0.0, 0.0, 4.0])],
            ruled: true,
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
