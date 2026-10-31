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

use std::collections::BTreeMap;

use truck_epistemics::realize::{AuthoredFaceId, Backing, Cause, Evidence, NodeId, RefusalKind};
use truck_epistemics::P2Grade;

use super::boolfn::Signature;
use super::nary::{
    not_built, Contacts, ExhaustivenessTier, FragmentGeometry, Fragments, IntersectionCover,
    LeafSolid, TraceFailure,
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

    // Certification is coverage, not a gate (graded realization, G-1): R3
    // proceeds when every excluded leaf carries a graded resolution. An
    // excluded leaf with no grade, or a singular leaf, is the honest remainder
    // G-2 must build, so the itemized refusal names exactly that remainder. A
    // cover that is neither `Complete` nor carries any graded cell has no
    // resolution at all and keeps the landed refusal.
    let ungraded = cover.excluded().iter().any(|cell| cell.grade().is_none());
    let has_singular = !cover.singular().is_empty();
    let graded_present = cover
        .regular()
        .iter()
        .any(|cell| !matches!(cell.grade(), P2Grade::Certified))
        || cover.excluded().iter().any(|cell| cell.grade().is_some());
    let certified_cover = cover.tier() == ExhaustivenessTier::Complete
        && cover.excluded().is_empty()
        && cover.singular().is_empty();
    if !certified_cover && (ungraded || has_singular || !graded_present) {
        return Err(incomplete_cover(cover, leaves));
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
        let sources = cell
            .segments()
            .iter()
            .map(|segment| segment.source())
            .collect::<Vec<_>>();
        let Some(geometry) = FragmentGeometry::from_parts_with_sources(
            provenance,
            cell.param(),
            cell.vertices().to_vec(),
            cell.loops().to_vec(),
            cell.ids().to_vec(),
            sources,
        ) else {
            return Err(not_built("R3-split"));
        };
        let geometry = geometry.with_seed(cell.seed());
        let incident = Signature::from_bits(&incidence_bits(leaves.len(), cell.leaf()));
        let fragment = match cell.grade() {
            P2Grade::Certified => Fragment::certified(incident, geometry),
            P2Grade::Snapped { .. } => Fragment::graded(incident, geometry, cell.grade().clone())
                .ok_or_else(|| not_built("R3-split"))?,
            P2Grade::FloatDecided => Fragment::graded(incident, geometry, P2Grade::FloatDecided)
                .ok_or_else(|| not_built("R3-split"))?,
        };
        fragments.push(fragment);
    }

    Ok(Fragments::with_cover(fragments, cover.clone()))
}

/// The landed exclusion-cause vocabulary of a cover-completeness refusal. The
/// labels are data: they name the R2 emitter's exclusion reason, never a new
/// R3 diagnosis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ExclusionClass {
    /// A certified or unresolved trace crosses the cell (trace-segment carrier
    /// not yet populated).
    TraceCrossed,
    /// The cell's chart is singular.
    Singular,
    /// The leaf's authored geometry coincides with another input leaf.
    Coincident,
    /// The leaf is in a disconnected cover component.
    Disconnected,
    /// The carrier could not certify the cell (eval/enclose/jet/incidence).
    CarrierRefused,
}

impl ExclusionClass {
    /// Every class in the vocabulary's stable reporting order.
    const ALL: [Self; 5] = [
        Self::TraceCrossed,
        Self::Singular,
        Self::Coincident,
        Self::Disconnected,
        Self::CarrierRefused,
    ];

    /// The stable class label.
    const fn label(self) -> &'static str {
        match self {
            Self::TraceCrossed => "trace-crossed",
            Self::Singular => "singular",
            Self::Coincident => "coincident",
            Self::Disconnected => "disconnected",
            Self::CarrierRefused => "carrier-refused",
        }
    }

    /// The class of one excluded cell, read from the landed R2 witness text.
    fn of_excluded(witness: &TraceFailure) -> Self {
        let detail = witness.detail();
        if detail.contains("trace crosses the cell") {
            Self::TraceCrossed
        } else if detail.contains("coincides with another input leaf") {
            Self::Coincident
        } else if detail.contains("disconnected cover component") {
            Self::Disconnected
        } else if detail.contains("singular") {
            Self::Singular
        } else {
            Self::CarrierRefused
        }
    }
}

/// The stable tier label carried with the witness list.
fn tier_label(tier: ExhaustivenessTier) -> &'static str {
    match tier {
        ExhaustivenessTier::Complete => "complete",
        ExhaustivenessTier::Incomplete => "incomplete",
    }
}

/// The `LeafRef` node half of an input leaf: its identity digest, zero-padded
/// into the content-address shape the refusal carrier expects.
fn leaf_node(witness: u64) -> NodeId {
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&witness.to_le_bytes());
    NodeId::new(bytes)
}

/// The witness list of a cover R2 did not close: one entry per non-regular
/// (excluded or singular) cell, grouped by leaf, plus the per-class counts and
/// the tier. The list is data only; the refusal semantics are unchanged.
fn witness_rows(cover: &IntersectionCover) -> BTreeMap<usize, Vec<(u32, ExclusionClass)>> {
    let mut per_leaf: BTreeMap<usize, Vec<(u32, ExclusionClass)>> = BTreeMap::new();
    for cell in cover.excluded() {
        // A graded exclusion was resolved by the band producer; the refusal
        // names only the ungraded remainder (G-1).
        if cell.grade().is_some() {
            continue;
        }
        per_leaf
            .entry(cell.leaf())
            .or_default()
            .push((cell.face(), ExclusionClass::of_excluded(cell.witness())));
    }
    for cell in cover.singular() {
        per_leaf
            .entry(cell.leaf())
            .or_default()
            .push((cell.face(), ExclusionClass::Singular));
    }
    per_leaf
}

/// The honest refusal of a partition R2 did not close: an UPSTREAM
/// incompleteness surfaced under `ClassificationParity` (`Inconclusive`), never
/// a silent approximation. The payload is widened with the excluded-cell
/// witness list (leaf, faces, cause class, per-class counts, tier); the
/// emitter-fixed tags stay exactly as landed.
fn incomplete_cover(cover: &IntersectionCover, leaves: &[LeafSolid]) -> Cause {
    let per_leaf = witness_rows(cover);
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut leaves_carried = Vec::new();
    let mut causes = Vec::new();
    for (&leaf_index, cells) in &per_leaf {
        let node = leaves
            .get(leaf_index)
            .map_or_else(|| leaf_node(0), |leaf| leaf_node(leaf.witness()));
        let mut faces = String::new();
        for &(face, class) in cells {
            if !faces.is_empty() {
                faces.push(',');
            }
            faces.push_str(&format!("{face}:{}", class.label()));
            *counts.entry(class.label()).or_insert(0) += 1;
            leaves_carried.push((node, Some(AuthoredFaceId(face))));
        }
        causes.push(format!("excluded leaf={leaf_index} faces={faces}"));
    }
    let per_class = ExclusionClass::ALL
        .iter()
        .map(|class| {
            format!(
                "{}={}",
                class.label(),
                counts.get(class.label()).copied().unwrap_or(0)
            )
        })
        .collect::<Vec<_>>()
        .join(" ");
    causes.push(format!("exclusion_counts {per_class}"));
    causes.push(format!("cover_tier={}", tier_label(cover.tier())));
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::ClassificationParity,
        leaves: leaves_carried,
        evidence: Evidence {
            residual: Some("R3-split".to_string()),
            predicate: Some("cover_complete".to_string()),
            causes,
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
