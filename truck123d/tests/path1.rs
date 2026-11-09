//! PATHFIX-1 Stage 1 contracts: honest grades and R3 face conservation.

#![deny(clippy::unwrap_used)]

use truck_epistemics::realize::{CauseInfo, RefusalKind};
use truck_epistemics::P2Grade;
use truck_shapeops::boolean::contact::nary_contact;
use truck_shapeops::boolean::nary::{
    CarrierClass, Contacts, ExhaustivenessTier, ExcludedLeaf, IntersectionCover, LeafBoundary,
    LeafSolid, TraceFailure,
};
use truck_shapeops::boolean::nsplit::nary_split;

fn box_boundary(lo: [f64; 3], hi: [f64; 3]) -> LeafBoundary {
    let corners = [
        [lo[0], lo[1], lo[2]],
        [hi[0], lo[1], lo[2]],
        [hi[0], hi[1], lo[2]],
        [lo[0], hi[1], lo[2]],
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [hi[0], hi[1], hi[2]],
        [lo[0], hi[1], hi[2]],
    ];
    let quads = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    LeafBoundary::from_parts(
        corners.to_vec(),
        quads
            .iter()
            .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
            .collect(),
    )
    .expect("the synthetic box is closed and oriented")
}

fn box_leaf(leaf: usize, lo: [f64; 3], hi: [f64; 3]) -> LeafSolid {
    LeafSolid::from_boundary(leaf as u64, box_boundary(lo, hi))
}

/// A whole-face cell reached only by the centre-sample route is never
/// `Certified`: the sample is a label, not a contraction.
#[test]
fn a_whole_face_cell_is_never_certified_from_the_centre_sample() {
    let leaves = vec![box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])];
    let contacts = nary_contact(&leaves).expect("the analytic box certifies at R2");
    let fragments = nary_split(&leaves, &contacts).expect("the box splits");
    assert!(
        fragments
            .fragments()
            .iter()
            .all(|fragment| !matches!(fragment.grade(), P2Grade::Certified)),
        "a centre-sampled whole face must be FloatDecided, not Certified"
    );
}

/// A face with only a graded excluded cell and no regular cell is a refusal
/// naming that face; a graded band is not coverage of the face.
#[test]
fn a_face_with_only_a_graded_exclusion_refuses_and_names_the_face() {
    let leaves = vec![box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])];
    let witness = TraceFailure::new("R2-contact", "graded exclusion fixture");
    let excluded = ExcludedLeaf::graded(0, 0, witness, P2Grade::FloatDecided)
        .expect("a FloatDecided exclusion is admitted");
    let contacts = Contacts::from_parts(
        Vec::new(),
        IntersectionCover::from_parts(
            Vec::new(),
            vec![excluded],
            Vec::new(),
            ExhaustivenessTier::Incomplete,
        ),
    );
    let cause = nary_split(&leaves, &contacts).expect_err("an uncovered face refuses R3");
    assert_eq!(cause.kind(), RefusalKind::ClassificationParity);
    let rendered = cause.evidence().causes.join("\n");
    assert!(rendered.contains("uncovered_faces count="), "{rendered}");
    assert!(rendered.contains("(leaf=0,face=0)"), "{rendered}");
}

/// The G-1 thin-hole case is unchanged: a face that keeps its regular cell may
/// also carry a graded excluded band.
#[test]
fn a_graded_band_on_a_face_that_keeps_its_regular_cell_still_passes() {
    let leaves = vec![box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])];
    let base = nary_contact(&leaves).expect("the analytic box certifies at R2");
    let regular = base.cover().regular().to_vec();
    let witness = TraceFailure::new("R2-contact", "thin graded band fixture");
    let band = ExcludedLeaf::graded(0, 0, witness, P2Grade::FloatDecided)
        .expect("a FloatDecided exclusion is admitted");
    let contacts = Contacts::from_parts(
        Vec::new(),
        IntersectionCover::from_parts(
            regular,
            vec![band],
            Vec::new(),
            ExhaustivenessTier::Incomplete,
        ),
    );
    let fragments = nary_split(&leaves, &contacts).expect("a regular cell still covers the face");
    assert_eq!(fragments.len(), 6);
}

/// Every authored face of a closed box is accounted for: R3 conservation has no
/// remainder on a complete box cover.
#[test]
fn every_authored_face_is_accounted_for_on_a_box() {
    let leaves = vec![box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])];
    let contacts = nary_contact(&leaves).expect("the analytic box certifies at R2");
    let fragments = nary_split(&leaves, &contacts).expect("every face is covered");
    assert_eq!(fragments.len(), leaves[0].boundary().faces().len());
}
