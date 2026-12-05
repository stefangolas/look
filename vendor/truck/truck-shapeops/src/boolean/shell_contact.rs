//! Separate topological shell incidences at a proven line contact.
//!
//! Shared geometric point identities need not imply one topological edge.
//! We only separate complete, independently closed shells whose intersections
//! lie on a line: two independent supporting planes must separate ALL vertices
//! of each pair. Exact signs over the faceted output prove that no face or
//! volume overlap is being hidden. Open, inseparable or overlapping complexes
//! retain the original refusal. No point is moved and no face is dropped.

use std::collections::{BTreeMap, BTreeSet};
use truck_certified::formal::exact::CertifiedSign;
use truck_certified::formal::implicit::{orient3d, ImplicitPoint};

type Edge = (usize, usize);
type Uses = Vec<(usize, bool)>;

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

pub(super) fn separate(
    vertices: &[[f64; 3]],
    loops: &[&[usize]],
) -> Option<(Vec<[f64; 3]>, Vec<Vec<usize>>)> {
    let faces: Vec<Vec<&[usize]>> = loops.iter().map(|ring| vec![*ring]).collect();
    let (points, separated) = separate_faces(vertices, &faces)?;
    Some((
        points,
        separated
            .into_iter()
            .map(|mut rings| rings.swap_remove(0))
            .collect(),
    ))
}

/// [`separate`] over faces of several rings each, the outer ring first, then
/// its holes. A hole's edges are its face's edges and its vertices its
/// face's vertices; every ring of a face moves to the face's shell.
pub(super) fn separate_faces(
    vertices: &[[f64; 3]],
    faces: &[Vec<&[usize]>],
) -> Option<(Vec<[f64; 3]>, Vec<Vec<Vec<usize>>>)> {
    if faces.is_empty()
        || faces.iter().any(|rings| {
            rings.is_empty()
                || rings
                    .iter()
                    .any(|ring| ring.len() < 3 || ring.iter().any(|&v| v >= vertices.len()))
        })
    {
        return None;
    }
    let mut uses: BTreeMap<Edge, Uses> = BTreeMap::new();
    for (face, rings) in faces.iter().enumerate() {
        for points in rings {
            for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                if a == b {
                    return None;
                }
                uses.entry((a.min(b), a.max(b)))
                    .or_default()
                    .push((face, a < b));
            }
        }
    }
    // A boundary or orientation defect cannot be repaired by separating
    // shells. Only even, balanced over-use can represent contact incidences.
    if !uses.values().any(|list| list.len() > 2)
        || uses.values().any(|list| {
            list.len() < 2 || list.iter().filter(|(_, forward)| *forward).count() * 2 != list.len()
        })
    {
        return None;
    }
    let mut parent: Vec<_> = (0..faces.len()).collect();
    for list in uses.values().filter(|list| list.len() == 2) {
        if list[0].0 == list[1].0 {
            return None;
        }
        let (a, b) = (root(&mut parent, list[0].0), root(&mut parent, list[1].0));
        parent[a.max(b)] = a.min(b);
    }
    let owners: Vec<_> = (0..faces.len()).map(|i| root(&mut parent, i)).collect();
    let mut component_vertices: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (face, rings) in faces.iter().enumerate() {
        component_vertices
            .entry(owners[face])
            .or_default()
            .extend(rings.iter().flat_map(|ring| ring.iter().copied()));
    }
    if component_vertices.len() < 2 {
        return None;
    }
    let mut pairs: BTreeMap<(usize, usize), (Edge, BTreeSet<usize>)> = BTreeMap::new();
    for (&edge, list) in uses.iter().filter(|(_, list)| list.len() > 2) {
        let mut pieces: BTreeMap<usize, Uses> = BTreeMap::new();
        for &(face, forward) in list {
            pieces
                .entry(owners[face])
                .or_default()
                .push((face, forward));
        }
        if pieces
            .values()
            .any(|list| list.len() != 2 || list[0].1 == list[1].1 || list[0].0 == list[1].0)
        {
            return None;
        }
        let keys: Vec<_> = pieces.keys().copied().collect();
        for (i, &a) in keys.iter().enumerate() {
            for &b in &keys[i + 1..] {
                pairs.entry((a, b)).or_insert_with(|| {
                    let candidates = pieces[&a]
                        .iter()
                        .chain(&pieces[&b])
                        .flat_map(|(face, _)| {
                            faces[*face].iter().flat_map(|ring| ring.iter().copied())
                        })
                        .filter(|v| *v != edge.0 && *v != edge.1)
                        .collect();
                    (edge, candidates)
                });
            }
        }
    }
    for ((a, b), (edge, candidates)) in &pairs {
        if !line_separated(
            vertices,
            *edge,
            candidates,
            &component_vertices[a],
            &component_vertices[b],
        ) {
            return None;
        }
    }
    let mut indices: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut points = Vec::new();
    let mut out = Vec::with_capacity(faces.len());
    for (face, rings) in faces.iter().enumerate() {
        let mut new_rings = Vec::with_capacity(rings.len());
        for old in rings {
            let mut new = Vec::with_capacity(old.len());
            for &vertex in *old {
                let index = *indices.entry((owners[face], vertex)).or_insert_with(|| {
                    let index = points.len();
                    points.push(vertices[vertex]);
                    index
                });
                new.push(index);
            }
            new_rings.push(new);
        }
        out.push(new_rings);
    }
    super::witness::event_by("r6", "line_contact_shells_separated", pairs.len() as u64); // @witness(r6.line_contact_shells_separated)
    Some((points, out))
}

fn sign(vertices: &[[f64; 3]], edge: Edge, corner: usize, point: usize) -> Option<CertifiedSign> {
    let e = ImplicitPoint::Explicit;
    orient3d(
        &e(*vertices.get(edge.0)?),
        &e(*vertices.get(edge.1)?),
        &e(*vertices.get(corner)?),
        &e(*vertices.get(point)?),
    )
}

fn side(
    vertices: &[[f64; 3]],
    edge: Edge,
    corner: usize,
    points: &BTreeSet<usize>,
) -> Option<CertifiedSign> {
    let mut side = CertifiedSign::Zero;
    for &point in points {
        let value = sign(vertices, edge, corner, point)?;
        if value == CertifiedSign::Zero {
            continue;
        }
        if side != CertifiedSign::Zero && side != value {
            return None;
        }
        side = value;
    }
    (side != CertifiedSign::Zero).then_some(side)
}

fn line_separated(
    vertices: &[[f64; 3]],
    edge: Edge,
    candidates: &BTreeSet<usize>,
    a: &BTreeSet<usize>,
    b: &BTreeSet<usize>,
) -> bool {
    let mut first = None;
    for &corner in candidates {
        let (Some(left), Some(right)) = (
            side(vertices, edge, corner, a),
            side(vertices, edge, corner, b),
        ) else {
            continue;
        };
        if left == right {
            continue;
        }
        if let Some(previous) = first {
            if matches!(
                sign(vertices, edge, previous, corner),
                Some(CertifiedSign::Positive | CertifiedSign::Negative)
            ) {
                return true;
            }
        } else {
            first = Some(corner);
        }
    }
    false
}
