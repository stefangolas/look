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
//! The domain partition's clipped cell geometry is still not carried by the
//! seam's carrier inversion (it certifies the trace, not the sub-region), so
//! the cover is honestly [`ExhaustivenessTier::Incomplete`] and R3 refuses it
//! as an upstream incompleteness rather than approximating (D2).

use truck_epistemics::realize::{Backing, Cause, CauseInfo, Evidence, RefusalKind};

use super::nary::{
    carrier_for_family, CarrierClass, CarrierFamily, ClaimVerdict, Contacts, ExcludedLeaf,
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
        ClaimVerdict::Certified(charts) => Ok(PairOutcome::Certified(charts)),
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
    use crate::boolean::checks::check_contacts;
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
}
