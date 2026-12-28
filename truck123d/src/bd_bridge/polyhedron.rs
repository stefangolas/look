//! The recorded closed polyhedron (`SolidSpec::Polyhedron`): validation,
//! exact facts and triangles.
//!
//! Every planar face is a convex loop, counter-clockwise seen from outside.
//! The facts are exact for the authored boundary: the volume is the
//! divergence-theorem sum over the fan triangles of each face (a planar
//! convex loop's fan is its own triangulation), the box is the vertex hull.
//! A face bound to a curved carrier (`face_nets`) is exempt from the planar
//! checks; its fan is the chord facet of its authored loop, so the volume and
//! triangles of such a boundary describe the chorded loop, not the carrier.

use std::collections::HashSet;

use super::{FaceNetBinding, Refusal};

/// The relative planarity allowance of a recorded face: the recorder computes
/// face vertices from closed forms, so a face is planar to rounding.
const PLANAR_REL: f64 = 1.0e-9;

/// The scale of a vertex list (its largest coordinate magnitude, at least 1).
fn scale_of(vertices: &[[f64; 3]]) -> f64 {
    vertices
        .iter()
        .flat_map(|v| v.iter())
        .fold(1.0_f64, |m, c| m.max(c.abs()))
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The Newell normal of a loop (twice its vector area).
pub(crate) fn polyhedron_face_normal(vertices: &[[f64; 3]], face: &[usize]) -> [f64; 3] {
    let mut n = [0.0; 3];
    for (k, &i) in face.iter().enumerate() {
        let a = vertices[i];
        let b = vertices[face[(k + 1) % face.len()]];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

/// Validates a recorded polyhedron: indices in range, every face a planar
/// strictly convex loop of at least three distinct vertices, every directed
/// edge used once and its reverse once, and every vertex link one cycle.
/// Returns the Euler characteristic `V - E + F` of the authored boundary.
pub(crate) fn polyhedron_validate(
    vertices: &[[f64; 3]],
    faces: &[Vec<usize>],
) -> Result<i64, String> {
    polyhedron_validate_with_curved(vertices, faces, &std::collections::HashSet::new())
}

/// Validates a recorded closed boundary where faces in `curved_faces` carry
/// explicit curved surface carriers (so only planar faces are checked for
/// planarity and strict planar convexity; topology, edge pairing, single-cycle
/// vertex links, and Euler characteristic are audited across all faces).
pub(crate) fn polyhedron_validate_with_curved(
    vertices: &[[f64; 3]],
    faces: &[Vec<usize>],
    curved_faces: &std::collections::HashSet<usize>,
) -> Result<i64, String> {
    use std::collections::{HashMap, HashSet};
    if vertices.len() < 4 || faces.len() < 4 {
        return Err("a polyhedron needs at least four vertices and four faces".into());
    }
    if vertices
        .iter()
        .flat_map(|v| v.iter())
        .any(|c| !c.is_finite())
    {
        return Err("a polyhedron vertex is not finite".into());
    }
    let tol = PLANAR_REL * scale_of(vertices);
    let mut directed: HashMap<(usize, usize), usize> = HashMap::new();
    let mut corners: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for (fi, face) in faces.iter().enumerate() {
        let m = face.len();
        if m < 3 {
            return Err(format!("face {fi} has fewer than three vertices"));
        }
        if face.iter().any(|&i| i >= vertices.len()) {
            return Err(format!("face {fi} names a vertex out of range"));
        }
        let distinct: HashSet<usize> = face.iter().copied().collect();
        if distinct.len() != m {
            return Err(format!("face {fi} repeats a vertex"));
        }
        if !curved_faces.contains(&fi) {
            let n = polyhedron_face_normal(vertices, face);
            let len = dot3(n, n).sqrt();
            if !(len > 0.0) {
                return Err(format!("face {fi} has zero area"));
            }
            let unit = [n[0] / len, n[1] / len, n[2] / len];
            let p0 = vertices[face[0]];
            for &i in face {
                if dot3(sub3(vertices[i], p0), unit).abs() > tol {
                    return Err(format!("face {fi} is not planar"));
                }
            }
            for k in 0..m {
                let a = vertices[face[k]];
                let b = vertices[face[(k + 1) % m]];
                let c = vertices[face[(k + 2) % m]];
                let turn = dot3(cross3(sub3(b, a), sub3(c, b)), unit);
                if !(turn > 0.0) {
                    return Err(format!("face {fi} is not strictly convex"));
                }
            }
        }
        for k in 0..m {
            let a = face[k];
            let b = face[(k + 1) % m];
            *directed.entry((a, b)).or_insert(0) += 1;
            let prev = face[(k + m - 1) % m];
            corners.entry(a).or_default().push((prev, b));
        }
    }
    for (&(a, b), &count) in &directed {
        if count != 1 {
            return Err(format!("directed edge {a}->{b} is used {count} times"));
        }
        if directed.get(&(b, a)) != Some(&1) {
            return Err(format!("edge {a}-{b} has no opposite use"));
        }
    }
    // Vertex links: the corner (prev, next) pairs around a vertex must chain
    // into exactly one cycle (no pinched vertex).
    for (&v, pairs) in &corners {
        let next: HashMap<usize, usize> = pairs.iter().map(|&(p, n)| (n, p)).collect();
        if next.len() != pairs.len() {
            return Err(format!("vertex {v} has a repeated link edge"));
        }
        let start = pairs[0].1;
        let mut at = start;
        let mut steps = 0;
        loop {
            let Some(&to) = next.get(&at) else {
                return Err(format!("vertex {v} has an open link"));
            };
            at = to;
            steps += 1;
            if at == start || steps > pairs.len() {
                break;
            }
        }
        if at != start || steps != pairs.len() {
            return Err(format!("vertex {v} link is not one cycle"));
        }
    }
    let used: HashSet<usize> = faces.iter().flatten().copied().collect();
    if used.len() != vertices.len() {
        return Err("a polyhedron vertex is used by no face".into());
    }
    let edges = directed.len() / 2;
    Ok(vertices.len() as i64 - edges as i64 + faces.len() as i64)
}

/// The fan triangles of every face, outward-oriented.
pub(crate) fn polyhedron_triangles(vertices: &[[f64; 3]], faces: &[Vec<usize>]) -> Vec<[usize; 3]> {
    let mut out = Vec::new();
    for face in faces {
        for k in 1..face.len().saturating_sub(1) {
            out.push([face[0], face[k], face[k + 1]]);
        }
    }
    let _ = vertices;
    out
}

/// The enclosed volume (divergence theorem over the fan triangles).
pub(crate) fn polyhedron_volume_raw(vertices: &[[f64; 3]], faces: &[Vec<usize>]) -> f64 {
    let mut six_v = 0.0;
    for [a, b, c] in polyhedron_triangles(vertices, faces) {
        six_v += dot3(vertices[a], cross3(vertices[b], vertices[c]));
    }
    six_v / 6.0
}

/// The faces of a recorded boundary that carry a curved surface carrier.
pub(crate) fn curved_face_set(face_nets: &[FaceNetBinding]) -> HashSet<usize> {
    face_nets.iter().map(|bind| bind.face).collect()
}

/// The validated volume of a recorded polyhedron; `curved` names the faces
/// exempt from the planar checks.
pub(crate) fn polyhedron_volume(
    vertices: &[[f64; 3]],
    faces: &[Vec<usize>],
    curved: &HashSet<usize>,
) -> Result<f64, Refusal> {
    polyhedron_validate_with_curved(vertices, faces, curved).map_err(|_| Refusal::Empty)?;
    let v = polyhedron_volume_raw(vertices, faces);
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err(Refusal::Empty)
    }
}

/// The vertex hull of a recorded polyhedron.
pub(crate) fn polyhedron_bbox(vertices: &[[f64; 3]]) -> Result<[[f64; 3]; 2], Refusal> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for v in vertices {
        for k in 0..3 {
            min[k] = min[k].min(v[k]);
            max[k] = max[k].max(v[k]);
        }
    }
    if min.iter().chain(max.iter()).all(|c| c.is_finite()) {
        Ok([min, max])
    } else {
        Err(Refusal::Empty)
    }
}

/// The render triangles of a recorded polyhedron; `curved` names the faces
/// exempt from the planar checks.
pub(crate) fn polyhedron_mesh(
    vertices: &[[f64; 3]],
    faces: &[Vec<usize>],
    curved: &HashSet<usize>,
) -> Result<Vec<[f64; 9]>, Refusal> {
    polyhedron_validate_with_curved(vertices, faces, curved).map_err(|_| Refusal::Empty)?;
    Ok(polyhedron_triangles(vertices, faces)
        .into_iter()
        .map(|[a, b, c]| {
            let (a, b, c) = (vertices[a], vertices[b], vertices[c]);
            [a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn cube() -> (Vec<[f64; 3]>, Vec<Vec<usize>>) {
        let v = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        let f = vec![
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 7],
        ];
        (v, f)
    }

    #[test]
    fn cube_validates_with_unit_volume() {
        let (v, f) = cube();
        assert_eq!(polyhedron_validate(&v, &f), Ok(2));
        let planar = HashSet::new();
        assert!((polyhedron_volume(&v, &f, &planar).must("volume") - 1.0).abs() < 1.0e-15);
    }

    #[test]
    fn a_face_bound_to_a_curved_carrier_meshes_but_an_unbound_one_refuses() {
        // Lift one top corner so the three faces meeting there are no longer planar.
        let (mut v, f) = cube();
        v[6][2] = 1.25;
        let planar = HashSet::new();
        assert!(polyhedron_mesh(&v, &f, &planar).is_err());
        assert!(polyhedron_volume(&v, &f, &planar).is_err());
        // Faces 1 (top), 3 and 4 touch the lifted vertex.
        let binding = |face| FaceNetBinding {
            face,
            net: 0,
            loop_uv: vec![[0.0, 0.0]; 4],
        };
        let curved = curved_face_set(&[binding(1), binding(3), binding(4)]);
        assert_eq!(polyhedron_mesh(&v, &f, &curved).must("mesh").len(), 12);
        let volume = polyhedron_volume(&v, &f, &curved).must("volume");
        // The chorded loops add a wedge above the unit cube.
        assert!(volume > 1.0 && volume < 1.25, "{volume}");
    }

    #[test]
    fn a_flipped_face_and_a_missing_face_refuse() {
        let (v, mut f) = cube();
        f[0].reverse();
        assert!(polyhedron_validate(&v, &f).is_err());
        let (v, mut f) = cube();
        f.pop();
        assert!(polyhedron_validate(&v, &f).is_err());
    }

    #[test]
    fn two_cubes_sharing_only_a_vertex_have_a_pinched_link() {
        let (mut v, mut f) = cube();
        // A second cube whose corner (0,0,0) is the first cube's (1,1,1).
        let base = v.len();
        for p in cube().0.iter().skip(1) {
            v.push([p[0] + 1.0, p[1] + 1.0, p[2] + 1.0]);
        }
        let map = |i: usize| if i == 0 { 6 } else { base + i - 1 };
        for face in cube().1 {
            f.push(face.into_iter().map(map).collect());
        }
        let err = polyhedron_validate(&v, &f).expect_err("pinched");
        assert!(err.contains("link"), "{err}");
    }
}
