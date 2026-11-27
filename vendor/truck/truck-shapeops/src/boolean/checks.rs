#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing
)]

//! The independent postcondition checkers for the CSG realization stages
//! (G2). A checker recomputes the stage's `post` from the seam inputs alone;
//! it never calls the stage it checks, so a shared bug cannot hide.
//!
//! The R5 checker is [`check_selected`] (T2): it re-evaluates the Boolean
//! function on both side signatures of every fragment and requires the kept
//! fragments to straddle the result boundary, the dropped ones not to, and
//! the kept orientations to point toward the empty side. Its engine is the
//! exhaustive property test below, which compares the R5 rule against
//! brute-force set semantics over every Boolean function of up to four
//! leaves.
//!
//! The R3 checker is [`check_fragments`] (S9): it re-reads the split's
//! geometry-carrying fragments and requires every 1-cell to be used exactly
//! twice, once in each direction, within each owning leaf — the exact gluing
//! invariant (D7, never a tolerance).

use std::collections::{BTreeMap, BTreeSet};

use truck_topology::{Edge, Face, Shell, Vertex, Wire};

use super::boolfn::{BoolFn, Signature};
use super::nary::{
    Contacts, FragmentGeometry, IntersectionCover, LeafBoundary, LeafSolid, PairOutcome, Realized,
};
use super::select::{Fragments, Selected, Signatures};
use super::FragmentDecision;

/// A violation of T2's postcondition on the R5 selection stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionError {
    /// The decision list length disagrees with the fragment count.
    Length {
        /// The number of fragments supplied.
        fragments: usize,
        /// The number of decisions supplied.
        selected: usize,
    },
    /// A kept fragment whose two side signatures evaluate equal.
    KeptWithoutStraddle {
        /// The offending fragment index.
        fragment: usize,
    },
    /// A dropped fragment whose two side signatures evaluate different.
    DroppedWithStraddle {
        /// The offending fragment index.
        fragment: usize,
    },
    /// A kept fragment oriented toward the material side instead of `f = 0`.
    WrongOrientation {
        /// The offending fragment index.
        fragment: usize,
    },
}

/// T2's postcondition, checked independently of [`super::select::nary_select`]:
/// every kept fragment has `f(σ⁻) ≠ f(σ⁺)` and points toward the empty side;
/// every dropped fragment has `f(σ⁻) = f(σ⁺)`. A fragment with no supplied
/// witness is skipped (the rule's total fallback is `Discard`).
// @check T2
pub fn check_selected(
    f: &BoolFn,
    fragments: &Fragments,
    signatures: &Signatures,
    selected: &Selected,
) -> Result<(), SelectionError> {
    if selected.len() != fragments.len() {
        return Err(SelectionError::Length {
            fragments: fragments.len(),
            selected: selected.len(),
        });
    }
    for index in 0..fragments.len() {
        let signature = match signatures.get(index) {
            Some(signature) => signature,
            None => continue,
        };
        let minus = f.eval(signature.minus());
        let plus = f.eval(signature.plus());
        match selected.get(index) {
            Some(FragmentDecision::Keep { flip }) => {
                if minus == plus {
                    return Err(SelectionError::KeptWithoutStraddle { fragment: index });
                }
                let outward_material = if flip { minus } else { plus };
                if outward_material {
                    return Err(SelectionError::WrongOrientation { fragment: index });
                }
            }
            Some(FragmentDecision::Discard) => {
                if minus != plus {
                    return Err(SelectionError::DroppedWithStraddle { fragment: index });
                }
            }
            None => {
                return Err(SelectionError::Length {
                    fragments: fragments.len(),
                    selected: selected.len(),
                })
            }
        }
    }
    Ok(())
}

/// A violation of R3's split postcondition (S9): the fragments must carry the
/// clipped geometry R3 produced and, within each leaf, must glue —
/// every undirected 1-cell used exactly twice, once in each direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FragmentError {
    /// A fragment carries no geometry (R3 must attach it).
    MissingGeometry {
        /// The offending fragment index.
        fragment: usize,
    },
    /// A fragment loop is degenerate (fewer than three half-edges) or names an
    /// out-of-range vertex / identity index.
    DegenerateLoop {
        /// The offending fragment index.
        fragment: usize,
        /// The offending loop index within the fragment.
        loop_index: usize,
    },
    /// Within one leaf, an undirected 1-cell is used once, more than twice, or
    /// twice in the same direction: the fragments do not glue.
    NonGluingEdge {
        /// The owning leaf index.
        leaf: usize,
        /// The lower endpoint identity of the 1-cell.
        from: u64,
        /// The higher endpoint identity of the 1-cell.
        to: u64,
    },
    /// A certified regular cell of the retained cover has no materialized
    /// fragment: the split did not partition the certified cell.
    MissingCell {
        /// The leaf of the certified cell.
        leaf: usize,
        /// The face of the certified cell.
        face: u32,
    },
    /// A fragment's geometry is not its certified cell's boundary geometry:
    /// the fragment does not carry the cell's boundary segments.
    CellMismatch {
        /// The offending fragment index.
        fragment: usize,
    },
}

/// R3's split postcondition (S9), checked independently of
/// [`super::nsplit::nary_split`]: every fragment carries audited geometry
/// (finite sub-vertices, closed loops of at least three in-range vertices, a
/// pairwise-distinct 1-cell identity), and within each owning leaf every
/// undirected 1-cell is used exactly twice with opposite orientation — the
/// gluing invariant (D7, never a tolerance). The edge scan is ordered by a
/// `BTreeMap`, so the first reported violation is deterministic.
// @check check_fragments
pub fn check_fragments(fragments: &Fragments) -> Result<(), FragmentError> {
    let mut uses: BTreeMap<(usize, u64, u64), (u32, u32)> = BTreeMap::new();
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            return Err(FragmentError::MissingGeometry { fragment: index });
        };
        let vertices = geometry.vertices();
        let ids = geometry.ids();
        let leaf = geometry.provenance().leaf();
        for (loop_index, loop_) in geometry.loops().iter().enumerate() {
            if loop_.len() < 3 {
                return Err(FragmentError::DegenerateLoop {
                    fragment: index,
                    loop_index,
                });
            }
            let n = loop_.len();
            for k in 0..n {
                let (Some(&ia), Some(&ib)) = (loop_.get(k), loop_.get((k + 1) % n)) else {
                    return Err(FragmentError::DegenerateLoop {
                        fragment: index,
                        loop_index,
                    });
                };
                if ia >= vertices.len() || ib >= vertices.len() {
                    return Err(FragmentError::DegenerateLoop {
                        fragment: index,
                        loop_index,
                    });
                }
                let (Some(&ida), Some(&idb)) = (ids.get(ia), ids.get(ib)) else {
                    return Err(FragmentError::DegenerateLoop {
                        fragment: index,
                        loop_index,
                    });
                };
                if ida == idb {
                    return Err(FragmentError::DegenerateLoop {
                        fragment: index,
                        loop_index,
                    });
                }
                let (key, forward) = if ida <= idb {
                    ((leaf, ida, idb), true)
                } else {
                    ((leaf, idb, ida), false)
                };
                let entry = uses.entry(key).or_insert((0, 0));
                entry.0 += 1;
                if forward {
                    entry.1 += 1;
                }
            }
        }
    }
    for ((leaf, from, to), (count, forward)) in uses {
        if count != 2 || forward != 1 {
            return Err(FragmentError::NonGluingEdge { leaf, from, to });
        }
    }
    if let Some(cover) = fragments.cover() {
        check_fragments_against_cells(fragments, cover)?;
    }
    Ok(())
}

/// The R3/R2 cell contract: every fragment materializes exactly its certified
/// cell's boundary geometry, and a complete cover's every regular cell has a
/// fragment. The cell records (not a re-inferred partition) are the authority.
fn check_fragments_against_cells(
    fragments: &Fragments,
    cover: &IntersectionCover,
) -> Result<(), FragmentError> {
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        let provenance = geometry.provenance();
        let cell = cover
            .regular()
            .iter()
            .find(|cell| cell.leaf() == provenance.leaf() && cell.face() == provenance.face());
        let Some(cell) = cell else {
            if cover.tier() == super::nary::ExhaustivenessTier::Complete {
                return Err(FragmentError::MissingCell {
                    leaf: provenance.leaf(),
                    face: provenance.face(),
                });
            }
            continue;
        };
        if geometry.param() != cell.param()
            || geometry.vertices() != cell.vertices()
            || geometry.loops() != cell.loops()
            || geometry.ids() != cell.ids()
        {
            return Err(FragmentError::CellMismatch { fragment: index });
        }
    }
    if cover.tier() == super::nary::ExhaustivenessTier::Complete {
        for cell in cover.regular() {
            let present = fragments.fragments().iter().any(|fragment| {
                fragment.geometry().is_some_and(|geometry| {
                    geometry.provenance().leaf() == cell.leaf()
                        && geometry.provenance().face() == cell.face()
                })
            });
            if !present {
                return Err(FragmentError::MissingCell {
                    leaf: cell.leaf(),
                    face: cell.face(),
                });
            }
        }
    }
    Ok(())
}

/// The R3 split checker under its `realize.yaml` stage name (S9): a thin alias
/// of [`check_fragments`].
// @check check_split
pub fn check_split(fragments: &Fragments) -> Result<(), FragmentError> {
    check_fragments(fragments)
}

/// A violation of T3's postcondition on the R4 classification stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignatureError {
    /// The signature list length disagrees with the fragment count.
    Length {
        /// The number of fragments supplied.
        fragments: usize,
        /// The number of signature pairs supplied.
        signatures: usize,
    },
    /// A fragment carries no geometry, so its side signature cannot be
    /// re-derived.
    MissingGeometry {
        /// The offending fragment index.
        fragment: usize,
    },
    /// The fragment's incident indicator is not the single-leaf bit its
    /// provenance names.
    DegenerateIncident {
        /// The offending fragment index.
        fragment: usize,
        /// The provenance leaf index.
        leaf: usize,
    },
    /// `σ⁻ △ σ⁺` differs from `I(F)` on one bit (the composition contract).
    CompositionMismatch {
        /// The offending fragment index.
        fragment: usize,
        /// The differing signature bit.
        bit: usize,
    },
    /// Adjacent fragments classify different sides: a cycle has nonzero net
    /// flip parity on one bit.
    CycleParityMismatch {
        /// The first fragment of the offending 1-cell adjacency.
        left: usize,
        /// The second fragment of the offending 1-cell adjacency.
        right: usize,
        /// The differing signature bit.
        bit: usize,
    },
}

/// T3's postcondition, checked independently of
/// [`super::nclassify::nary_classify`]: every pair satisfies
/// `σ⁻ △ σ⁺ = I(F)`, every incident indicator is exactly one leaf bit, and
/// every 1-cell adjacency pair carries the same classification on every bit
/// (so every adjacency cycle has zero net flip parity).
// @check check_signatures
pub fn check_signatures(
    fragments: &Fragments,
    signatures: &Signatures,
) -> Result<(), SignatureError> {
    if signatures.len() != fragments.len() {
        return Err(SignatureError::Length {
            fragments: fragments.len(),
            signatures: signatures.len(),
        });
    }
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(signature) = signatures.get(index) else {
            return Err(SignatureError::Length {
                fragments: fragments.len(),
                signatures: signatures.len(),
            });
        };
        let Some(geometry) = fragment.geometry() else {
            return Err(SignatureError::MissingGeometry { fragment: index });
        };
        let incident = fragment.incident();
        let owner = geometry.provenance().leaf();
        let width = incident
            .width()
            .max(signature.minus().width())
            .max(signature.plus().width());
        for bit in 0..width {
            let expected = bit == owner;
            if incident.bit(bit) != expected {
                return Err(SignatureError::DegenerateIncident {
                    fragment: index,
                    leaf: owner,
                });
            }
            if incident.bit(bit) != (signature.minus().bit(bit) ^ signature.plus().bit(bit)) {
                return Err(SignatureError::CompositionMismatch {
                    fragment: index,
                    bit,
                });
            }
        }
    }
    for (left, right) in signature_adjacency(fragments) {
        let (Some(a), Some(b)) = (signatures.get(left), signatures.get(right)) else {
            continue;
        };
        let width = a
            .minus()
            .width()
            .max(a.plus().width())
            .max(b.minus().width())
            .max(b.plus().width());
        for bit in 0..width {
            let minus_equal = a.minus().bit(bit) == b.minus().bit(bit);
            let plus_equal = a.plus().bit(bit) == b.plus().bit(bit);
            if !minus_equal || !plus_equal {
                return Err(SignatureError::CycleParityMismatch { left, right, bit });
            }
        }
    }
    Ok(())
}

/// The fragment adjacency implied by the geometry's 1-cell records (the same
/// undirected identity R3/the split checker uses).
fn signature_adjacency(fragments: &Fragments) -> Vec<(usize, usize)> {
    let mut uses: BTreeMap<(usize, u64, u64), Vec<usize>> = BTreeMap::new();
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        collect_edge_uses(geometry, index, &mut uses);
    }
    let mut pairs = Vec::new();
    for members in uses.values() {
        if let (Some(&left), Some(&right)) = (members.first(), members.get(1)) {
            if members.len() == 2 && left != right {
                pairs.push((left, right));
            }
        }
    }
    pairs
}

/// Accumulate one fragment's directed 1-cell uses under the owning leaf.
fn collect_edge_uses(
    geometry: &FragmentGeometry,
    fragment: usize,
    uses: &mut BTreeMap<(usize, u64, u64), Vec<usize>>,
) {
    let owner = geometry.provenance().leaf();
    for (from, to) in geometry.edges() {
        if from == to {
            continue;
        }
        let key = if from < to {
            (owner, from, to)
        } else {
            (owner, to, from)
        };
        uses.entry(key).or_default().push(fragment);
    }
}

/// A violation of S10's postcondition on the R6 assembly stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RealizedError {
    /// The realized value carries no assembled boundary (identity only).
    MissingAssembly,
    /// An assembled loop is degenerate or names an out-of-range vertex.
    DegenerateLoop {
        /// The offending result face index.
        face: usize,
        /// The offending loop index within the face.
        loop_index: usize,
    },
    /// An undirected 1-cell is not used exactly twice, once in each direction.
    NonGluingEdge {
        /// The lower result-vertex index of the 1-cell.
        from: usize,
        /// The higher result-vertex index of the 1-cell.
        to: usize,
    },
    /// The provenance row count disagrees with the assembled face count.
    ProvenanceLength {
        /// The number of assembled faces.
        faces: usize,
        /// The number of provenance rows.
        rows: usize,
    },
    /// A provenance row names a result face outside the assembled boundary.
    ProvenanceOutOfRange {
        /// The offending provenance row index.
        row: usize,
        /// The named result face.
        face: u32,
    },
    /// Two provenance rows claim the same result face.
    ProvenanceDuplicate {
        /// The duplicated result face.
        face: u32,
    },
    /// The assembled complex fails the chi/homology gate.
    HomologyRejected,
}

/// S10's postcondition, checked independently of
/// [`super::nassemble::nary_assemble`]: the assembled boundary is closed,
/// manifold and oriented (every undirected 1-cell twice, once each way), its
/// provenance is index-aligned with its faces, and the landed chi/homology
/// gate passes on the assembled complex.
// @check check_realized
pub fn check_realized(realized: &Realized) -> Result<(), RealizedError> {
    let Some(boundary) = realized.assembled() else {
        return Err(RealizedError::MissingAssembly);
    };
    check_boundary_gluing(boundary)?;
    check_provenance(realized, boundary)?;
    if !realized_homology_passes(boundary) {
        return Err(RealizedError::HomologyRejected);
    }
    Ok(())
}

/// The closed/manifold/oriented incidence audit over the assembled boundary.
fn check_boundary_gluing(boundary: &LeafBoundary) -> Result<(), RealizedError> {
    let mut uses: BTreeMap<(usize, usize), (u32, u32)> = BTreeMap::new();
    for (face, record) in boundary.faces().iter().enumerate() {
        for (loop_index, loop_) in record.all_loops().enumerate() {
            if loop_.len() < 3 {
                return Err(RealizedError::DegenerateLoop { face, loop_index });
            }
            let count = loop_.len();
            for step in 0..count {
                let (Some(&from), Some(&to)) = (loop_.get(step), loop_.get((step + 1) % count))
                else {
                    return Err(RealizedError::DegenerateLoop { face, loop_index });
                };
                if from >= boundary.vertices().len()
                    || to >= boundary.vertices().len()
                    || from == to
                {
                    return Err(RealizedError::DegenerateLoop { face, loop_index });
                }
                let (key, forward) = if from <= to {
                    ((from, to), true)
                } else {
                    ((to, from), false)
                };
                let entry = uses.entry(key).or_insert((0, 0));
                entry.0 += 1;
                if forward {
                    entry.1 += 1;
                }
            }
        }
    }
    for ((from, to), (count, forward)) in uses {
        if count != 2 || forward != 1 {
            return Err(RealizedError::NonGluingEdge { from, to });
        }
    }
    Ok(())
}

/// The provenance must be exactly one row per assembled result face.
fn check_provenance(realized: &Realized, boundary: &LeafBoundary) -> Result<(), RealizedError> {
    let rows = realized.provenance();
    if rows.len() != boundary.faces().len() {
        return Err(RealizedError::ProvenanceLength {
            faces: boundary.faces().len(),
            rows: rows.len(),
        });
    }
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    for (index, row) in rows.iter().enumerate() {
        let face = row.result_face();
        if face as usize >= boundary.faces().len() {
            return Err(RealizedError::ProvenanceOutOfRange { row: index, face });
        }
        if !seen.insert(face) {
            return Err(RealizedError::ProvenanceDuplicate { face });
        }
    }
    Ok(())
}

/// Whether the assembled complex clears the landed chi/homology gate.
fn realized_homology_passes(boundary: &LeafBoundary) -> bool {
    let vertices: Vec<Vertex<[f64; 3]>> = boundary
        .vertices()
        .iter()
        .copied()
        .map(Vertex::new)
        .collect();
    let mut edges: BTreeMap<(usize, usize), Edge<[f64; 3], ()>> = BTreeMap::new();
    let mut shell: Shell<[f64; 3], (), ()> = Shell::new();
    for record in boundary.faces() {
        let mut wires: Vec<Wire<[f64; 3], ()>> = Vec::with_capacity(1 + record.holes().len());
        for loop_ in record.all_loops() {
            let count = loop_.len();
            let mut wire_edges: Vec<Edge<[f64; 3], ()>> = Vec::with_capacity(count);
            let mut step = 0usize;
            while step < count {
                let (Some(&from), Some(&to)) = (loop_.get(step), loop_.get((step + 1) % count))
                else {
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
            wires.push(Wire::from(wire_edges));
        }
        shell.push(Face::new_unchecked(wires, ()));
    }
    crate::gates::homology::chi_homology_gate(&shell).is_ok()
}

/// A violation of the R2 contact postcondition (S0-S5): every broadphase-
/// overlapping face pair must have a certified trace set, and each certified
/// chart must carry the transverse regular-chart certificate the checker can
/// verify from the seam value alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContactError {
    /// A face reference names a leaf or a face that does not exist.
    FaceOutOfRange {
        /// The offending pair index.
        pair: usize,
        /// The named leaf index.
        leaf: usize,
        /// The named face index within the leaf.
        face: u32,
    },
    /// A pair claims certification but carries no chart.
    EmptyCertifiedSet {
        /// The offending pair index.
        pair: usize,
    },
    /// A certified chart's Jacobian interval does not strictly exclude zero,
    /// so the transverse projection is not certified non-singular.
    SingularChart {
        /// The offending pair index.
        pair: usize,
        /// The offending chart index within the pair.
        chart: usize,
    },
    /// A certified chart's existence-uniqueness witness is not a strict
    /// contraction (`q < 1`).
    NonContractingChart {
        /// The offending pair index.
        pair: usize,
        /// The offending chart index within the pair.
        chart: usize,
    },
    /// A cover cell names a leaf or face that does not exist.
    CellOutOfRange {
        /// The offending cover-cell index.
        cell: usize,
        /// The named leaf index.
        leaf: usize,
        /// The named face index within the leaf.
        face: u32,
    },
    /// A regular leaf's boundary segment list does not close by endpoint
    /// identity (or does not name the recorded loop edges).
    CellBoundaryNotIncident {
        /// The offending regular-leaf index.
        cell: usize,
    },
    /// A regular leaf's chart does not certify interior regularity (singular
    /// Jacobian interval or non-contracting existence witness).
    CellNotCertified {
        /// The offending regular-leaf index.
        cell: usize,
    },
    /// A cover cell carries an empty witness (excluded/singular cells must be
    /// witnessed).
    EmptyCellWitness {
        /// The offending cover-cell index.
        cell: usize,
    },
    /// A `Complete` cover leaves an authored face unclassified: the one
    /// unforgivable failure mode (claiming completeness over an uncertified
    /// leaf).
    UnclassifiedCell {
        /// The unclassified leaf index.
        leaf: usize,
        /// The unclassified face index.
        face: u32,
    },
    /// More than one cover classification names the same authored face.
    DuplicateCell {
        /// The duplicated leaf index.
        leaf: usize,
        /// The duplicated face index.
        face: u32,
    },
}

/// The R2 postcondition (S0-S5), checked independently of
/// [`super::contact::nary_contact`]: every broadphase-overlapping face pair
/// references real faces of the input leaves, each certified pair carries at
/// least one chart with a non-singular transverse Jacobian interval and a
/// strict-contraction existence-uniqueness witness, and a non-certified pair
/// carries its typed unresolved/refused outcome (never silently certified).
// @check check_contacts
pub fn check_contacts(contacts: &Contacts, leaves: &[LeafSolid]) -> Result<(), ContactError> {
    for (pair, contact) in contacts.pairs().iter().enumerate() {
        for reference in [contact.left(), contact.right()] {
            let in_range = match leaves.get(reference.leaf()) {
                Some(leaf) => (reference.face() as usize) < leaf.boundary().faces().len(),
                None => false,
            };
            if !in_range {
                return Err(ContactError::FaceOutOfRange {
                    pair,
                    leaf: reference.leaf(),
                    face: reference.face(),
                });
            }
        }
        match contact.outcome() {
            PairOutcome::Certified(charts) => {
                if charts.is_empty() {
                    return Err(ContactError::EmptyCertifiedSet { pair });
                }
                for (chart, certificate) in charts.iter().enumerate() {
                    let (lo, hi) = certificate.jacobian_interval();
                    let nonsingular = lo.is_finite()
                        && hi.is_finite()
                        && ((lo > 0.0 && hi > 0.0) || (lo < 0.0 && hi < 0.0));
                    if !nonsingular {
                        return Err(ContactError::SingularChart { pair, chart });
                    }
                    if !(certificate.existence().contraction() < 1.0) {
                        return Err(ContactError::NonContractingChart { pair, chart });
                    }
                }
            }
            PairOutcome::Unresolved(_) => {}
            PairOutcome::Refused(_) => {}
        }
    }
    check_cover(contacts.cover(), leaves)?;
    Ok(())
}

/// The cover postcondition (P4.1): every regular leaf is a certified cell
/// (closed identity-incident boundary + a non-singular, contracting chart),
/// every excluded/singular leaf carries its typed witness, and a `Complete`
/// tier classifies every authored face exactly once. The tier is never trusted
/// on its own: `Complete` over an unclassified face is an error.
fn check_cover(cover: &IntersectionCover, leaves: &[LeafSolid]) -> Result<(), ContactError> {
    let mut seen: BTreeMap<(usize, u32), usize> = BTreeMap::new();
    for (cell, regular) in cover.regular().iter().enumerate() {
        check_cell_face(leaves, cell, regular.leaf(), regular.face())?;
        if !regular.boundary_is_incident() {
            return Err(ContactError::CellBoundaryNotIncident { cell });
        }
        let chart = regular.chart();
        let (lo, hi) = chart.jacobian_interval();
        let nonsingular =
            lo.is_finite() && hi.is_finite() && ((lo > 0.0 && hi > 0.0) || (lo < 0.0 && hi < 0.0));
        if !nonsingular || !(chart.existence().contraction() < 1.0) {
            return Err(ContactError::CellNotCertified { cell });
        }
        *seen.entry((regular.leaf(), regular.face())).or_default() += 1;
    }
    for (cell, excluded) in cover.excluded().iter().enumerate() {
        check_cell_face(leaves, cell, excluded.leaf(), excluded.face())?;
        if excluded.witness().stage().is_empty() || excluded.witness().detail().is_empty() {
            return Err(ContactError::EmptyCellWitness { cell });
        }
        *seen.entry((excluded.leaf(), excluded.face())).or_default() += 1;
    }
    for (cell, singular) in cover.singular().iter().enumerate() {
        check_cell_face(leaves, cell, singular.leaf(), singular.face())?;
        if singular.witness().stage().is_empty() || singular.witness().detail().is_empty() {
            return Err(ContactError::EmptyCellWitness { cell });
        }
        *seen.entry((singular.leaf(), singular.face())).or_default() += 1;
    }
    if cover.tier() == super::nary::ExhaustivenessTier::Complete {
        for (leaf_index, leaf) in leaves.iter().enumerate() {
            for face in 0..leaf.boundary().faces().len() {
                match seen.get(&(leaf_index, face as u32)).copied() {
                    None => {
                        return Err(ContactError::UnclassifiedCell {
                            leaf: leaf_index,
                            face: face as u32,
                        })
                    }
                    Some(1) => {}
                    Some(_) => {
                        return Err(ContactError::DuplicateCell {
                            leaf: leaf_index,
                            face: face as u32,
                        })
                    }
                }
            }
        }
    }
    Ok(())
}

/// The cover cell's face reference must name a real face of a real leaf.
fn check_cell_face(
    leaves: &[LeafSolid],
    cell: usize,
    leaf: usize,
    face: u32,
) -> Result<(), ContactError> {
    let in_range = match leaves.get(leaf) {
        Some(leaf) => (face as usize) < leaf.boundary().faces().len(),
        None => false,
    };
    if in_range {
        Ok(())
    } else {
        Err(ContactError::CellOutOfRange { cell, leaf, face })
    }
}

/// T2's hypothesis on one fragment: the two side signatures differ exactly on
/// the incident-leaf indicator `I(F)`, i.e. `σ⁻ △ σ⁺ = I(F)`. This is the
/// partition contract R3/R4 must satisfy; it is exposed so fixtures can be
/// certified well-formed before the rule is exercised on them.
pub fn hypothesis_holds(incident: &Signature, minus: &Signature, plus: &Signature) -> bool {
    let width = incident.width().max(minus.width()).max(plus.width());
    (0..width).all(|k| incident.bit(k) == (minus.bit(k) ^ plus.bit(k)))
}

#[cfg(test)]
mod tests {
    use super::{check_selected, hypothesis_holds, SelectionError};
    use crate::boolean::boolfn::{BoolFn, Expr, Signature};
    use crate::boolean::select::{
        nary_select, Fragment, FragmentSignature, Fragments, Selected, Signatures,
    };
    use crate::boolean::FragmentDecision;

    /// An `n`-bit signature from the little-endian bit mask `mask`.
    fn sig(n: usize, mask: u32) -> Signature {
        let bits: Vec<bool> = (0..n).map(|i| (mask >> i) & 1 == 1).collect();
        Signature::from_bits(&bits)
    }

    /// One minterm over the `n` leaves: the conjunction of literals true on
    /// the truth-table row `row` (`row` bit `i` is leaf `i`'s value).
    fn minterm(n: usize, row: usize) -> Expr {
        let literals = (0..n)
            .map(|i| {
                let var = Expr::Var(i as u32);
                if (row >> i) & 1 == 1 {
                    var
                } else {
                    Expr::Not(Box::new(var))
                }
            })
            .collect();
        Expr::And(literals)
    }

    /// The disjunction of the minterms on `rows` (an empty list is `false`).
    fn or_minterms(n: usize, rows: &[usize]) -> Expr {
        Expr::Or(rows.iter().map(|&row| minterm(n, row)).collect())
    }

    /// The `n`-ary Boolean function with truth table `table`: bit `r`
    /// (for `r` in `0..2^n`) is the function value on the signature whose
    /// little-endian bit mask is `r`. Built as the shorter of the
    /// disjunction of true minterms and the negation of the false ones.
    fn bool_fn(n: usize, table: u64) -> BoolFn {
        let len = 1usize << n;
        let true_rows: Vec<usize> = (0..len).filter(|&r| (table >> r) & 1 == 1).collect();
        let false_rows: Vec<usize> = (0..len).filter(|&r| (table >> r) & 1 == 0).collect();
        if true_rows.len() <= false_rows.len() {
            BoolFn::new(or_minterms(n, &true_rows))
        } else {
            BoolFn::new(Expr::Not(Box::new(or_minterms(n, &false_rows))))
        }
    }

    /// The brute-force set-semantics decision for a fragment whose adjacent
    /// cells are signatures `x` and `y = x △ I(F)`: keep iff the function
    /// straddles, oriented toward the empty side.
    fn brute_force(table: u64, x: usize, y: usize) -> FragmentDecision {
        let in_x = (table >> x) & 1 == 1;
        let in_y = (table >> y) & 1 == 1;
        if in_x != in_y {
            FragmentDecision::Keep { flip: in_y }
        } else {
            FragmentDecision::Discard
        }
    }

    #[test]
    fn nary_select_is_exhaustively_the_set_boundary_for_all_functions_n_le_4() {
        // For every arity n <= 4 and EVERY Boolean function f (all 2^(2^n)
        // truth tables), and every fragment/signature fixture over n leaves
        // (all incident sets I and both base signatures), the rule agrees
        // with brute-force set semantics and its independent checker.
        for n in 0..=4usize {
            let states = 1u32 << n;
            let mut fragment_list = Vec::new();
            let mut signature_list = Vec::new();
            let mut cells: Vec<(usize, usize)> = Vec::new();
            for incident in 0..states {
                for x in 0..states {
                    let y = x ^ incident;
                    fragment_list.push(Fragment::new(sig(n, incident)));
                    signature_list.push(FragmentSignature::new(sig(n, x), sig(n, y)));
                    cells.push((x as usize, y as usize));
                }
            }
            // Every constructed fixture satisfies T2's hypothesis by
            // construction (sigma+ = sigma- xor I(F)).
            for (index, fragment) in fragment_list.iter().enumerate() {
                if let Some(signature) = signature_list.get(index) {
                    assert!(
                        hypothesis_holds(fragment.incident(), signature.minus(), signature.plus()),
                        "n={n} fixture={index}: constructed hypothesis must hold"
                    );
                }
            }
            let fragments = Fragments::new(fragment_list);
            let signatures = Signatures::new(signature_list);

            let functions = 1u64 << states;
            for table in 0..functions {
                let f = bool_fn(n, table);
                let selected = nary_select(&f, &fragments, &signatures);
                for (index, &(x, y)) in cells.iter().enumerate() {
                    assert_eq!(
                        selected.get(index),
                        Some(brute_force(table, x, y)),
                        "n={n} table={table} fixture={index}"
                    );
                }
                assert_eq!(
                    check_selected(&f, &fragments, &signatures, &selected),
                    Ok(()),
                    "n={n} table={table}: independent checker"
                );
            }
        }
    }

    #[test]
    fn adversarial_coincident_and_non_manifold_fixtures_are_decided_by_straddle() {
        // n = 3, function = majority of the three leaves (a genuinely
        // non-manifold contact is a fragment whose incident set spans three
        // leaves). Every fixture's hypothesis holds; the rule keeps exactly
        // the straddling fragments.
        let n = 3usize;
        let mut table = 0u64;
        for r in 0..(1usize << n) {
            let count = (0..n).filter(|&i| (r >> i) & 1 == 1).count();
            if count >= 2 {
                table |= 1u64 << r;
            }
        }
        let f = bool_fn(n, table);

        // Incident sets of size >= 2: coincident-face (|I| = 2) and
        // non-manifold contact (|I| = 3) representatives.
        for incident in [0b011u32, 0b101, 0b110, 0b111] {
            for x in 0..(1u32 << n) {
                let y = x ^ incident;
                let fragments = Fragments::new(vec![Fragment::new(sig(n, incident))]);
                let minus = sig(n, x);
                let plus = sig(n, y);
                assert!(hypothesis_holds(&sig(n, incident), &minus, &plus));
                let signatures = Signatures::new(vec![FragmentSignature::new(minus, plus)]);
                let selected = nary_select(&f, &fragments, &signatures);
                assert_eq!(
                    selected.get(0),
                    Some(brute_force(table, x as usize, y as usize))
                );
                assert_eq!(
                    check_selected(&f, &fragments, &signatures, &selected),
                    Ok(())
                );
            }
        }
    }

    #[test]
    fn internal_walls_and_full_carriers_are_dropped() {
        // An internal wall / full carrier: the two sides agree, so the
        // fragment is dropped whatever the function and incident set.
        let n = 3usize;
        for table in 0..(1u64 << (1usize << n)) {
            let f = bool_fn(n, table);
            // Empty incident set: sigma+ = sigma-.
            let fragments = Fragments::new(vec![Fragment::new(sig(n, 0))]);
            for x in 0..(1u32 << n) {
                let signatures =
                    Signatures::new(vec![FragmentSignature::new(sig(n, x), sig(n, x))]);
                let selected = nary_select(&f, &fragments, &signatures);
                assert_eq!(selected.get(0), Some(FragmentDecision::Discard));
                assert_eq!(
                    check_selected(&f, &fragments, &signatures, &selected),
                    Ok(())
                );
            }
        }
    }

    #[test]
    fn hypothesis_helper_certifies_and_rejects() {
        // The indicator is exactly the symmetric difference of the sides.
        assert!(hypothesis_holds(
            &sig(3, 0b101),
            &sig(3, 0b011),
            &sig(3, 0b110)
        ));
        // A side pair differing where the indicator does not is rejected.
        assert!(!hypothesis_holds(
            &sig(3, 0b001),
            &sig(3, 0b011),
            &sig(3, 0b110)
        ));
    }

    #[test]
    fn checker_rejects_every_violation_class() {
        let f = BoolFn::new(Expr::Or(vec![Expr::Var(0), Expr::Var(1)]));
        let fragments = Fragments::new(vec![Fragment::new(sig(2, 0b01))]);
        // (1,0) is material, (0,0) is void: the true decision is Keep{flip:false}.
        let signatures = Signatures::new(vec![FragmentSignature::new(sig(2, 0b01), sig(2, 0b00))]);

        let wrong_drop = Selected::new(vec![FragmentDecision::Discard]);
        assert_eq!(
            check_selected(&f, &fragments, &signatures, &wrong_drop),
            Err(SelectionError::DroppedWithStraddle { fragment: 0 })
        );

        let wrong_flip = Selected::new(vec![FragmentDecision::Keep { flip: true }]);
        assert_eq!(
            check_selected(&f, &fragments, &signatures, &wrong_flip),
            Err(SelectionError::WrongOrientation { fragment: 0 })
        );

        let wrong_keep = Selected::new(vec![
            FragmentDecision::Keep { flip: false },
            FragmentDecision::Keep { flip: false },
        ]);
        assert_eq!(
            check_selected(&f, &fragments, &signatures, &wrong_keep),
            Err(SelectionError::Length {
                fragments: 1,
                selected: 2
            })
        );

        // An internal wall must not be kept.
        let wall_fragments = Fragments::new(vec![Fragment::new(sig(2, 0))]);
        let wall = Signatures::new(vec![FragmentSignature::new(sig(2, 0b11), sig(2, 0b11))]);
        let wall_kept = Selected::new(vec![FragmentDecision::Keep { flip: false }]);
        assert_eq!(
            check_selected(&f, &wall_fragments, &wall, &wall_kept),
            Err(SelectionError::KeptWithoutStraddle { fragment: 0 })
        );

        // The true decision passes.
        let good = nary_select(&f, &fragments, &signatures);
        assert_eq!(check_selected(&f, &fragments, &signatures, &good), Ok(()));
    }

    /// RZ-40's de-branching observable: the R3-R6 stage sources never match on
    /// a surface kind. R2 is the only stage allowed to read a carrier class
    /// (for residual-family selection); the later stages consume the
    /// carrier-agnostic seam values, so a spline trace takes the same path as
    /// an analytic one and the E7 defect cannot be written here.
    #[test]
    fn r3_to_r6_sources_never_dispatch_on_a_surface_kind() {
        for (name, source) in [
            ("nsplit.rs", include_str!("nsplit.rs")),
            ("nclassify.rs", include_str!("nclassify.rs")),
            ("select.rs", include_str!("select.rs")),
            ("nassemble.rs", include_str!("nassemble.rs")),
        ] {
            for needle in [
                "Surface::",
                "CarrierClass::",
                "SpineFrameSurface",
                "carrier_for",
                "carrier_family",
            ] {
                assert!(
                    !source.contains(needle),
                    "{name} must not dispatch on a surface kind (found {needle:?})"
                );
            }
        }
    }
}
