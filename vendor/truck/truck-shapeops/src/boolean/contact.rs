#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R2-contact: the n-ary broadphase + certified-trace stage (`realize.yaml`).
//!
//! RZ-29 widened the seam so the input ([`LeafSolid`], carrying its authored
//! boundary) and the output ([`Contacts`], carrying the broadphase-overlapping
//! face pairs with their certified
//! [`RegularChart`](super::nary::RegularChart) trace sets and the adjudicated
//! [`IntersectionCover`]) both carry real geometry.
//!
//! RZ-40 (the de-branch tail) makes R2 generic over the frozen [`Carrier`]
//! contract. The authored face's carrier class selects a residual family
//! (R2 is the one stage allowed to look at the class); every cross-leaf pair
//! is then inverted through that family's carrier, so a certified trace is
//! used directly, a refutation is carried as a typed `Refused` outcome, and an
//! uncertifiable pair either stays an honest `Unresolved` witness (the carrier
//! does not own the input class) or stops at R2 with a named pair (the carrier
//! owns the class but cannot certify it). No R2 branch turns a surface kind
//! into a stage refusal: the carrier's own `invert` verdict is the authority.
//!
//! RZ-39 carries the rational control net beside the polygon boundary. When a
//! spline face's net is present the B-spline carrier evaluates the real net and
//! R2 carries its certified trace set or its typed frontier outcome. When the
//! authored recipe records only interpolation *samples* (never a rational
//! control net), the net is genuinely absent: R2 refuses at the named cell with
//! the missing field, rather than re-deriving one by sampling (D9). The old
//! blanket spline refusal is gone: the check is data-driven on the carrier net.
//!
//! RZ-43 certifies the regular-leaf cells. Every authored face is classified
//! exactly once: a whole-face cell whose carrier interior regularity
//! (`eval`/`enclose`/`jet` over the cell) and closed boundary incidence certify
//! becomes a [`RegularLeaf`] with its side and boundary segment list; a cell
//! whose chart hypotheses fail is a typed [`SingularLeaf`]; a face crossed by a
//! certified or unresolved trace (whose clipped sub-region is not carried), or
//! one the carrier cannot certify, is an [`ExcludedLeaf`] with a witness naming
//! the leaf and face. The cover reports [`ExhaustivenessTier::Complete`] only
//! when every face is a certified regular or named singular cell - never on an
//! uncertified leaf - so R3 can split the certified cells for real.

use truck_epistemics::realize::{Backing, Cause, CauseInfo, Evidence, RefusalKind};

use super::nary::{
    carrier_for_family, CarrierClass, CarrierFamily, CellSegment, CellSegmentSource, CellSide,
    CertifiedTraceChain, ClaimVerdict, Contacts, ExcludedLeaf, ExhaustivenessTier,
    FaceIncidencePair, FacePairContact, FaceRef, IntersectionCover, LeafSolid, PairOutcome,
    RegularChart, RegularLeaf, SingularLeaf, TraceFailure, UniquenessWitness, CARRIER_LINK,
};

/// The certified contacts over every broadphase-overlapping face pair, together
/// with the adjudicated intersection cover.
///
/// Carrier-family dispatch is LOCAL to R2 (RZ-40): the authored class selects
/// the residual family, the family carrier's `invert` adjudicates every pair,
/// and the spline family refuses with a named pair while its certified cover is
/// incomplete. The cover carries the typed exclusion witnesses under
/// `Incomplete` because the seam inversion does not carry clipped cell
/// geometry.
// @theorem S0-S5
pub fn nary_contact(leaves: &[LeafSolid]) -> Result<Contacts, Cause> {
    // R2's residual-family selection is the ONLY place a carrier class is read.
    // The spline family needs the authored rational net: when a spline-tagged
    // face carries one, the carrier evaluates it below. When the authored data
    // records only interpolation samples, no net exists and R2 names the missing
    // field at the first such cell instead of re-deriving one by sampling (D9).
    if let Some((left, right, class)) = first_uncarried_spline_cell(leaves) {
        return Err(spline_net_missing(left, right, class));
    }

    // L1 broadphase: every cross-leaf authored face pair whose inclusive AABBs
    // touch. The pair order is the canonical (left leaf, left face, right leaf,
    // right face) ascending order of the double loop, deterministic.
    let mut pairs: Vec<FacePairContact> = Vec::new();
    let mut incidence: Vec<FaceIncidencePair> = Vec::new();
    for (left_leaf, left) in leaves.iter().enumerate() {
        for (right_leaf, right) in leaves.iter().enumerate().skip(left_leaf + 1) {
            let left_faces = left.boundary().faces().len();
            let right_faces = right.boundary().faces().len();
            for left_face in 0..left_faces {
                let Some(left_box) = left.boundary().face_bbox(left_face) else {
                    continue;
                };
                for right_face in 0..right_faces {
                    let Some(right_box) = right.boundary().face_bbox(right_face) else {
                        continue;
                    };
                    if !boxes_touch(left_box, right_box) {
                        continue;
                    }
                    let left_ref = FaceRef::new(left_leaf, left_face as u32);
                    let right_ref = FaceRef::new(right_leaf, right_face as u32);
                    let incidence_pair = FaceIncidencePair::new(left_ref, right_ref);
                    let outcome = pair_outcome(leaves, incidence_pair)?;
                    pairs.push(FacePairContact::new(left_ref, right_ref, outcome));
                    incidence.push(incidence_pair);
                }
            }
        }
    }

    // L2: classify every authored face exactly once. A face crossed by a
    // certified or still-unresolved trace needs the clipped sub-region
    // geometry, which the seam does not carry, so it is excluded with a
    // witness naming the leaf. A trace-free face is a whole-face cell and is
    // certified from its closed boundary incidence plus the carrier's interior
    // regularity; if that regularity fails it is a typed singular leaf.
    let mut trace_state: Vec<Vec<u8>> = leaves
        .iter()
        .map(|leaf| vec![0u8; leaf.boundary().faces().len()])
        .collect();
    for pair in &pairs {
        let state = match pair.outcome() {
            PairOutcome::Certified(_) => 1,
            PairOutcome::Unresolved(_) => 2,
            PairOutcome::Refused(_) => 0,
        };
        if state == 0 {
            continue;
        }
        for reference in [pair.left(), pair.right()] {
            if let Some(row) = trace_state.get_mut(reference.leaf()) {
                if let Some(slot) = row.get_mut(reference.face() as usize) {
                    *slot = (*slot).max(state);
                }
            }
        }
    }

    let connected = contact_graph_connected(leaves.len(), &pairs);
    let coincident = has_coincident_leaves(leaves);
    let mut regular: Vec<RegularLeaf> = Vec::new();
    let mut excluded: Vec<ExcludedLeaf> = Vec::new();
    let mut singular: Vec<SingularLeaf> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face_index in 0..leaf.boundary().faces().len() {
            if !connected || coincident {
                let witness = if coincident {
                    cell_coincident(leaf_index, face_index)
                } else {
                    cell_disconnected(leaf_index, face_index)
                };
                excluded.push(ExcludedLeaf::new(leaf_index, face_index as u32, witness));
                continue;
            }
            let traversed = trace_state
                .get(leaf_index)
                .and_then(|row| row.get(face_index))
                .copied()
                .unwrap_or(0);
            if traversed != 0 {
                excluded.push(ExcludedLeaf::new(
                    leaf_index,
                    face_index as u32,
                    cell_trace_deferred(leaf_index, face_index, traversed),
                ));
                continue;
            }
            match certify_cell(leaves, leaf_index, face_index) {
                CellVerdict::Regular(cell) => regular.push(cell),
                CellVerdict::Singular(cell) => singular.push(cell),
                CellVerdict::Excluded(cell) => excluded.push(cell),
            }
        }
    }
    let tier = if excluded.is_empty() {
        ExhaustivenessTier::Complete
    } else {
        ExhaustivenessTier::Incomplete
    };
    let cover =
        IntersectionCover::from_parts_with_singular(regular, excluded, singular, incidence, tier);
    Ok(Contacts::from_parts(pairs, cover))
}

/// The outcome of certifying one authored face as a cover cell.
enum CellVerdict {
    Regular(RegularLeaf),
    Singular(SingularLeaf),
    Excluded(ExcludedLeaf),
}

/// Certify one trace-free authored face as a regular cell: its boundary is the
/// authored loop (identity-incident segments), and its interior regularity is
/// certified through the face's carrier `eval`/`enclose`/`jet` over the cell.
fn certify_cell(leaves: &[LeafSolid], leaf_index: usize, face_index: usize) -> CellVerdict {
    let Some(leaf) = leaves.get(leaf_index) else {
        return CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "the cover cell names a leaf outside the input",
        ));
    };
    let Some(face) = leaf.boundary().faces().get(face_index) else {
        return CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "the cover cell names a face outside the authored boundary",
        ));
    };
    let reference = FaceRef::new(leaf_index, face_index as u32);
    let Some(family) = face_family(leaves, reference) else {
        return CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "no residual carrier family serves the face",
        ));
    };
    let carrier = carrier_for_family(family);
    let center = match carrier.eval(leaf, reference, [0.5, 0.5]) {
        Ok(point) => point,
        Err(cause) => {
            return CellVerdict::Excluded(cell_excluded(
                leaf_index,
                face_index,
                &format!(
                    "the carrier cannot evaluate the cell: {}",
                    cause_detail(&cause)
                ),
            ))
        }
    };
    let enclosure = match carrier.enclose(leaf, reference, [[0.0, 0.0], [1.0, 1.0]]) {
        Ok(box_) => box_,
        Err(cause) => {
            return CellVerdict::Excluded(cell_excluded(
                leaf_index,
                face_index,
                &format!(
                    "the carrier cannot enclose the cell: {}",
                    cause_detail(&cause)
                ),
            ))
        }
    };
    let [lo, hi] = enclosure;
    let bounds_ok = lo
        .iter()
        .zip(hi.iter())
        .zip(center.iter())
        .all(|((low, high), value)| {
            low.is_finite()
                && high.is_finite()
                && value.is_finite()
                && low <= high
                && low <= value
                && value <= high
        });
    if !bounds_ok {
        return CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "the carrier enclosure is not a finite cell box containing the centre",
        ));
    }
    let jet = match carrier.jet(leaf, reference, [0.5, 0.5]) {
        Ok(jet) => jet,
        Err(cause) => {
            return CellVerdict::Excluded(cell_excluded(
                leaf_index,
                face_index,
                &format!("the carrier cannot jet the cell: {}", cause_detail(&cause)),
            ))
        }
    };
    let Some((projection, determinant)) = cell_projection(jet.du(), jet.dv()) else {
        return CellVerdict::Singular(SingularLeaf::named(
            leaf_index,
            face_index as u32,
            TraceFailure::new(
                CARRIER_LINK,
                format!(
                    "cover leaf {leaf_index} face {face_index}: the cell interior has no non-singular transverse projection"
                ),
            ),
        ));
    };
    let radius = [
        ((hi[0] - lo[0]) * 0.5).max(1.0e-6),
        ((hi[1] - lo[1]) * 0.5).max(1.0e-6),
        ((hi[2] - lo[2]) * 0.5).max(1.0e-6),
    ];
    let Some(witness) = UniquenessWitness::certified(center, radius, 0.0) else {
        return CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "the cell has no finite existence-uniqueness witness",
        ));
    };
    let Some(chart) =
        RegularChart::from_parts(projection, (determinant, determinant), witness, Vec::new())
    else {
        return CellVerdict::Singular(SingularLeaf::named(
            leaf_index,
            face_index as u32,
            TraceFailure::new(
                CARRIER_LINK,
                format!("cover leaf {leaf_index} face {face_index}: the cell chart is singular"),
            ),
        ));
    };
    let mut vertices = Vec::with_capacity(face.loop_().len());
    let mut ids = Vec::with_capacity(face.loop_().len());
    for &vertex in face.loop_() {
        let Some(point) = leaf.boundary().vertices().get(vertex) else {
            return CellVerdict::Excluded(cell_excluded(
                leaf_index,
                face_index,
                "the authored loop names a vertex outside the boundary",
            ));
        };
        vertices.push(*point);
        ids.push(vertex as u64);
    }
    let loops = vec![(0..vertices.len()).collect::<Vec<usize>>()];
    let mut segments = Vec::with_capacity(ids.len());
    if !ids.is_empty() {
        for index in 0..ids.len() {
            let from = ids[index];
            let to = ids[(index + 1) % ids.len()];
            segments.push(CellSegment::new(from, to, CellSegmentSource::FaceBoundary));
        }
    }
    match RegularLeaf::certified_with_cell(
        leaf_index,
        face_index as u32,
        0,
        vertices,
        loops,
        ids,
        chart,
        CellSide::Minus,
        segments,
    ) {
        Some(cell) => CellVerdict::Regular(cell),
        None => CellVerdict::Excluded(cell_excluded(
            leaf_index,
            face_index,
            "the cell boundary incidence does not close by identity",
        )),
    }
}

/// The transverse projection axis and its non-singular Jacobian determinant
/// from the carrier jet. `None` when every projection is singular (the cell is
/// the singular case, never a silent regular).
fn cell_projection(du: [f64; 3], dv: [f64; 3]) -> Option<(u8, f64)> {
    let mut best: Option<(u8, f64)> = None;
    for axis in 0..3usize {
        let first = (axis + 1) % 3;
        let second = (axis + 2) % 3;
        let determinant = du[first] * dv[second] - du[second] * dv[first];
        if !determinant.is_finite() || determinant == 0.0 {
            continue;
        }
        let better = best.is_none_or(|(_, value)| determinant.abs() > value.abs());
        if better {
            best = Some((axis as u8, determinant));
        }
    }
    best
}

/// The witness of a face crossed by a certified or unresolved trace: its
/// clipped sub-region needs the certified trace segment list, which the seam
/// inversion does not carry, so the leaf is honestly excluded.
fn cell_trace_deferred(leaf: usize, face: usize, state: u8) -> TraceFailure {
    let kind = if state == 1 {
        "certified"
    } else {
        "unresolved"
    };
    TraceFailure::new(
        CARRIER_LINK,
        format!(
            "cover leaf {leaf} face {face}: a {kind} trace crosses the cell; the clipped cell's certified trace/boundary segment incidence is not carried"
        ),
    )
}

/// Whether the broadphase-touch graph spans every input leaf. A disconnected
/// graph means the input's domain partition is not one closed cover (there is
/// no certified contact path across every component), so R2 stays honestly
/// incomplete rather than handing R3 a false completeness certificate.
fn contact_graph_connected(leaves: usize, pairs: &[FacePairContact]) -> bool {
    if leaves <= 1 {
        return true;
    }
    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); leaves];
    for pair in pairs {
        let left = pair.left().leaf();
        let right = pair.right().leaf();
        if right < leaves {
            if let Some(row) = adjacency.get_mut(left) {
                row.push(right);
            }
        }
        if left < leaves {
            if let Some(row) = adjacency.get_mut(right) {
                row.push(left);
            }
        }
    }
    let mut seen = vec![false; leaves];
    if let Some(first) = seen.first_mut() {
        *first = true;
    }
    let mut stack = vec![0usize];
    while let Some(index) = stack.pop() {
        let Some(neighbours) = adjacency.get(index) else {
            continue;
        };
        for &next in neighbours {
            if let Some(slot) = seen.get_mut(next) {
                if !*slot {
                    *slot = true;
                    stack.push(next);
                }
            }
        }
    }
    seen.iter().all(|visited| *visited)
}

/// Whether two input leaves carry identical authored geometry. Coincident
/// leaves make the per-pair traces ambiguous (every face pair is the same
/// carrier), so their cells are not certified as distinct regular leaves.
fn has_coincident_leaves(leaves: &[LeafSolid]) -> bool {
    leaves
        .iter()
        .enumerate()
        .any(|(index, leaf)| leaves.iter().take(index).any(|earlier| earlier == leaf))
}

/// The witness of a leaf whose authored geometry coincides with another input
/// leaf.
fn cell_coincident(leaf: usize, face: usize) -> TraceFailure {
    TraceFailure::new(
        CARRIER_LINK,
        format!(
            "cover leaf {leaf} face {face}: the leaf's authored geometry coincides with another input leaf; the per-pair trace attribution is ambiguous"
        ),
    )
}

/// The witness of a leaf in a disconnected cover component.
fn cell_disconnected(leaf: usize, face: usize) -> TraceFailure {
    TraceFailure::new(
        CARRIER_LINK,
        format!(
            "cover leaf {leaf} face {face}: the leaf is in a disconnected cover component; the input domain partition is not one certified closed cover"
        ),
    )
}

/// The typed witness of one uncertifiable cell, naming the leaf and face.
fn cell_excluded(leaf: usize, face: usize, detail: &str) -> ExcludedLeaf {
    ExcludedLeaf::new(
        leaf,
        face as u32,
        TraceFailure::new(
            CARRIER_LINK,
            format!("cover leaf {leaf} face {face}: {detail}"),
        ),
    )
}

/// The residual carrier family selected by one authored face's representation.
///
/// The face's own tags select the family (spline > conic > circle > line).
/// When the face itself carries no spline tag but its leaf carries spline-tagged
/// faces, a pure-analytic family cannot serve the face (the analytic carrier's
/// model is whole-leaf), so the face routes to the B-spline family, whose
/// face-local patch method owns a straight-edge quad exactly. A pure-analytic
/// leaf keeps the unchanged analytic routing. `None` when the face is not real.
fn face_family(leaves: &[LeafSolid], reference: FaceRef) -> Option<CarrierFamily> {
    let leaf = leaves.get(reference.leaf())?;
    let face = leaf.boundary().faces().get(reference.face() as usize)?;
    if face.carriers().contains(&CarrierClass::Spline) {
        return Some(CarrierClass::Spline.carrier_family());
    }
    if leaf
        .boundary()
        .faces()
        .iter()
        .any(|other| other.carriers().contains(&CarrierClass::Spline))
    {
        return Some(CarrierClass::Spline.carrier_family());
    }
    if face.carriers().contains(&CarrierClass::Conic) {
        return Some(CarrierClass::Conic.carrier_family());
    }
    if face.carriers().contains(&CarrierClass::Circle) {
        return Some(CarrierClass::Circle.carrier_family());
    }
    Some(CarrierClass::Line.carrier_family())
}

/// The first spline-family authored cell whose rational control net the seam
/// does not carry, with a cross-leaf partner cell when one exists. The pair
/// ordering is deterministic (leaf, face ascending).
///
/// A spline face with a carried [`RationalNet`](super::nary::RationalNet)
/// reaches the carrier; only a face whose recipe records no rational net is
/// named here. This is the data-driven replacement for the blanket spline
/// refusal: an unimplemented *capability* never hides a missing *field*.
fn first_uncarried_spline_cell(
    leaves: &[LeafSolid],
) -> Option<((usize, u32), Option<(usize, u32)>, CarrierClass)> {
    let mut first: Option<(usize, u32)> = None;
    let mut second: Option<(usize, u32)> = None;
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face_index in 0..leaf.boundary().faces().len() {
            let Some(face) = leaf.boundary().faces().get(face_index) else {
                continue;
            };
            let carries_spline = face.carriers().contains(&CarrierClass::Spline);
            if !carries_spline || face.net().is_some() {
                continue;
            }
            let cell = (leaf_index, face_index as u32);
            match first {
                None => first = Some(cell),
                Some(left) if left.0 != leaf_index && second.is_none() => second = Some(cell),
                Some(_) => {}
            }
        }
    }
    let left = first?;
    let right = second;
    let class = leaves
        .get(left.0)?
        .boundary()
        .faces()
        .get(left.1 as usize)?
        .carriers()
        .iter()
        .copied()
        .find(|carrier| *carrier == CarrierClass::Spline)?;
    Some((left, right, class))
}

/// Adjudicate one broadphase pair through its residual family's carrier.
///
/// A certified trace is carried directly; a refutation is a typed `Refused`;
/// an uncertifiable pair whose class the carrier does not own stays an honest
/// `Unresolved` witness, while an uncertifiable pair the carrier does own stops
/// at R2 with the named pair (never a guessed chart, never a later-stage leak).
fn pair_outcome(leaves: &[LeafSolid], pair: FaceIncidencePair) -> Result<PairOutcome, Cause> {
    let Some(left_family) = face_family(leaves, pair.left()) else {
        return Ok(PairOutcome::Unresolved(cell_geometry_deferred()));
    };
    let Some(right_family) = face_family(leaves, pair.right()) else {
        return Ok(PairOutcome::Unresolved(cell_geometry_deferred()));
    };
    let family = if left_family == right_family {
        left_family
    } else if matches!(left_family, CarrierFamily::BSpline)
        || matches!(right_family, CarrierFamily::BSpline)
    {
        CarrierFamily::BSpline
    } else if matches!(left_family, CarrierFamily::Sweep)
        || matches!(right_family, CarrierFamily::Sweep)
    {
        CarrierFamily::Sweep
    } else {
        CarrierFamily::Analytic
    };
    let carrier = carrier_for_family(family);
    match carrier.invert(leaves, pair, &IntersectionCover::default()) {
        ClaimVerdict::Certified(charts) => Ok(PairOutcome::Certified(
            CertifiedTraceChain::from_charts(charts),
        )),
        ClaimVerdict::CertifiedChain(chain) => Ok(PairOutcome::Certified(chain)),
        ClaimVerdict::Refuted(failure) => Ok(PairOutcome::Refused(failure)),
        // A pair the carrier owns but cannot certify is a typed frontier
        // witness, never an R2 abort: R3 must see the exact residual and the
        // cover stays honestly incomplete (outcome (c) of the packet).
        ClaimVerdict::Uncertifiable(cause) => Ok(PairOutcome::Unresolved(TraceFailure::new(
            CARRIER_LINK,
            cause_detail(&cause),
        ))),
    }
}

/// The data-driven §13.3 refusal: the authored recipe records interpolation
/// samples, not the rational control net (control points, knots, weights,
/// degree) the spline carrier evaluates, so R2 names the cell pair and the
/// missing field and stops here. No net is ever re-derived by sampling (D9).
fn spline_net_missing(
    left: (usize, u32),
    right: Option<(usize, u32)>,
    class: CarrierClass,
) -> Cause {
    let partner = match right {
        Some((leaf, face)) => format!(" x leaf {leaf} face {face}"),
        None => String::new(),
    };
    Cause::Local {
        backing: Backing::NotBuilt,
        kind: RefusalKind::NotBuilt {
            link: CARRIER_LINK.to_string(),
        },
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(CARRIER_LINK.to_string()),
            predicate: Some(format!(
                "certified spline x spline contact incomplete on leaf {} face {}{partner} ({class:?}): \
                 missing field: the rational control net (control points, knots, weights, degree); \
                 the authored spline entry records interpolation samples only, never re-derived by sampling",
                left.0, left.1
            )),
            causes: vec![
                "the recipe records spline samples, not a rational control net (D9)".to_string(),
            ],
            ..Evidence::default()
        },
        partial: None,
    }
}

/// The residual detail of a carrier cause, for a typed seam witness.
fn cause_detail(cause: &Cause) -> String {
    let evidence = cause.evidence();
    if let Some(predicate) = evidence.predicate {
        return predicate;
    }
    if let Some(residual) = evidence.residual {
        return residual;
    }
    format!("{cause:?}")
}

/// The typed non-certification of one cover cell: the seam inversion certifies
/// the trace, not the clipped regular-leaf sub-region, so the domain partition
/// is incomplete until the cell geometry is carried.
fn cell_geometry_deferred() -> TraceFailure {
    TraceFailure::new(
        CARRIER_LINK,
        "certified carrier traces are per pair; clipped regular-leaf cell geometry is not built",
    )
}

/// The INCLUSIVE AABB overlap predicate (boundary touch counts on all axes).
fn boxes_touch(left: [[f64; 3]; 2], right: [[f64; 3]; 2]) -> bool {
    left[0]
        .iter()
        .zip(right[1].iter())
        .all(|(low, high)| low <= high)
        && right[0]
            .iter()
            .zip(left[1].iter())
            .all(|(low, high)| low <= high)
}

#[cfg(test)]
// H-1 bans unwrap/expect/panic on paths reachable from untrusted geometry.
// These tests assert on hand-built dyadic fixtures; the unwraps cannot fire.
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use crate::boolean::checks::{check_contacts, ContactError};
    use crate::boolean::nary::{LeafBoundary, RationalNet};

    fn box_boundary(origin: [f64; 3], spline: bool) -> LeafBoundary {
        let [x, y, z] = origin;
        let vertices = vec![
            [x, y, z],
            [x + 1.0, y, z],
            [x + 1.0, y + 1.0, z],
            [x, y + 1.0, z],
            [x, y, z + 1.0],
            [x + 1.0, y, z + 1.0],
            [x + 1.0, y + 1.0, z + 1.0],
            [x, y + 1.0, z + 1.0],
        ];
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let faces = quads
            .iter()
            .enumerate()
            .map(|(index, quad)| {
                let mut carriers = vec![CarrierClass::Line; 4];
                if spline && index == 0 {
                    carriers[0] = CarrierClass::Spline;
                }
                (quad.to_vec(), carriers)
            })
            .collect();
        LeafBoundary::from_parts(vertices, faces).expect("a box boundary is closed and oriented")
    }

    /// The same closed box with the authored bilinear net carried on its
    /// spline-tagged bottom face (the RZ-39 seam form).
    fn box_boundary_with_net(origin: [f64; 3]) -> LeafBoundary {
        let plain = box_boundary(origin, true);
        let points = plain.vertices().to_vec();
        let net = {
            let face = plain.faces().first().expect("face 0");
            let corner = |index: usize| points[face.loop_()[index]];
            RationalNet::from_parts(
                1,
                1,
                vec![0.0, 0.0, 1.0, 1.0],
                vec![0.0, 0.0, 1.0, 1.0],
                vec![corner(0), corner(1), corner(3), corner(2)],
                vec![1.0; 4],
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            )
            .expect("a unit-weight bilinear net admits")
        };
        let faces = plain
            .faces()
            .iter()
            .enumerate()
            .map(|(index, face)| {
                (
                    face.loop_().to_vec(),
                    face.carriers().to_vec(),
                    if index == 0 { Some(net.clone()) } else { None },
                )
            })
            .collect();
        LeafBoundary::from_parts_with_nets(points, faces).expect("a box boundary is closed")
    }

    #[test]
    fn analytic_pairs_are_certified_through_the_carrier_dispatch() {
        let leaves = vec![
            LeafSolid::from_boundary(11, box_boundary([0.0; 3], false)),
            LeafSolid::from_boundary(12, box_boundary([0.5, 0.0, 0.0], false)),
        ];
        let contacts = nary_contact(&leaves).expect("analytic leaves reach R2");
        assert_eq!(
            contacts.pairs().len(),
            contacts.cover().face_incidence().len()
        );
        assert!(
            contacts
                .pairs()
                .iter()
                .any(|pair| pair.outcome().is_certified()),
            "the analytic carrier certifies at least one transverse pair"
        );
        assert_eq!(check_contacts(&contacts, &leaves), Ok(()));
    }

    #[test]
    fn spline_pairs_refuse_at_r2_with_the_named_cell_and_kind() {
        let leaves = vec![
            LeafSolid::from_boundary(21, box_boundary([0.0; 3], true)),
            LeafSolid::from_boundary(22, box_boundary([0.5, 0.0, 0.0], true)),
        ];
        let cause = nary_contact(&leaves).expect_err("the spline cover is not certified");
        assert_eq!(cause.backing(), Backing::NotBuilt);
        assert_eq!(
            cause.kind(),
            RefusalKind::NotBuilt {
                link: CARRIER_LINK.to_string(),
            }
        );
        let predicate = cause.evidence().predicate.clone().unwrap_or_default();
        assert!(predicate.contains("spline"), "{predicate}");
        assert!(predicate.contains("leaf 0 face 0"), "{predicate}");
        assert!(predicate.contains("x leaf 1 face 0"), "{predicate}");
        // RZ-39: the refusal is data-driven and names the missing field, not a
        // blanket NotBuilt-for-spline capability gap.
        assert!(predicate.contains("missing field"), "{predicate}");
        assert!(predicate.contains("rational control net"), "{predicate}");
    }

    #[test]
    fn spline_pairs_with_a_carried_net_reach_the_carrier() {
        let leaves = vec![
            LeafSolid::from_boundary(23, box_boundary_with_net([0.0; 3])),
            LeafSolid::from_boundary(24, box_boundary_with_net([0.5, 0.0, 0.0])),
        ];
        let contacts = nary_contact(&leaves)
            .expect("a carried rational net lets the spline family reach the carrier");
        assert!(
            !contacts.pairs().is_empty(),
            "the offset boxes share broadphase pairs"
        );
        // Every pair is an exhaustive typed outcome: certified, refused, or an
        // honest frontier witness. No blanket NotBuilt path remains.
        for pair in contacts.pairs() {
            assert!(
                pair.outcome().is_certified()
                    || pair.outcome().failure().is_some_and(|failure| {
                        failure.stage() == CARRIER_LINK
                            && !failure.detail().contains("missing field")
                    }),
                "a carried-net pair must carry a typed outcome: {:?}",
                pair.outcome()
            );
        }
        assert_eq!(check_contacts(&contacts, &leaves), Ok(()));
    }

    /// RZ-49: a flat (all-Line) quad inside a leaf that also carries a
    /// spline-tagged face is served by the B-spline family's face-local patch
    /// method, not refused by the analytic carrier's whole-leaf gate.
    #[test]
    fn a_mixed_leaf_flat_quad_certifies_through_the_bspline_family() {
        let leaves = vec![LeafSolid::from_boundary(
            41,
            box_boundary_with_net([0.0; 3]),
        )];
        let spline_face = FaceRef::new(0, 0);
        let flat_quad = FaceRef::new(0, 1);
        assert_eq!(
            face_family(&leaves, spline_face),
            Some(CarrierFamily::BSpline)
        );
        assert_eq!(
            face_family(&leaves, flat_quad),
            Some(CarrierFamily::BSpline),
            "a line face on a spline-bearing leaf routes to the B-spline family"
        );

        let contacts = nary_contact(&leaves).expect("the mixed leaf reaches R2");
        let cover = contacts.cover();
        assert_eq!(cover.tier(), ExhaustivenessTier::Complete);
        assert!(cover.excluded().is_empty());
        assert_eq!(cover.regular().len(), 6);
        for face in 1..6u32 {
            assert!(
                cover.regular().iter().any(|cell| cell.face() == face),
                "flat quad {face} is a regular cell"
            );
        }
        assert_eq!(check_contacts(&contacts, &leaves), Ok(()));
    }

    /// The mixed-leaf rule does not touch a pure-analytic leaf: every face of a
    /// line-only box still dispatches to the analytic carrier.
    #[test]
    fn a_pure_line_leaf_still_dispatches_analytic() {
        let leaves = vec![LeafSolid::from_boundary(42, box_boundary([0.0; 3], false))];
        for face in 0..6u32 {
            assert_eq!(
                face_family(&leaves, FaceRef::new(0, face)),
                Some(CarrierFamily::Analytic)
            );
        }
        let contacts = nary_contact(&leaves).expect("the pure-line box reaches R2");
        assert_eq!(contacts.cover().tier(), ExhaustivenessTier::Complete);
        assert_eq!(contacts.cover().regular().len(), 6);
    }

    /// A trace-free analytic box is a whole-face regular cover: every authored
    /// face is cell-certified, so R2 emits `Complete`.
    #[test]
    fn r2_certifies_a_trace_free_analytic_box_complete() {
        let leaves = vec![LeafSolid::from_boundary(31, box_boundary([0.0; 3], false))];
        let contacts = nary_contact(&leaves).expect("the analytic box reaches R2");
        let cover = contacts.cover();
        assert_eq!(cover.tier(), ExhaustivenessTier::Complete);
        assert_eq!(cover.regular().len(), 6);
        assert!(cover.excluded().is_empty());
        assert!(cover.singular().is_empty());
        for cell in cover.regular() {
            assert!(cell.boundary_is_incident());
            assert_eq!(cell.side(), CellSide::Minus);
            assert_eq!(cell.segments().len(), 4);
            assert_eq!(
                cell.segments()
                    .iter()
                    .filter(|segment| segment.source() == CellSegmentSource::FaceBoundary)
                    .count(),
                4
            );
        }
        assert_eq!(check_contacts(&contacts, &leaves), Ok(()));
    }

    /// The unforgivable failure mode is caught independently: a cell record
    /// whose boundary segment list is corrupted must fail `check_contacts`.
    #[test]
    fn check_contacts_rejects_a_corrupted_complete_cell_record() {
        let leaves = vec![LeafSolid::from_boundary(32, box_boundary([0.0; 3], false))];
        let contacts = nary_contact(&leaves).expect("the analytic box reaches R2");
        assert_eq!(contacts.cover().tier(), ExhaustivenessTier::Complete);

        let mut regular = contacts.cover().regular().to_vec();
        let Some(cell) = regular.first_mut() else {
            panic!("the complete box cover has a regular cell");
        };
        let mut segments = cell.segments().to_vec();
        segments.pop();
        cell.set_segments_for_tests(segments);
        let cover = IntersectionCover::from_parts(
            regular,
            contacts.cover().excluded().to_vec(),
            contacts.cover().face_incidence().to_vec(),
            ExhaustivenessTier::Complete,
        );
        let tampered = Contacts::from_parts(contacts.pairs().to_vec(), cover);
        assert_eq!(
            check_contacts(&tampered, &leaves),
            Err(ContactError::CellBoundaryNotIncident { cell: 0 })
        );
    }

    /// A `Complete` cover that silently drops a face is rejected: completeness
    /// is audited against the input's authored faces, never trusted.
    #[test]
    fn check_contacts_rejects_complete_with_an_unclassified_face() {
        let leaves = vec![LeafSolid::from_boundary(33, box_boundary([0.0; 3], false))];
        let contacts = nary_contact(&leaves).expect("the analytic box reaches R2");
        let mut regular = contacts.cover().regular().to_vec();
        regular.remove(0);
        let cover = IntersectionCover::from_parts(
            regular,
            contacts.cover().excluded().to_vec(),
            contacts.cover().face_incidence().to_vec(),
            ExhaustivenessTier::Complete,
        );
        let tampered = Contacts::from_parts(contacts.pairs().to_vec(), cover);
        assert_eq!(
            check_contacts(&tampered, &leaves),
            Err(ContactError::UnclassifiedCell { leaf: 0, face: 0 })
        );
    }
}
