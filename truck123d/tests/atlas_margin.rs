//! CT-400-TRANSVERSALITY-MARGIN required suite — the certified rank margin
//! device for pair admission.
//!
//! The harness under test is `truck123d/src/atlas/margin.rs`. The CT-000 spine
//! (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this Wave-4
//! leaf, and the packet's `write_allow` covers only the module and this suite,
//! so no module-registration edit is made (the CT-202 precedent). The suite
//! compiles the module directly with `#[path]`; the module names only the
//! landed CT-000 contracts, which are included here alongside it, and a minimal
//! stand-in refusal vocabulary supplies the two slugs this suite exercises.
//!
//! The suite pins the packet's four done-when fixtures:
//!
//! (a) two boxes meeting at a transversal edge certify `Transversal` with a
//!     positive bound, reproducible bit-for-bit;
//! (b) a near-degenerate grazing pair (nearly coplanar planes) answers
//!     `RankUncertified` although its true margin is positive;
//! (c) a shared planar face answers `RankUncertified`, cross-checked against
//!     the CT-300 co-support oracle's `Resolved` answer for the same pair;
//! (d) an axis-aligned identity Jacobian certifies `sigma_min_lo = 1` exactly.
//!
//! Geometry expectations are independent closed forms, never re-derived through
//! the device.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/cosupport.rs"]
pub mod cosupport;

#[path = "../src/atlas/margin.rs"]
pub mod margin;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the refusal mappings this suite exercises.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
        }
    }
    pub use crate::{contract, cosupport, margin};
}

use atlas::contract::{CandidatePair, CoSupportAnswer, CoSupportOracle, TraceSpanResidual};
use atlas::cosupport::{PlanarCoSupportOracle, PlanarRegion};
use atlas::margin::{ContactJacobian, RankMargin};
use atlas::refusal::AtlasRefusal;

// ---------------------------------------------------------------------------
// Residual helpers (the landed Φ evaluation surface).
// ---------------------------------------------------------------------------

/// A point (exact) partial over the parameter box.
fn point(value: f64, id: u64) -> TraceSpanResidual {
    TraceSpanResidual::new(value, value, id, 0)
}

/// An interval partial over the parameter box.
fn span(lo: f64, hi: f64, id: u64) -> TraceSpanResidual {
    TraceSpanResidual::new(lo, hi, id, 0)
}

/// One Jacobian column: three contact-residual components.
fn column(values: [f64; 3], base: u64) -> Vec<TraceSpanResidual> {
    vec![
        point(values[0], base),
        point(values[1], base + 1),
        point(values[2], base + 2),
    ]
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// Two boxes meeting at a transversal edge, at dihedral angle `phi`.
///
/// Face A is the `z = 0` plane with tangents `e_x, e_y`. Face B is the plane
/// through the same origin with normal `(sin phi, 0, cos phi)`, tangents
/// `e_y` (the shared edge direction) and `(-cos phi, 0, sin phi)`. The contact
/// Jacobian is `DG = [u_A, v_A, -u_B, -v_B]`, so
/// `J Jᵀ = [[1+cos²phi, 0, -sin phi cos phi], [0, 2, 0],
/// [-sin phi cos phi, 0, sin²phi]]`, whose eigenvalues are `2`, `1 + cos phi`
/// and `1 - cos phi`; the true rank margin is therefore
/// `sigma_min_true = sqrt(1 - cos phi)`.
fn edge_jacobian(phi: f64) -> ContactJacobian {
    let (sin, cos) = phi.sin_cos();
    ContactJacobian::from_residual_columns(&[
        column([1.0, 0.0, 0.0], 1),
        column([0.0, 1.0, 0.0], 4),
        column([0.0, -1.0, 0.0], 7),
        column([cos, 0.0, -sin], 10),
    ])
}

/// The true rank margin of [`edge_jacobian`] for `0 <= phi <= pi/2`.
fn edge_sigma_min_true(phi: f64) -> f64 {
    (1.0 - phi.cos()).sqrt()
}

/// A shared planar face: both boxes abut on the `x = 1` plane, so their
/// tangent planes coincide and `DG` has rank two.
fn coplanar_face_jacobian() -> ContactJacobian {
    ContactJacobian::from_residual_columns(&[
        column([0.0, 1.0, 0.0], 1),
        column([0.0, 0.0, 1.0], 4),
        column([0.0, 1.0, 0.0], 7),
        column([0.0, 0.0, -1.0], 10),
    ])
}

/// The axis-aligned identity contact Jacobian.
fn identity_jacobian() -> ContactJacobian {
    ContactJacobian::from_residual_columns(&[
        column([1.0, 0.0, 0.0], 1),
        column([0.0, 1.0, 0.0], 4),
        column([0.0, 0.0, 1.0], 7),
    ])
}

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
/// `-x` (antiparallel to [`face_x_plus`]).
fn face_x_minus(id: u64) -> PlanarRegion {
    PlanarRegion::rectangle(
        id,
        [1.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [[0.0, 1.0], [0.0, 1.0]],
    )
}

// ---------------------------------------------------------------------------
// (a) A transversal edge certifies a positive, deterministic bound.
// ---------------------------------------------------------------------------

#[test]
fn transversal_edge_certifies_and_is_bit_for_bit_deterministic() {
    let phi = std::f64::consts::FRAC_PI_3; // 60 degrees
    let certificate = edge_jacobian(phi).certify();

    let sigma_min_lo = certificate
        .sigma_min_lo()
        .expect("the 60-degree edge must certify transversality");
    assert!(
        sigma_min_lo > 0.0,
        "the certified bound must be strictly positive: {sigma_min_lo}"
    );
    assert!(certificate.is_transversal());

    let sigma_min_true = edge_sigma_min_true(phi);
    let ratio = sigma_min_lo / sigma_min_true;
    assert!(
        ratio > 0.0 && ratio <= 1.0,
        "the certified bound must be a sound (not over-tight) fraction of the \
         true margin: ratio {ratio}"
    );
    eprintln!(
        "CT-400 fixture (a): sigma_min_lo={sigma_min_lo:.17e} \
         sigma_min_true={sigma_min_true:.17e} ratio={ratio:.17e}"
    );

    // Bit-for-bit reproducibility of the recorded bound and the whole record.
    let rebuilt = edge_jacobian(phi).certify();
    assert_eq!(
        certificate, rebuilt,
        "the certificate must rebuild identically"
    );
    assert_eq!(
        sigma_min_lo.to_bits(),
        rebuilt.sigma_min_lo().unwrap().to_bits(),
        "the recorded bound must reproduce bit-for-bit"
    );
    for (left, right) in certificate.normal.iter().zip(rebuilt.normal.iter()) {
        assert_eq!(left[0].to_bits(), right[0].to_bits());
        assert_eq!(left[1].to_bits(), right[1].to_bits());
    }
}

// ---------------------------------------------------------------------------
// (b) A near-degenerate grazing pair refuses although its true margin is > 0.
// ---------------------------------------------------------------------------

#[test]
fn grazing_pair_is_rank_uncertified() {
    // Planes meeting at 1e-3 rad: the true margin is ~7e-4, far from zero in
    // exact arithmetic but below what the Gershgorin enclosure can resolve.
    let phi = 1.0e-3;
    let sigma_min_true = edge_sigma_min_true(phi);
    assert!(
        sigma_min_true > 0.0 && sigma_min_true < 1.0e-2,
        "the grazing fixture must have a small positive true margin: {sigma_min_true}"
    );

    let certificate = edge_jacobian(phi).certify();
    assert_eq!(
        certificate.answer,
        RankMargin::RankUncertified,
        "the enclosure must refuse a grazing pair: {:?}",
        certificate.gershgorin
    );
    assert!(certificate.lambda_min_lo <= 0.0);
    assert_eq!(
        certificate.answer.refusal(),
        Some(AtlasRefusal::TransversalityUncertified)
    );
}

/// A genuinely interval-valued partial (the Φ evaluation varies over the box)
/// must also degrade to `RankUncertified` when the enclosure straddles zero.
#[test]
fn interval_valued_partial_degrades_to_rank_uncertified() {
    let jacobian = ContactJacobian::from_residual_columns(&[
        vec![span(-0.1, 1.0, 1), point(0.0, 2), point(0.0, 3)],
        vec![point(0.0, 4), point(1.0, 5), point(0.0, 6)],
        vec![point(0.0, 7), point(0.0, 8), point(1.0, 9)],
    ]);
    let certificate = jacobian.certify();
    assert_eq!(certificate.answer, RankMargin::RankUncertified);
    assert!(certificate.lambda_min_lo < 0.0);
}

// ---------------------------------------------------------------------------
// (c) A shared planar face refuses, and the CT-300 oracle owns the case.
// ---------------------------------------------------------------------------

#[test]
fn shared_planar_face_is_rank_uncertified_and_cosupport_owns_it() {
    // The CT-300 co-support oracle certifies the abutting planar interface.
    let mut oracle = PlanarCoSupportOracle::new(1.0e-9);
    oracle.insert(face_x_plus(1));
    oracle.insert(face_x_minus(2));
    let answer = oracle.answer(CandidatePair { left: 1, right: 2 });
    assert!(
        matches!(answer, CoSupportAnswer::Resolved { .. }),
        "the CT-300 oracle must own the coincident planar face: {answer:?}"
    );

    // The rank-margin device refuses the same pair: rank two, not three.
    let certificate = coplanar_face_jacobian().certify();
    assert_eq!(certificate.answer, RankMargin::RankUncertified);
    assert_eq!(certificate.lambda_min_lo, 0.0);
    assert_eq!(
        certificate.answer.refusal(),
        Some(AtlasRefusal::TransversalityUncertified)
    );

    // The two devices agree on ownership: the oracle resolves, the margin
    // refuses, and neither claims the other's answer.
    assert!(answer.refusal().is_none());
    assert!(certificate.answer.refusal().is_some());
}

// ---------------------------------------------------------------------------
// (d) The axis-aligned identity certifies exactly one.
// ---------------------------------------------------------------------------

#[test]
fn identity_jacobian_certifies_exactly_one() {
    let certificate = identity_jacobian().certify();
    assert_eq!(
        certificate.answer,
        RankMargin::Transversal { sigma_min_lo: 1.0 },
        "outward rounding must not round the exact identity case"
    );
    assert_eq!(certificate.lambda_min_lo, 1.0);
    assert_eq!(certificate.sigma_min_lo(), Some(1.0));
    assert_eq!(certificate.dimension, 3);
    for row in &certificate.gershgorin {
        assert_eq!(row.diagonal_lo, 1.0);
        assert_eq!(row.radius, 0.0);
        assert_eq!(row.lower_bound, 1.0);
    }
}

// ---------------------------------------------------------------------------
// Supporting: the answer shape and the refusal mapping.
// ---------------------------------------------------------------------------

#[test]
fn rank_margin_refusal_mapping_is_total() {
    assert_eq!(
        RankMargin::RankUncertified.refusal(),
        Some(AtlasRefusal::TransversalityUncertified)
    );
    assert_eq!(
        RankMargin::Transversal { sigma_min_lo: 2.0 }.refusal(),
        None
    );
    assert_eq!(
        RankMargin::Transversal { sigma_min_lo: 2.0 }.sigma_min_lo(),
        Some(2.0)
    );
    assert_eq!(RankMargin::RankUncertified.sigma_min_lo(), None);
    assert!(RankMargin::Transversal { sigma_min_lo: 2.0 }.is_transversal());
    assert!(!RankMargin::RankUncertified.is_transversal());
}

/// The identity fixture at 4x4 must also certify exactly one (the device is
/// generic over the contact-system dimension).
#[test]
fn four_by_four_identity_certifies_exactly_one() {
    let columns: Vec<Vec<TraceSpanResidual>> = (0..4)
        .map(|axis| {
            let mut values = [0.0; 4];
            values[axis] = 1.0;
            values
                .into_iter()
                .enumerate()
                .map(|(row, value)| point(value, 100 + (axis * 4 + row) as u64))
                .collect()
        })
        .collect();
    let certificate = ContactJacobian::from_residual_columns(&columns).certify();
    assert_eq!(
        certificate.answer,
        RankMargin::Transversal { sigma_min_lo: 1.0 }
    );
}
