//! CT-300-COSUPPORT-CORE required suite — the certified planar coincidence
//! certificate, the Theorem 6 orientation table, and the three-way oracle.
//!
//! The harness under test is `truck123d/src/atlas/cosupport.rs`. The CT-000
//! spine (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this
//! Wave-3 leaf, and the packet's `write_allow` covers only the module and this
//! suite, so no module-registration edit is made (that would be a writeset
//! violation). The suite compiles `contract.rs` and `cosupport.rs` directly
//! with `#[path]` and re-exports them under an `atlas` module so the module's
//! `crate::atlas::contract` paths resolve exactly as they will once a later
//! integration packet registers it.
//!
//! The suite pins the frozen contracts: coplanar abutting boxes resolve with
//! antiparallel orientation and union contributes zero on the interface; two
//! coplanar parallel-oriented faces resolve per the Theorem 6 table; a
//! non-planar control hull answers `Unknown`; disjoint and distinct-plane pairs
//! answer `NoPositiveAreaOverlap`; a reparameterized in-plane frame answers
//! `Unknown`; and the overlap decomposition is deterministic. Geometry
//! expectations are independent closed forms, never re-derived through the
//! oracle.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/cosupport.rs"]
pub mod cosupport;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `CoSupportAnswer::refusal` mapping this suite exercises.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
        }
    }
    pub use crate::{contract, cosupport};
}

use atlas::contract::{CandidatePair, CoSupportAnswer, CoSupportOracle, Orientation};
use atlas::cosupport::{
    FoldOperation, PlanarCoSupportOracle, PlanarRegion, SharedContribution, planarity_certificate,
    theorem6,
};
use atlas::refusal::AtlasRefusal;

/// The absolute plane / overlap tolerance the fixtures are certified at.
const LENGTH_TOL: f64 = 1.0e-9;

// ---------------------------------------------------------------------------
// Fixtures: the planar faces of analytic boxes.
// ---------------------------------------------------------------------------

/// The `x = 1` face of the unit box `[0,1]^3`, outward normal `+x`.
fn face_x_plus(id: u64) -> PlanarRegion {
    PlanarRegion::rectangle(
        id,
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [[0.0, 1.0], [0.0, 1.0]],
    )
}

/// The `x = 1` face of the abutting unit box `[1,2] x [0,1]^2`, outward normal
/// `-x` (antiparallel to [`face_x_plus`]). Its frame covers the same world
/// square `y in [0,1], z in [0,1]`.
fn face_x_minus(id: u64) -> PlanarRegion {
    PlanarRegion::rectangle(
        id,
        [1.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [[0.0, 1.0], [0.0, 1.0]],
    )
}

/// A `z = 0` face with outward normal `-z` over the world square
/// `[x0, x0+extent] x [0, extent]`.
fn face_z_minus(id: u64, extent: f64, x0: f64) -> PlanarRegion {
    PlanarRegion::rectangle(
        id,
        [x0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [[0.0, extent], [0.0, extent]],
    )
}

/// A `z = 5` face with outward normal `+z` (a distinct parallel plane).
fn face_z_plus(id: u64) -> PlanarRegion {
    PlanarRegion::rectangle(
        id,
        [0.0, 0.0, 5.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [[0.0, 1.0], [0.0, 1.0]],
    )
}

/// A `z = 0` face whose in-plane frame is rotated 90 degrees from the
/// [`face_z_minus`] frame: a reparameterization of the same plane.
fn face_z_minus_reparameterized(id: u64) -> PlanarRegion {
    PlanarRegion::rectangle(
        id,
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
        [[0.0, 1.0], [0.0, 1.0]],
    )
}

/// A genuinely non-planar patch: its frame is the `z = 0` plane but one control
/// point sits `0.25` off the plane.
fn warped_patch(id: u64) -> PlanarRegion {
    PlanarRegion::rectangle(
        id,
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [[0.0, 1.0], [0.0, 1.0]],
    )
    .with_control(vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.5, 0.5, 0.25],
    ])
}

fn pair(left: u64, right: u64) -> CandidatePair {
    CandidatePair { left, right }
}

// ---------------------------------------------------------------------------
// Test 1: coplanar abutting boxes resolve antiparallel; union cancels.
// ---------------------------------------------------------------------------

#[test]
fn abutting_boxes_resolve_antiparallel_and_union_cancels() {
    let mut oracle = PlanarCoSupportOracle::new(LENGTH_TOL);
    oracle.insert(face_x_plus(1));
    oracle.insert(face_x_minus(2));

    match oracle.answer(pair(1, 2)) {
        CoSupportAnswer::Resolved {
            decomposition,
            orientations,
        } => {
            assert_eq!(decomposition.cells.len(), 1, "one shared face cell");
            assert_eq!(orientations, vec![Orientation::Opposite]);
        }
        other => panic!("expected a resolved antiparallel interface, got {other:?}"),
    }

    // Theorem 6 on the shared interface: union/intersection contribute zero,
    // difference keeps the A copy.
    assert_eq!(
        theorem6(FoldOperation::Union, Orientation::Opposite),
        SharedContribution::Cancelled
    );
    assert_eq!(
        theorem6(FoldOperation::Intersection, Orientation::Opposite),
        SharedContribution::Cancelled
    );
    assert_eq!(
        theorem6(FoldOperation::Difference, Orientation::Opposite),
        SharedContribution::OneCopy
    );
}

// ---------------------------------------------------------------------------
// Test 2: coplanar parallel-oriented faces resolve per the Theorem 6 table.
// ---------------------------------------------------------------------------

#[test]
fn parallel_duplicated_faces_resolve_per_theorem6() {
    let mut oracle = PlanarCoSupportOracle::new(LENGTH_TOL);
    oracle.insert(face_z_minus(3, 2.0, 0.0));
    oracle.insert(face_z_minus(4, 1.0, 0.0));

    match oracle.answer(pair(3, 4)) {
        CoSupportAnswer::Resolved {
            decomposition,
            orientations,
        } => {
            assert_eq!(decomposition.cells.len(), 1);
            assert_eq!(orientations, vec![Orientation::Same]);
        }
        other => panic!("expected a resolved parallel interface, got {other:?}"),
    }

    assert_eq!(
        theorem6(FoldOperation::Union, Orientation::Same),
        SharedContribution::OneCopy
    );
    assert_eq!(
        theorem6(FoldOperation::Intersection, Orientation::Same),
        SharedContribution::OneCopy
    );
    assert_eq!(
        theorem6(FoldOperation::Difference, Orientation::Same),
        SharedContribution::Cancelled
    );
}

// ---------------------------------------------------------------------------
// Test 3: a rotated non-planar pair answers Unknown and maps to the refusal.
// ---------------------------------------------------------------------------

#[test]
fn rotated_non_planar_pair_is_unknown() {
    let mut oracle = PlanarCoSupportOracle::new(LENGTH_TOL);
    oracle.insert(face_z_minus(3, 2.0, 0.0));
    oracle.insert(warped_patch(6));

    let answer = oracle.answer(pair(3, 6));
    assert_eq!(answer, CoSupportAnswer::UnknownPositiveAreaOverlap);
    assert_eq!(
        answer.refusal(),
        Some(AtlasRefusal::CoincidentSupportUncertified)
    );
}

// ---------------------------------------------------------------------------
// Test 4: disjoint pairs answer NoPositiveAreaOverlap, on and off the plane.
// ---------------------------------------------------------------------------

#[test]
fn disjoint_pairs_have_no_positive_area_overlap() {
    let mut oracle = PlanarCoSupportOracle::new(LENGTH_TOL);
    // Same plane, rectangles ten units apart on x.
    oracle.insert(face_z_minus(3, 2.0, 0.0));
    oracle.insert(face_z_minus(5, 1.0, 10.0));
    // A distinct parallel plane five units up.
    oracle.insert(face_z_plus(7));

    assert_eq!(
        oracle.answer(pair(3, 5)),
        CoSupportAnswer::NoPositiveAreaOverlap
    );
    assert_eq!(
        oracle.answer(pair(3, 7)),
        CoSupportAnswer::NoPositiveAreaOverlap
    );
    assert_eq!(oracle.answer(pair(3, 5)).refusal(), None);
}

// ---------------------------------------------------------------------------
// Test 5: a reparameterized (rotated in-plane) frame answers Unknown.
// ---------------------------------------------------------------------------

#[test]
fn reparameterized_in_plane_frame_is_unknown() {
    let mut oracle = PlanarCoSupportOracle::new(LENGTH_TOL);
    oracle.insert(face_z_minus(3, 2.0, 0.0));
    oracle.insert(face_z_minus_reparameterized(8));

    assert_eq!(
        oracle.answer(pair(3, 8)),
        CoSupportAnswer::UnknownPositiveAreaOverlap
    );
}

// ---------------------------------------------------------------------------
// Test 6: the overlap decomposition is deterministic and order-independent.
// ---------------------------------------------------------------------------

#[test]
fn overlap_decomposition_is_deterministic() {
    let mut oracle = PlanarCoSupportOracle::new(LENGTH_TOL);
    oracle.insert(face_x_plus(1));
    oracle.insert(face_x_minus(2));

    let first = oracle.answer(pair(1, 2));
    let second = oracle.answer(pair(1, 2));
    assert_eq!(first, second, "repeated answers must be identical");
    assert!(
        matches!(first, CoSupportAnswer::Resolved { .. }),
        "the abutting pair must resolve: {first:?}"
    );

    // Registration order must not change the answer.
    let mut reversed = PlanarCoSupportOracle::new(LENGTH_TOL);
    reversed.insert(face_x_minus(2));
    reversed.insert(face_x_plus(1));
    assert_eq!(reversed.answer(pair(1, 2)), first);
}

// ---------------------------------------------------------------------------
// Test 7: the certificate records its outward-rounded interval margin.
// ---------------------------------------------------------------------------

#[test]
fn planarity_certificate_records_the_interval_margin() {
    let region = face_z_minus(3, 2.0, 0.0);
    let certificate = planarity_certificate(&region, LENGTH_TOL).expect("a frame");
    assert!(certificate.certified);
    // The enclosure rounds the lower bound outward below zero, so the recorded
    // margin is `[slightly negative, ~0]`; the upper bound is the certificate.
    assert!(certificate.residual[1] >= 0.0);
    assert!(certificate.residual[1] <= LENGTH_TOL);

    let warped = planarity_certificate(&warped_patch(6), LENGTH_TOL).expect("a frame");
    assert!(!warped.certified);
    assert!(
        warped.residual[1] >= 0.25,
        "the off-plane control point must be enclosed: {:?}",
        warped.residual
    );
}

// ---------------------------------------------------------------------------
// Test 8: an unregistered id is honestly Unknown.
// ---------------------------------------------------------------------------

#[test]
fn unregistered_ids_answer_unknown() {
    let oracle = PlanarCoSupportOracle::new(LENGTH_TOL);
    assert_eq!(
        oracle.answer(pair(11, 12)),
        CoSupportAnswer::UnknownPositiveAreaOverlap
    );
}
