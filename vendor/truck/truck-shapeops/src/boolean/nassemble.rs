#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R6-assemble: the result assembly and homology gate (`realize.yaml`, S10).
//!
//! RZ-38 lands the body. The kept fragments are welded by their recorded
//! 1-cell identities (never a coordinate tolerance): a vertex is the pair
//! `(owning leaf, authored identity)`, so fragments of one leaf share exactly
//! the vertices R3 said they share, and two different identities can never be
//! interned into one by proximity.
//!
//! The assembled boundary is minted by [`LeafBoundary::from_parts`], whose
//! incidence audit re-proves that every undirected 1-cell is used exactly twice
//! with opposite orientation; the assembled complex is then handed to the
//! landed chi/homology gate (`gates/homology.rs`). A boundary that is not
//! closed, manifold and oriented - or whose homology profile is not one closed
//! orientable surface - refuses typed as `AssemblyNonManifold`, never as an
//! annotated pass.
//!
//! RZ-40 de-branching: assembly consumes only the carrier-agnostic
//! `Fragments`/`Selected` seam values and never matches on a surface kind, so
//! a spline trace cannot be refused here for being spline (the E7 defect).

use std::collections::BTreeMap;

use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};
use truck_topology::{Edge, Face, Shell, Vertex, Wire};

use super::nary::FaceProvenance;
use super::nary::{assembled_carriers, carrier_tag, Fragments, LeafBoundary, Realized, Selected};

/// The closed, manifold, oriented result assembled from kept fragments.
///
/// The result boundary is the kept fragments' sub-loops welded by their
/// 1-cell identities; the provenance rows are index-aligned with the assembled
/// result faces.
// @theorem S10
pub fn nary_assemble(fragments: &Fragments, selected: &Selected) -> Result<Realized, Cause> {
    if selected.len() != fragments.len() {
        return Err(assembly_error(format!(
            "selection length {} does not match fragment count {}",
            selected.len(),
            fragments.len()
        )));
    }

    let mut indices: BTreeMap<(usize, u64), usize> = BTreeMap::new();
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    let mut faces: Vec<(Vec<usize>, Vec<super::nary::CarrierClass>)> = Vec::new();
    let mut provenance: Vec<FaceProvenance> = Vec::new();

    for (index, flip) in selected.kept() {
        let Some(fragment) = fragments.get(index) else {
            return Err(assembly_error(format!(
                "selection names fragment {index}, which does not exist"
            )));
        };
        let Some(geometry) = fragment.geometry() else {
            return Err(assembly_error(format!(
                "kept fragment {index} carries no R3 geometry"
            )));
        };
        let source = geometry.provenance();
        let leaf = source.leaf();
        let ids = geometry.ids();
        let coordinates = geometry.vertices();
        for loop_ in geometry.loops() {
            let mut mapped: Vec<usize> = Vec::with_capacity(loop_.len());
            for &local in loop_ {
                let (Some(&identity), Some(&coordinate)) = (ids.get(local), coordinates.get(local))
                else {
                    return Err(assembly_error(format!(
                        "kept fragment {index} names an out-of-range sub-vertex"
                    )));
                };
                let key = (leaf, identity);
                match indices.get(&key).copied() {
                    Some(global) => {
                        let Some(existing) = vertices.get(global) else {
                            return Err(assembly_error(format!(
                                "kept fragment {index} maps to an absent global vertex"
                            )));
                        };
                        if !same_point(*existing, coordinate) {
                            return Err(assembly_error(format!(
                                "identity {:?} carries two different coordinates",
                                key
                            )));
                        }
                    }
                    None => {
                        let global = vertices.len();
                        indices.insert(key, global);
                        vertices.push(coordinate);
                    }
                }
                let Some(global) = indices.get(&key).copied() else {
                    return Err(assembly_error(format!(
                        "kept fragment {index} failed to intern its vertex identity"
                    )));
                };
                mapped.push(global);
            }
            if flip {
                mapped.reverse();
            }
            let carriers = assembled_carriers(mapped.len());
            let result_face = u32::try_from(faces.len()).unwrap_or(u32::MAX);
            faces.push((mapped, carriers));
            provenance.push(FaceProvenance::new(result_face, leaf, source.face()));
        }
    }

    if faces.is_empty() {
        return Err(assembly_error(
            "the kept set is empty: there is no closed result boundary",
        ));
    }

    let Some(boundary) = LeafBoundary::from_parts(vertices, faces) else {
        return Err(assembly_error(
            "the kept fragments do not form a closed, consistently oriented boundary",
        ));
    };
    if !homology_passes(&boundary) {
        return Err(assembly_error(
            "the assembled complex fails the chi/homology gate",
        ));
    }
    let witness = assembly_witness(&boundary, &provenance);
    Ok(Realized::from_assembly(witness, boundary, provenance))
}

/// Whether the assembled boundary clears the landed chi/homology gate.
///
/// The gate consumes a `Shell`; the assembly builds the same finite complex
/// with shared edge objects (so the gate sees each 1-cell once, not once per
/// incident face) and the boundary's own vertex identities.
fn homology_passes(boundary: &LeafBoundary) -> bool {
    let vertices: Vec<Vertex<[f64; 3]>> = boundary
        .vertices()
        .iter()
        .copied()
        .map(Vertex::new)
        .collect();
    let mut edges: BTreeMap<(usize, usize), Edge<[f64; 3], ()>> = BTreeMap::new();
    let mut shell: Shell<[f64; 3], (), ()> = Shell::new();
    for face in boundary.faces() {
        let loop_ = face.loop_();
        let count = loop_.len();
        let mut wire_edges: Vec<Edge<[f64; 3], ()>> = Vec::with_capacity(count);
        let mut step = 0usize;
        while step < count {
            let (Some(&from), Some(&to)) = (loop_.get(step), loop_.get((step + 1) % count)) else {
                return false;
            };
            let key = if from <= to { (from, to) } else { (to, from) };
            let (Some(low), Some(high)) = (vertices.get(key.0), vertices.get(key.1)) else {
                return false;
            };
            let base = edges
                .entry(key)
                .or_insert_with(|| Edge::new_unchecked(low, high, ()));
            let mut edge = base.clone();
            if from > to {
                edge.invert();
            }
            wire_edges.push(edge);
            step += 1;
        }
        shell.push(Face::new_unchecked(vec![Wire::from(wire_edges)], ()));
    }
    crate::gates::homology::chi_homology_gate(&shell).is_ok()
}

/// The stable FNV-1a witness of the assembled boundary and its provenance.
fn assembly_witness(boundary: &LeafBoundary, provenance: &[FaceProvenance]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut byte = |value: u8| {
        hash ^= value as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    for vertex in boundary.vertices() {
        for coordinate in vertex {
            for part in coordinate.to_bits().to_le_bytes() {
                byte(part);
            }
        }
    }
    for face in boundary.faces() {
        for &index in face.loop_() {
            for part in (index as u64).to_le_bytes() {
                byte(part);
            }
        }
        for &carrier in face.carriers() {
            byte(carrier_tag(carrier));
        }
    }
    for row in provenance {
        for part in row.result_face().to_le_bytes() {
            byte(part);
        }
        for part in (row.source_leaf() as u64).to_le_bytes() {
            byte(part);
        }
        for part in row.source_face().to_le_bytes() {
            byte(part);
        }
    }
    hash
}

/// Exact bit equality of two authored coordinates (no tolerance interning).
fn same_point(left: [f64; 3], right: [f64; 3]) -> bool {
    left.iter()
        .zip(right.iter())
        .all(|(a, b)| a.to_bits() == b.to_bits())
}

/// The typed assembly refusal (R6, §6.3 kind 6).
fn assembly_error(detail: impl Into<String>) -> Cause {
    Cause::Local {
        backing: Backing::Disproven,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("R6-assemble".to_string()),
            predicate: Some(detail.into()),
            ..Evidence::default()
        },
        partial: None,
    }
}

#[cfg(test)]
mod tests {
    use truck_epistemics::realize::CauseInfo;

    use super::super::boolfn::Signature;
    use super::super::nary::{FaceRef, FragmentGeometry};
    use super::super::select::{Fragment, Fragments};
    use super::super::FragmentDecision;
    use super::nary_assemble;

    fn selected(decisions: &[FragmentDecision]) -> super::super::nary::Selected {
        super::super::nary::Selected::new(decisions.to_vec())
    }

    fn certified_fragment(
        leaf: usize,
        face: u32,
        coords: &[[f64; 3]],
        loop_: &[usize],
        ids: &[u64],
    ) -> Fragment {
        let geometry = FragmentGeometry::from_parts(
            FaceRef::new(leaf, face),
            0,
            coords.to_vec(),
            vec![loop_.to_vec()],
            ids.to_vec(),
        )
        .expect("an audited cell geometry");
        Fragment::certified(Signature::from_bits(&[true]), geometry)
    }

    #[test]
    fn a_kept_closed_tetra_assembles_with_its_provenance() {
        let coords = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let faces = [
            (vec![0, 2, 1], 0u32),
            (vec![0, 1, 3], 1),
            (vec![1, 2, 3], 2),
            (vec![2, 0, 3], 3),
        ];
        let fragments = Fragments::new(
            faces
                .iter()
                .map(|(loop_, face)| certified_fragment(0, *face, &coords, loop_, &[0, 1, 2, 3]))
                .collect(),
        );
        let kept = [FragmentDecision::Keep { flip: false }; 4];
        let realized = nary_assemble(&fragments, &selected(&kept)).expect("a closed tetra");
        assert!(realized.assembled().is_some());
        assert_eq!(realized.provenance().len(), 4);
        assert!(realized
            .provenance()
            .iter()
            .all(|row| row.source_leaf() == 0));
    }

    #[test]
    fn dropping_a_face_refuses_as_non_manifold() {
        let coords = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let faces = [
            (vec![0, 2, 1], 0u32),
            (vec![0, 1, 3], 1),
            (vec![1, 2, 3], 2),
            (vec![2, 0, 3], 3),
        ];
        let fragments = Fragments::new(
            faces
                .iter()
                .map(|(loop_, face)| certified_fragment(0, *face, &coords, loop_, &[0, 1, 2, 3]))
                .collect(),
        );
        let kept = [
            FragmentDecision::Keep { flip: false },
            FragmentDecision::Keep { flip: false },
            FragmentDecision::Keep { flip: false },
            FragmentDecision::Discard,
        ];
        let cause = nary_assemble(&fragments, &selected(&kept)).expect_err("an open shell");
        assert_eq!(
            cause.kind(),
            truck_epistemics::realize::RefusalKind::AssemblyNonManifold
        );
    }
}
