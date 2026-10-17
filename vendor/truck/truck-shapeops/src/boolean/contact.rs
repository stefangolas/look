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
//! The spline family is the recorded capability gap (§13.3): the RZ-29
//! boundary carries carrier tags and loop vertices, not the rational control
//! net the B-spline carrier needs for a complete spline×spline cover. R2
//! therefore refuses that family honestly at R2 with the named face pair and
//! a §17 kind, never by handing an approximate cover to R3.
//!
//! The domain partition's clipped cell geometry is still not carried by the
//! seam's carrier inversion (it certifies the trace, not the sub-region), so
//! the cover is honestly [`ExhaustivenessTier::Incomplete`] and R3 refuses it
//! as an upstream incompleteness rather than approximating (D2).

use truck_epistemics::realize::{Backing, Cause, CauseInfo, Evidence, RefusalKind};

use super::nary::{
    carrier_for_family, Carrier, CarrierClass, CarrierFamily, ClaimVerdict, Contacts, ExcludedLeaf,
    ExhaustivenessTier, FaceIncidencePair, FacePairContact, FaceRef, IntersectionCover, LeafSolid,
    PairOutcome, TraceFailure, CARRIER_LINK,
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
    // The spline family's certified cover is the recorded §13.3 gap: name the
    // first authored spline cell (and a cross-leaf partner when one exists) and
    // refuse at R2 rather than passing an approximate cover downstream.
    if let Some((left, right, class)) = first_spline_cell(leaves) {
        return Err(spline_contact_incomplete(left, right, class));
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

    // The domain partition: the seam inversion certifies traces per pair, but
    // the clipped regular-leaf cell geometry is not part of the RZ-29 carrier
    // data, so every authored face is an excluded cell with its typed witness.
    // The cover is honestly incomplete, never a completeness certificate.
    let mut excluded: Vec<ExcludedLeaf> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face in 0..leaf.boundary().faces().len() {
            excluded.push(ExcludedLeaf::new(
                leaf_index,
                face as u32,
                cell_geometry_deferred(),
            ));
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

/// The residual carrier family selected by one authored face's carrier class.
///
/// This is R2's class-only dispatch: the highest-ranked class on the face
/// selects the family (spline > conic > circle > line), and the family owns
/// the carrier body. `None` when the face index is not real.
fn face_family(leaves: &[LeafSolid], reference: FaceRef) -> Option<CarrierFamily> {
    let leaf = leaves.get(reference.leaf())?;
    let face = leaf.boundary().faces().get(reference.face() as usize)?;
    if face.carriers().contains(&CarrierClass::Spline) {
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

/// The first spline-family authored cell, with a cross-leaf partner cell when
/// one exists. The pair ordering is deterministic (leaf, face ascending).
fn first_spline_cell(
    leaves: &[LeafSolid],
) -> Option<((usize, u32), Option<(usize, u32)>, CarrierClass)> {
    let mut first: Option<(usize, u32)> = None;
    let mut second: Option<(usize, u32)> = None;
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for face_index in 0..leaf.boundary().faces().len() {
            let reference = FaceRef::new(leaf_index, face_index as u32);
            let Some(family) = face_family(leaves, reference) else {
                continue;
            };
            if family != CarrierFamily::BSpline {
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
        ClaimVerdict::Certified(charts) => Ok(PairOutcome::Certified(charts)),
        ClaimVerdict::Refuted(failure) => Ok(PairOutcome::Refused(failure)),
        ClaimVerdict::Uncertifiable(cause) if cause.backing() == Backing::NotBuilt => Ok(
            PairOutcome::Unresolved(TraceFailure::new(CARRIER_LINK, cause_detail(&cause))),
        ),
        ClaimVerdict::Uncertifiable(cause) => Err(named_carrier_refusal(carrier, pair, &cause)),
    }
}

/// The named R2 refusal of a carrier-owned pair the impl cannot certify.
fn named_carrier_refusal(carrier: &dyn Carrier, pair: FaceIncidencePair, cause: &Cause) -> Cause {
    let left = pair.left();
    let right = pair.right();
    Cause::Local {
        backing: cause.backing(),
        kind: cause.kind(),
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(CARRIER_LINK.to_string()),
            predicate: Some(format!(
                "carrier {:?} cannot certify leaf {} face {} x leaf {} face {}",
                carrier.class(),
                left.leaf(),
                left.face(),
                right.leaf(),
                right.face()
            )),
            causes: vec![cause_detail(cause)],
            ..Evidence::default()
        },
        partial: None,
    }
}

/// The honest §13.3 refusal: certified spline×spline contact is incomplete on
/// the seam's authored data, so R2 names the cell pair and stops here.
fn spline_contact_incomplete(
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
                "certified spline x spline contact incomplete on leaf {} face {}{partner} ({class:?}): the RZ-29 boundary carries carrier tags and loop vertices, not the rational control net the BSpline carrier needs",
                left.0, left.1
            )),
            causes: vec![
                "spline-family cover certification is the recorded RZ-40 capability gap".to_string(),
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
    use crate::boolean::checks::check_contacts;
    use crate::boolean::nary::LeafBoundary;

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
    }
}
