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
pub(super) type SeparatedShells = (Vec<[f64; 3]>, Vec<Vec<Vec<usize>>>);

/// Separates the shells of faces given as rings, the outer ring first, then
/// its holes, at a proven line contact. A hole's edges are its face's edges
/// and its vertices its face's vertices; every ring of a face moves to the
/// face's shell.
pub(super) fn separate_faces(
    vertices: &[[f64; 3]],
    faces: &[Vec<&[usize]>],
) -> Option<SeparatedShells> {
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
        let [(f0, _), (f1, _)] = list.as_slice() else {
            continue;
        };
        if f0 == f1 {
            return None;
        }
        super::coincidence::union(&mut parent, *f0, *f1);
    }
    let owners: Vec<_> = (0..faces.len())
        .map(|i| super::coincidence::find(&mut parent, i))
        .collect();
    let mut component_vertices: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (face, rings) in faces.iter().enumerate() {
        let Some(&owner) = owners.get(face) else {
            return None;
        };
        component_vertices
            .entry(owner)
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
            let Some(&owner) = owners.get(face) else {
                return None;
            };
            pieces.entry(owner).or_default().push((face, forward));
        }
        if pieces.values().any(|list| {
            let [a, b] = list.as_slice() else {
                return true;
            };
            a.1 == b.1 || a.0 == b.0
        }) {
            return None;
        }
        let keys: Vec<_> = pieces.keys().copied().collect();
        for (i, &a) in keys.iter().enumerate() {
            let Some(rest) = keys.get(i + 1..) else {
                continue;
            };
            for &b in rest {
                pairs.entry((a, b)).or_insert_with(|| {
                    let candidates = pieces
                        .get(&a)
                        .into_iter()
                        .flatten()
                        .chain(pieces.get(&b).into_iter().flatten())
                        .flat_map(|(face, _)| {
                            faces.get(*face).into_iter().flat_map(|rings| {
                                rings.iter().flat_map(|ring| ring.iter().copied())
                            })
                        })
                        .filter(|v| *v != edge.0 && *v != edge.1)
                        .collect();
                    (edge, candidates)
                });
            }
        }
    }
    for ((a, b), (edge, candidates)) in &pairs {
        let (Some(va), Some(vb)) = (component_vertices.get(a), component_vertices.get(b)) else {
            return None;
        };
        if !line_separated(vertices, *edge, candidates, va, vb) {
            return None;
        }
    }
    let mut indices: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut points = Vec::new();
    let mut out = Vec::with_capacity(faces.len());
    for (face, rings) in faces.iter().enumerate() {
        let Some(&owner) = owners.get(face) else {
            return None;
        };
        let mut new_rings = Vec::with_capacity(rings.len());
        for old in rings {
            let mut new = Vec::with_capacity(old.len());
            for &vertex in *old {
                let Some(&pt) = vertices.get(vertex) else {
                    return None;
                };
                let index = *indices.entry((owner, vertex)).or_insert_with(|| {
                    let index = points.len();
                    points.push(pt);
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
