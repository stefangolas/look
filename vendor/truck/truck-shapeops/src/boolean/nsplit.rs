#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R3-split: the arrangement fragmenter (`realize.yaml`).
//!
//! RZ-30 (amendment 2) lands the body: R3 consumes the R2
//! [`IntersectionCover`](super::nary::IntersectionCover) (the P4.1 completeness
//! authority, carried on [`Contacts`]) and materializes one geometry-carrying
//! [`Fragment`] per certified regular leaf — the domain partition R2 emitted.
//! The fragments retain the cover, so the R2->R3 round-trip carries every
//! witness intact.
//!
//! The split is sound only over a **complete** cover with no excluded leaves;
//! an incomplete cover (or an excluded leaf) is refused honestly
//! (`ClassificationParity`, `Inconclusive`) rather than approximated, because
//! the gluing invariant cannot be certified over a partition R2 did not close
//! (D2). The independent gluing checker is
//! [`check_fragments`](super::checks::check_fragments).
//!
//! RZ-40 de-branching: this stage never matches on a surface kind. It consumes
//! only the carrier-agnostic `Contacts` cover and mints fragments from the
//! certified cells, so the E7 defect (refusing a spline trace because of its
//! surface kind) is unrepresentable here.

use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};

use super::boolfn::Signature;
use super::nary::{
    not_built, Contacts, ExhaustivenessTier, FragmentGeometry, Fragments, LeafSolid,
};
use super::select::Fragment;

/// The arrangement fragments partitioning every certified regular leaf of the
/// intersection cover, each carrying its clipped sub-vertex geometry.
///
/// Refuses `NotBuilt { link: "R3-split" }` when an individual cell fails the
/// geometry audit, and `ClassificationParity`/`Inconclusive` when the cover is
/// not a completeness certificate.
// @theorem S9
pub fn nary_split(leaves: &[LeafSolid], contacts: &Contacts) -> Result<Fragments, Cause> {
    let cover = contacts.cover();

    // The partition is only sound over a closed cover (P4.1): an incomplete
    // tier or an excluded leaf means R2 did not certify the arrangement, so
    // R3 refuses rather than approximate (D2).
    if cover.tier() != ExhaustivenessTier::Complete || !cover.excluded().is_empty() {
        return Err(incomplete_cover());
    }

    let mut fragments: Vec<Fragment> = Vec::new();
    for cell in cover.regular() {
        // The provenance must name a real face of a real input leaf.
        let leaf = match leaves.get(cell.leaf()) {
            Some(leaf) => leaf,
            None => return Err(not_built("R3-split")),
        };
        if cell.face() as usize >= leaf.boundary().faces().len() {
            return Err(not_built("R3-split"));
        }
        let provenance = super::nary::FaceRef::new(cell.leaf(), cell.face());
        let Some(geometry) = FragmentGeometry::from_parts(
            provenance,
            cell.param(),
            cell.vertices().to_vec(),
            cell.loops().to_vec(),
            cell.ids().to_vec(),
        ) else {
            return Err(not_built("R3-split"));
        };
        let incident = Signature::from_bits(&incidence_bits(leaves.len(), cell.leaf()));
        fragments.push(Fragment::certified(incident, geometry));
    }

    Ok(Fragments::with_cover(fragments, cover.clone()))
}

/// The honest refusal of a partition R2 did not close: an UPSTREAM
/// incompleteness surfaced under `ClassificationParity` (`Inconclusive`), never
/// a silent approximation.
fn incomplete_cover() -> Cause {
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::ClassificationParity,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("R3-split".to_string()),
            predicate: Some("cover_complete".to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// The incident-leaf indicator `I(F)` of a fragment on `leaf`: the single bit
/// of the leaf whose boundary it lies on.
fn incidence_bits(leaves: usize, leaf: usize) -> Vec<bool> {
    (0..leaves).map(|index| index == leaf).collect()
}
