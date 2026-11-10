#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! COVER-1: cover termination for a proven non-contacting face.
//!
//! An excluded cell with no grade used to refuse the whole row. This module
//! decides that cell whole when the strict predicate holds:
//!
//! 1. every R2 pair touching the face is proven no-contact (`Refused`; no pair
//!    at all also qualifies) - no certified, search-budget or unknown pair;
//! 2. the face has no usable trace arc (implied by 1: no touching certified
//!    pair means no trace crosses the face);
//! 3. the three-axis point oracle at the authored face's interior sample is
//!    unanimous, outside the other leaves' boundary band, and recorded.
//!
//! The emitted fragment takes the face's own authored loop and vertex ids
//! through [`FragmentGeometry`], never a coordinate-derived identity. The grade
//! is [`P2Grade::FloatDecided`], never certified; the decision records the
//! sample, the three votes, the answer and the exclusion cause. A cell outside
//! the predicate keeps its typed refusal.
//!
//! The point test is the landed [`seed_float::point_in_solid`] oracle, reused
//! unchanged. The three votes are the per-axis parity over every other leaf,
//! which is the census's independent fan oracle.

use truck_epistemics::P2Grade;

use super::boolfn::Signature;
use super::nary::{
    CellSegmentSource, Contacts, FaceRef, FragmentGeometry, LeafSolid, PairOutcome,
    WholeFaceDecision,
};
use super::seed_float::point_in_solid;
use super::select::Fragment;

/// Every excluded cell of `contacts` that the strict predicate decides whole,
/// paired with the whole-face fragment that materializes it.
pub fn whole_face_fragments(
    leaves: &[LeafSolid],
    contacts: &Contacts,
) -> Vec<(WholeFaceDecision, Fragment)> {
    let mut decided = Vec::new();
    for cell in contacts.cover().excluded() {
        // A cell the band producer already graded is not this rule's remainder.
        if cell.grade().is_some() {
            continue;
        }
        let Some(entry) = decide_one( // @allow(R2-silent-loss): decide_one None means the cell is outside the strict whole-face predicate and keeps its landed typed refusal
            leaves,
            contacts,
            cell.leaf(),
            cell.face(),
            cell.witness().detail(),
        ) else {
            continue;
        };
        decided.push(entry);
    }
    decided
}

/// The strict predicate's verdict for one excluded cell, or `None` when the
/// cell is outside it (and therefore keeps its typed refusal).
fn decide_one(
    leaves: &[LeafSolid],
    contacts: &Contacts,
    leaf_index: usize,
    face: u32,
    detail: &str,
) -> Option<(WholeFaceDecision, Fragment)> {
    // A cover-level structural refusal (the contact graph is not one closed
    // cover, or two leaves coincide) is not a per-face no-contact proof: it
    // keeps its landed typed refusal. The census's coarse rows are outside the
    // strict predicate for this reason.
    let cause = cause_label(detail);
    if cause == "disconnected" || cause == "coincident" {
        return None;
    }

    let leaf = leaves.get(leaf_index)?;
    let boundary = leaf.boundary();
    let authored = boundary.faces().get(face as usize)?;

    // (1) Every R2 pair touching the face must be proven no-contact. A
    // certified pair is a trace failure (START-1/TRACE-1), an unresolved pair
    // is an unknown (CONTACT-1); neither is this rule's population.
    for pair in contacts.pairs() {
        let touches = (pair.left().leaf() == leaf_index && pair.left().face() == face)
            || (pair.right().leaf() == leaf_index && pair.right().face() == face);
        if !touches {
            continue;
        }
        if !matches!(pair.outcome(), PairOutcome::Refused(_)) {
            return None;
        }
    }

    let loop_ = authored.loop_();
    if loop_.len() < 3 {
        return None;
    }

    // The interior sample: the authored loop's vertex centroid (the census
    // sample model). The point oracle is only a membership test for the grade.
    let mut sum = [0.0_f64; 3]; // H-3: running vertex sum
    let mut count = 0_usize;
    for &vertex in loop_ {
        let point = boundary.vertices().get(vertex)?;
        for (total, coordinate) in sum.iter_mut().zip(point.iter()) {
            *total += *coordinate;
        }
        count += 1;
    }
    if count == 0 {
        return None;
    }
    let scale = count as f64; // H-3: sample divisor
    let sample = [sum[0] / scale, sum[1] / scale, sum[2] / scale]; // H-3: sample
    if !sample.iter().all(|coordinate| coordinate.is_finite()) {
        return None;
    }

    // (3) The three-axis oracle over every other leaf. A boundary-band hit is
    // `None` and refuses; the axis votes combine by parity exactly as the
    // census's fan-triangle cast does.
    let mut combined = [false; 3];
    let mut others = 0_usize;
    for (index, other) in leaves.iter().enumerate() {
        if index == leaf_index {
            continue;
        }
        others += 1;
        let (answer, votes) = point_in_solid(sample, other);
        // `point_in_solid` returns `Some` only when all three axes agree and
        // none is in the boundary band.
        answer?;
        for axis in 0..3 {
            let vote = votes.get(axis).copied().flatten()?;
            let slot = combined.get_mut(axis)?;
            *slot = *slot != vote;
        }
    }
    // No other leaf means no membership oracle was evaluated; the record would
    // claim three votes that were never cast, so the cell keeps its refusal.
    if others == 0 {
        return None;
    }
    let votes = [Some(combined[0]), Some(combined[1]), Some(combined[2])];
    let decision = WholeFaceDecision::decided(leaf_index, face, cause, sample, votes)?;

    // Identity by construction: the face's own authored loop and vertex ids.
    let mut ids = Vec::with_capacity(loop_.len());
    let mut vertices = Vec::with_capacity(loop_.len());
    for &vertex in loop_ {
        ids.push(vertex as u64);
        vertices.push(*boundary.vertices().get(vertex)?);
    }
    let loops = vec![(0..ids.len()).collect::<Vec<usize>>()];
    let sources = vec![CellSegmentSource::FaceBoundary; ids.len()];
    let partners = vec![None; ids.len()];
    let geometry = FragmentGeometry::from_parts_with_sources_and_partners(
        FaceRef::new(leaf_index, face),
        0,
        vertices,
        loops,
        ids,
        sources,
        partners,
    )?;
    let geometry = geometry.with_seed(Some(sample));
    let incident = Signature::from_bits(&incidence_bits(leaves.len(), leaf_index));
    let fragment = Fragment::graded(incident, geometry, P2Grade::FloatDecided)?;
    Some((decision, fragment))
}

/// The stable label of the exclusion cause the decision resolved.
fn cause_label(detail: &str) -> String {
    if detail.contains("no_arcs") {
        "no_arcs".to_string()
    } else if detail.contains("coincides with another input leaf") {
        "coincident".to_string()
    } else if detail.contains("disconnected cover component") {
        "disconnected".to_string()
    } else if detail.contains("singular") {
        "singular".to_string()
    } else if detail.contains("trace crosses the cell") {
        "trace-crossed".to_string()
    } else {
        "carrier-refused".to_string()
    }
}

/// The incident-leaf indicator `I(F)`: the single bit of the leaf whose
/// authored boundary the whole face lies on.
fn incidence_bits(leaves: usize, leaf: usize) -> Vec<bool> {
    (0..leaves).map(|index| index == leaf).collect()
}
