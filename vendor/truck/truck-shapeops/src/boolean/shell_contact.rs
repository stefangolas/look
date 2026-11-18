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
    if loops.is_empty()
        || loops
            .iter()
            .any(|face| face.len() < 3 || face.iter().any(|&v| v >= vertices.len()))
    {
        return None;
    }
    let mut uses: BTreeMap<Edge, Uses> = BTreeMap::new();
    for (face, points) in loops.iter().enumerate() {
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            if a == b {
                return None;
            }
            uses.entry((a.min(b), a.max(b)))
                .or_default()
                .push((face, a < b));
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
    let mut parent: Vec<_> = (0..loops.len()).collect();
    for list in uses.values().filter(|list| list.len() == 2) {
        if list[0].0 == list[1].0 {
            return None;
        }
        let (a, b) = (root(&mut parent, list[0].0), root(&mut parent, list[1].0));
        parent[a.max(b)] = a.min(b);
    }
    let owners: Vec<_> = (0..loops.len()).map(|i| root(&mut parent, i)).collect();
    let mut component_vertices: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (face, points) in loops.iter().enumerate() {
        component_vertices
            .entry(owners[face])
            .or_default()
            .extend(points.iter().copied());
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
                        .flat_map(|(face, _)| loops[*face].iter().copied())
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
    let mut faces = Vec::with_capacity(loops.len());
    for (face, old) in loops.iter().enumerate() {
        let mut new = Vec::with_capacity(old.len());
        for &vertex in *old {
            let index = *indices.entry((owners[face], vertex)).or_insert_with(|| {
                let index = points.len();
                points.push(vertices[vertex]);
                index
            });
            new.push(index);
        }
        faces.push(new);
    }
    super::witness::event_by("r6", "line_contact_shells_separated", pairs.len() as u64); // @witness(r6.line_contact_shells_separated)
    Some((points, faces))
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
