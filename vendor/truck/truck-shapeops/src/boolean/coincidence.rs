//! Identity by construction, step 0: the coincidence classes of the built
//! leaves, read from the authored geometry R1 produced (before any root,
//! march or arrangement).
//!
//! - Vertex classes: authored vertices of different leaves at one point to
//!   rounding (`SAME_POINT`, the amended S9a rule; graded Snapped).
//! - Face classes: planar faces of different leaves on one plane with
//!   overlapping boxes (the coplanar tag), and faces whose loops coincide
//!   vertex for vertex (duplicate patches, planar or not).
//! - Collinear edge pairs: authored edges of different leaves on one line
//!   whose segments overlap (an endpoint of one lies on the other).
//!
//! This module only computes and reports; nothing reads it to decide yet.

use super::nary::LeafSolid;
use std::collections::{BTreeMap, BTreeSet};

/// Rounding-level coincidence (mm): the amended S9a rule (exported for
/// legacy callers; `coincidence` uses `incidence` translation-invariant bands).
pub const SAME_POINT: f64 = super::incidence::SAME_POINT;

type P = [f64; 3];
/// (leaf, face).
pub type FaceKey = (usize, u32);
/// (leaf, lo vertex, hi vertex), lo < hi.
pub type EdgeKey = (usize, usize, usize);

/// The coincidence classes of a set of built leaves.
#[derive(Debug, Default)]
pub struct Coincidence {
    /// Nontrivial vertex classes: each a sorted list of (leaf, vertex).
    pub vertex_classes: Vec<Vec<(usize, usize)>>,
    /// Nontrivial face classes: each a sorted list of faces of >= 2 leaves.
    pub face_classes: Vec<Vec<FaceKey>>,
    /// How each face class was found: true = duplicate loop, false = coplanar.
    pub face_class_duplicate: Vec<bool>,
    /// Collinear overlapping edge pairs (sorted).
    pub collinear: BTreeSet<(EdgeKey, EdgeKey)>,
}

fn dist(a: P, b: P) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub(super) fn find(parent: &mut [usize], mut i: usize) -> usize {
    while let Some(&p) = parent.get(i) {
        if p == i {
            break;
        }
        let gp = parent.get(p).copied().unwrap_or(p);
        if let Some(slot) = parent.get_mut(i) {
            *slot = gp;
        }
        i = gp;
    }
    i
}

pub(super) fn union(parent: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (find(parent, a), find(parent, b));
    if ra != rb {
        if let Some(slot) = parent.get_mut(ra.max(rb)) {
            *slot = ra.min(rb);
        }
    }
}

/// Distance of `p` from segment `a`-`b`, and its parameter along it.
fn point_segment(p: P, a: P, b: P) -> (f64, f64) {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    if len2.is_nan() || len2 <= 0.0 {
        return (dist(p, a), 0.0);
    }
    let t = (ab[0] * ap[0] + ab[1] * ap[1] + ab[2] * ap[2]) / len2;
    let tc = t.clamp(0.0, 1.0);
    let q = [a[0] + tc * ab[0], a[1] + tc * ab[1], a[2] + tc * ab[2]];
    (dist(p, q), t)
}

/// Computes the classes from the leaves' authored geometry; `coplanar` is
/// the coplanar face tag (`float_cover::coplanar_face_pairs`).
pub fn coincidence(leaves: &[LeafSolid], coplanar: &BTreeSet<(FaceKey, FaceKey)>) -> Coincidence {
    super::incidence::with_leaves_extent(leaves, || coincidence_inner(leaves, coplanar))
}

fn coincidence_band(points: &[[f64; 3]]) -> f64 {
    super::incidence::InputUncertainty::from_tau_in(SAME_POINT)
        .capped_by_feature(SAME_POINT, SAME_POINT)
        .max(super::incidence::ArithmeticBound::of_coords(points).as_f64())
}

fn coincidence_inner(leaves: &[LeafSolid], coplanar: &BTreeSet<(FaceKey, FaceKey)>) -> Coincidence {
    let mut out = Coincidence::default();

    // ---- vertex classes (spatial hash at 4x the rounding radius) ----
    let mut points: Vec<((usize, usize), P)> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for (vertex, p) in leaf.boundary().vertices().iter().enumerate() {
            points.push(((leaf_index, vertex), *p));
        }
    }
    let max_abs = points
        .iter()
        .flat_map(|(_, p)| p.iter())
        .filter(|x| x.is_finite())
        .fold(0.0f64, |m, x| m.max(x.abs()));
    let cell = 4.0
        * super::incidence::InputUncertainty::from_tau_in(SAME_POINT)
            .capped_by_feature(SAME_POINT, SAME_POINT)
            .max(super::incidence::ArithmeticBound::of_magnitude(max_abs).as_f64())
            .max(1.0e-12); // H-3: non-zero spatial cell floor
    let key = |p: P| -> [i64; 3] {
        [
            (p[0] / cell).floor() as i64,
            (p[1] / cell).floor() as i64,
            (p[2] / cell).floor() as i64,
        ]
    };
    let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
    for (index, (_, p)) in points.iter().enumerate() {
        grid.entry(key(*p)).or_default().push(index);
    }
    let mut parent: Vec<usize> = (0..points.len()).collect();
    for (index, ((leaf, _), p)) in points.iter().enumerate() {
        let k = key(*p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else {
                        continue;
                    };
                    for &other in list {
                        if other <= index {
                            continue;
                        }
                        let Some(&((other_leaf, _), q)) = points.get(other) else {
                            continue;
                        };
                        if other_leaf != *leaf && dist(*p, q) <= coincidence_band(&[*p, q]) {
                            union(&mut parent, index, other);
                        }
                    }
                }
            }
        }
    }
    let mut vclass_of: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut groups: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
    for (index, &(key, _)) in points.iter().enumerate() {
        let root = find(&mut parent, index);
        groups.entry(root).or_default().push(key);
        vclass_of.insert(key, root);
    }
    for list in groups.values() {
        if list.len() > 1 {
            out.vertex_classes.push(list.clone());
        }
    }

    // ---- face classes: coplanar pairs + duplicate loops ----
    let mut faces: Vec<FaceKey> = Vec::new();
    let mut face_index: BTreeMap<FaceKey, usize> = BTreeMap::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face in 0..leaf.boundary().faces().len() {
            face_index.insert((leaf_index, face as u32), faces.len());
            faces.push((leaf_index, face as u32));
        }
    }
    let mut fparent: Vec<usize> = (0..faces.len()).collect();
    let mut duplicate_pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (a, b) in coplanar {
        if let (Some(&ia), Some(&ib)) = (face_index.get(a), face_index.get(b)) {
            union(&mut fparent, ia, ib);
        }
    }
    // Duplicate loops: the sorted vertex-class multiset of the loop.
    let mut by_loop: BTreeMap<Vec<usize>, Vec<usize>> = BTreeMap::new();
    for (index, (leaf_index, face)) in faces.iter().enumerate() {
        let Some(leaf) = leaves.get(*leaf_index) else {
            continue;
        };
        let Some(boundary_face) = leaf.boundary().faces().get(*face as usize) else {
            continue;
        };
        let loop_ = boundary_face.loop_();
        let mut classes: Vec<usize> = loop_
            .iter()
            .filter_map(|&v| vclass_of.get(&(*leaf_index, v)).copied())
            .collect();
        if classes.len() != loop_.len() {
            continue;
        }
        classes.sort_unstable();
        by_loop.entry(classes).or_default().push(index);
    }
    for list in by_loop.values() {
        for pair in list.windows(2) {
            let [i0, i1] = *pair else {
                continue;
            };
            if faces.get(i0).map(|f| f.0) != faces.get(i1).map(|f| f.0) {
                union(&mut fparent, i0, i1);
                duplicate_pairs.insert((i0, i1));
            }
        }
    }
    let mut fgroups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for index in 0..faces.len() {
        let root = find(&mut fparent, index);
        fgroups.entry(root).or_default().push(index);
    }
    for list in fgroups.values() {
        if list.len() > 1 {
            let duplicate = list
                .windows(2)
                .any(|pair| matches!(*pair, [a, b] if duplicate_pairs.contains(&(a, b))));
            out.face_classes.push(
                list.iter()
                    .filter_map(|&index| faces.get(index).copied())
                    .collect(),
            );
            out.face_class_duplicate.push(duplicate);
        }
    }

    // ---- collinear overlapping edges ----
    let mut edges: Vec<(EdgeKey, P, P)> = Vec::new();
    let mut seen: BTreeSet<EdgeKey> = BTreeSet::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let vertices = leaf.boundary().vertices();
        for face in leaf.boundary().faces() {
            let loop_ = face.loop_();
            for (&a, &b) in loop_.iter().zip(loop_.iter().cycle().skip(1)) {
                let key = (leaf_index, a.min(b), a.max(b));
                if seen.insert(key) {
                    if let (Some(&pa), Some(&pb)) = (vertices.get(a), vertices.get(b)) {
                        edges.push((key, pa, pb));
                    }
                }
            }
        }
    }
    // Edge grid by bounding box (translation-invariant span).
    let mut total = 0.0f64;
    for (_, a, b) in &edges {
        total += dist(*a, *b);
    }
    let edge_max_abs = edges
        .iter()
        .flat_map(|(_, a, b)| a.iter().chain(b.iter()))
        .filter(|x| x.is_finite())
        .fold(0.0f64, |m, x| m.max(x.abs()));
    let ecell = (total / edges.len().max(1) as f64)
        .max(
            super::incidence::InputUncertainty::from_tau_in(1.0e-3) // H-3: feature-capped cell floor
                .capped_by_feature(1.0e-3, 1.0e-3), // H-3: feature-capped cell floor
        )
        .max(super::incidence::ArithmeticBound::of_magnitude(edge_max_abs).as_f64());
    let ekey = |p: P| -> [i64; 3] {
        [
            (p[0] / ecell).floor() as i64,
            (p[1] / ecell).floor() as i64,
            (p[2] / ecell).floor() as i64,
        ]
    };
    let mut egrid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
    let mut egrid_always: Vec<usize> = Vec::new();
    for (index, (_, a, b)) in edges.iter().enumerate() {
        let (ka, kb) = (ekey(*a), ekey(*b));
        let lo = [ka[0].min(kb[0]), ka[1].min(kb[1]), ka[2].min(kb[2])];
        let hi = [ka[0].max(kb[0]), ka[1].max(kb[1]), ka[2].max(kb[2])];
        let cells = (hi[0] - lo[0] + 1)
            .saturating_mul(hi[1] - lo[1] + 1)
            .saturating_mul(hi[2] - lo[2] + 1);
        if cells > 4096 {
            egrid_always.push(index);
            continue;
        }
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    egrid.entry([x, y, z]).or_default().push(index);
                }
            }
        }
    }
    let unit = |a: P, b: P| {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        [d[0] / n, d[1] / n, d[2] / n]
    };
    for (index, (key, a, b)) in edges.iter().enumerate() {
        let mut candidates: BTreeSet<usize> = egrid_always.iter().copied().collect();
        for p in [a, b] {
            if let Some(list) = egrid.get(&ekey(*p)) {
                candidates.extend(list.iter().copied());
            }
        }
        for other in candidates {
            if other == index {
                continue;
            }
            let Some(&(okey, oa, ob)) = edges.get(other) else {
                continue;
            };
            if okey.0 == key.0 {
                continue;
            }
            let edge_band = coincidence_band(&[*a, *b, oa, ob]);
            // An endpoint of this edge strictly inside the other, and parallel.
            let mut on = false;
            for p in [a, b] {
                let (gap, t) = point_segment(*p, oa, ob);
                let t_edge = 1.0e-9; // H-3: dimensionless edge parameter interior test
                if gap <= edge_band && t > t_edge && t < 1.0 - t_edge {
                    on = true;
                }
            }
            if !on {
                continue;
            }
            let (u, v) = (unit(*a, *b), unit(oa, ob));
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let sin = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
            // Parallel to rounding over the edge's length.
            if sin * dist(*a, *b) <= edge_band * 4.0 {
                out.collinear.insert(((*key).min(okey), (*key).max(okey)));
            }
        }
    }
    out
}

/// LOOK_COINCIDENCE_CENSUS: prints the classes (debug only).
pub fn census(leaves: &[LeafSolid], coplanar: &BTreeSet<(FaceKey, FaceKey)>) {
    let classes = coincidence(leaves, coplanar);
    let duplicates = classes.face_class_duplicate.iter().filter(|d| **d).count();
    eprintln!(
        "COINCENSUS vertex_classes={} face_classes={} (duplicate_loop={} coplanar_only={}) collinear_pairs={}",
        classes.vertex_classes.len(),
        classes.face_classes.len(),
        duplicates,
        classes.face_classes.len() - duplicates,
        classes.collinear.len()
    );
    for (members, duplicate) in classes
        .face_classes
        .iter()
        .zip(&classes.face_class_duplicate)
    {
        eprintln!("COINFACE duplicate={duplicate} members={members:?}");
    }
    for (a, b) in &classes.collinear {
        eprintln!("COINEDGE {a:?} {b:?}");
    }
    for list in &classes.vertex_classes {
        eprintln!("COINVERTEX {list:?}");
    }
}
