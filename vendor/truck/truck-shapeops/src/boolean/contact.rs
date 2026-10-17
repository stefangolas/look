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
//! RZ-30 (amendment 2) lands the surface-kind dispatch and the broadphase. The
//! seam carries a `CarrierClass` **tag** only (no spline-carrier geometry), so a
//! spline-tagged face refuses `NotBuilt { link: "R2-contact" }` before any
//! tracer runs; the certified analytic trace (and the H1 conversion) is
//! deferred to RZ-40, which widens the carrier geometry. R2 therefore emits the
//! intersection cover honestly marked [`ExhaustivenessTier::Incomplete`], with
//! every broadphase candidate pair carried as a typed
//! [`PairOutcome::Unresolved`]. Marching is an optimization, never the
//! completeness authority (P4.1).

use truck_epistemics::realize::Cause;

use super::nary::{
    not_built, CarrierClass, Contacts, ExcludedLeaf, ExhaustivenessTier, FaceIncidencePair,
    FacePairContact, FaceRef, IntersectionCover, LeafSolid, PairOutcome, TraceFailure,
};

/// The certified contacts over every broadphase-overlapping face pair, together
/// with the adjudicated intersection cover.
///
/// Surface-kind dispatch is LOCAL to R2 (RZ-30): a spline-tagged authored face
/// refuses `NotBuilt { link: "R2-contact" }` before any tracer runs. For the
/// analytic tags the certified trace is deferred (H1 -> RZ-40), so every
/// broadphase candidate is a typed `Unresolved` pair and the cover carries the
/// typed exclusion witnesses under `Incomplete`.
// @theorem S0-S5
pub fn nary_contact(leaves: &[LeafSolid]) -> Result<Contacts, Cause> {
    // Surface-kind dispatch: the seam carries a carrier-class tag only, so a
    // spline-tagged face cannot be traced here and refuses honestly.
    for leaf in leaves {
        for face in leaf.boundary().faces() {
            if face
                .carriers()
                .iter()
                .any(|carrier| *carrier == CarrierClass::Spline)
            {
                return Err(not_built("R2-contact"));
            }
        }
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
                    pairs.push(FacePairContact::new(
                        left_ref,
                        right_ref,
                        PairOutcome::Unresolved(trace_deferred()),
                    ));
                    incidence.push(FaceIncidencePair::new(left_ref, right_ref));
                }
            }
        }
    }

    // The domain partition: no analytic regular leaf is certified in this
    // packet (the certified tracer lands with H1 in RZ-40), so every authored
    // face is an excluded leaf with its typed witness. The cover is honestly
    // incomplete, never a completeness certificate.
    let mut excluded: Vec<ExcludedLeaf> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face in 0..leaf.boundary().faces().len() {
            excluded.push(ExcludedLeaf::new(leaf_index, face as u32, trace_deferred()));
        }
    }
    let cover = IntersectionCover::from_parts(
        Vec::new(),
        excluded,
        incidence,
        ExhaustivenessTier::Incomplete,
    );
    Ok(Contacts::from_parts(pairs, cover))
}

/// The typed non-certification of one pair / cell: the analytic tracer is
/// deferred with the H1 conversion to RZ-40 (the seam carries a carrier tag
/// only, so R2 cannot reach the tracer's call site).
fn trace_deferred() -> TraceFailure {
    TraceFailure::new(
        "R2-contact",
        "analytic certification deferred to RZ-40 (H1 carrier seam)",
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
