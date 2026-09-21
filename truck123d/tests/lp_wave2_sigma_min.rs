//! LP-WAVE2-SIGMA-MIN required suite — the `3 x 4` characteristic-Jacobian
//! adapter over the landed certified rank-margin device.
//!
//! Wave II.3. The device (`certify_rank_margin`, `atlas/margin.rs`) already
//! exists but is consumed only through the 2x3/2x2 `from_entries` adapters.
//! This packet adds the ADAPTER (not a device): a `3 x 4` characteristic
//! Jacobian enters the same `from_entries` unchanged, so the certified
//! `sigma_min` floor is available to the per-leaf regularity check the Wave III
//! absence theorem consumes.
//!
//! The `contract`, `chart_inclusion`, `margin`, and `characteristic` leaves are
//! compiled here directly with `#[path]` and re-exported under an `atlas`
//! module, so the modules' `crate::atlas::...` paths resolve exactly as they do
//! in the crate (the LP-ADM-2N2 / CT-400 precedent).
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) the adapter on a certified-transversal fixture yields
//!     `RankMargin::Transversal` with `sigma_min_lo > 0`, matching the landed
//!     2x3 path's answer on the same system reduced;
//! (b) a rank-deficient fixture yields `RankUncertified` (never a false floor);
//! (c) the census counters are additive through the leaf accumulation and the
//!     new keys append at the END of the `SeedCensus` key list;
//! (d) zero verdict drift on the fixture batteries.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

#[path = "../src/atlas/margin.rs"]
pub mod margin;

#[path = "../src/atlas/characteristic.rs"]
pub mod characteristic;

mod atlas {
    pub use crate::{characteristic, chart_inclusion, contract, margin};

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the refusal mapping the margin device exercises.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
        }
    }
}

use atlas::characteristic::{
    BoundarySeed, Box4, CharacteristicConfig, CharacteristicPair, Point4, SeedCensus, SeedSet,
    seed_pair, seed_pair_over_leaves,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::margin::{
    ContactJacobian, Iv, RankMargin, certify_characteristic_regularity, certify_rank_margin,
};

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the leaf's private outward-rounded operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_add(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

/// A row-major point-interval `3 x 4` characteristic Jacobian.
fn jacobian3x4(rows: [[f64; 4]; 3]) -> [[Iv; 4]; 3] {
    rows.map(|row| row.map(deg))
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

fn unit_box() -> Box4 {
    [[0.0, 1.0]; 4]
}

// ---------------------------------------------------------------------------
// (a) The adapter certifies a transversal characteristic Jacobian.
// ---------------------------------------------------------------------------

/// A block system whose `3 x 3` Gram `J Jᵀ` is the diagonal `diag(4, 9, 16)`:
/// the adapter answers `sigma_min_lo = 2` exactly, and the same system reduced
/// to the landed 2x3 shape answers the same floor.
#[test]
fn adapter_certifies_a_transversal_characteristic_jacobian() {
    let jacobian = jacobian3x4([
        [2.0, 0.0, 0.0, 0.0],
        [0.0, 3.0, 0.0, 0.0],
        [0.0, 0.0, 4.0, 0.0],
    ]);
    let certificate = certify_characteristic_regularity(&jacobian);
    assert!(
        certificate.is_transversal(),
        "the block system must certify transversality: {certificate:?}"
    );
    let sigma_min_lo = certificate
        .sigma_min_lo()
        .expect("a transversal certificate carries a floor");
    assert!(
        sigma_min_lo > 0.0,
        "the certified floor must be strictly positive: {sigma_min_lo}"
    );
    assert_eq!(sigma_min_lo, 2.0);
    assert_eq!(certificate.dimension, 3);
    assert_eq!(certificate.answer.refusal(), None);

    // The landed 2x3 path on the same system reduced (the first two rows
    // restricted to the first three columns) answers the same floor.
    let reduced = ContactJacobian::from_entries(
        2,
        3,
        vec![deg(2.0), deg(0.0), deg(0.0), deg(0.0), deg(3.0), deg(0.0)],
    );
    let reduced_floor = certify_rank_margin(&reduced)
        .sigma_min_lo()
        .expect("the reduced system certifies");
    assert_eq!(
        sigma_min_lo, reduced_floor,
        "the adapter must agree with the landed 2x3 path on the reduced system"
    );
}

/// The `3 x 4` contact Jacobian of two planes meeting at dihedral angle `phi`
/// (the CT-400 `edge_jacobian` fixture, row-major): `J Jᵀ` has eigenvalues
/// `2`, `1 + cos phi`, `1 - cos phi`, so the true margin is `sqrt(1 - cos phi)`.
fn edge_jacobian(phi: f64) -> [[Iv; 4]; 3] {
    let (sin, cos) = phi.sin_cos();
    jacobian3x4([
        [1.0, 0.0, 0.0, cos],
        [0.0, 1.0, -1.0, 0.0],
        [0.0, 0.0, 0.0, -sin],
    ])
}

#[test]
fn adapter_certifies_a_nontrivial_transversal_floor() {
    let phi = std::f64::consts::FRAC_PI_3; // 60 degrees
    let certificate = certify_characteristic_regularity(&edge_jacobian(phi));
    let sigma_min_lo = certificate
        .sigma_min_lo()
        .expect("the 60-degree edge must certify transversality");
    assert!(sigma_min_lo > 0.0);
    let sigma_min_true = (1.0 - phi.cos()).sqrt();
    let ratio = sigma_min_lo / sigma_min_true;
    assert!(
        ratio > 0.0 && ratio <= 1.0,
        "the certified floor must be a sound fraction of the true margin: {ratio}"
    );

    // Rebuilding the certificate is bit-for-bit deterministic.
    let rebuilt = certify_characteristic_regularity(&edge_jacobian(phi));
    assert_eq!(certificate, rebuilt);
    assert_eq!(
        sigma_min_lo.to_bits(),
        rebuilt.sigma_min_lo().unwrap().to_bits()
    );
}

// ---------------------------------------------------------------------------
// (b) A rank-deficient characteristic Jacobian is never given a false floor.
// ---------------------------------------------------------------------------

#[test]
fn adapter_refuses_a_rank_deficient_characteristic_jacobian() {
    // Rows 0 and 1 sum to row 2: the `3 x 3` Gram is singular.
    let jacobian = jacobian3x4([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0, 0.0],
    ]);
    let certificate = certify_characteristic_regularity(&jacobian);
    assert_eq!(
        certificate.answer,
        RankMargin::RankUncertified,
        "a rank-deficient system must never be given a floor: {:?}",
        certificate.gershgorin
    );
    assert_eq!(
        certificate.sigma_min_lo(),
        None,
        "RankUncertified carries no floor"
    );
    assert!(certificate.lambda_min_lo <= 0.0);
    assert_eq!(
        certificate.answer.refusal(),
        Some(atlas::refusal::AtlasRefusal::TransversalityUncertified)
    );
}

/// An interval-valued enclosure that straddles zero must also refuse.
#[test]
fn adapter_refuses_an_enclosure_that_straddles_zero() {
    let jacobian = [
        [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
        [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
        [deg(0.0), deg(0.0), [-0.1, 1.0], deg(0.0)],
    ];
    let certificate = certify_characteristic_regularity(&jacobian);
    assert_eq!(certificate.answer, RankMargin::RankUncertified);
    assert!(certificate.lambda_min_lo < 0.0);
}

// ---------------------------------------------------------------------------
// (c) The census counters accumulate additively over the leaves.
// ---------------------------------------------------------------------------

fn empty_seed_set(consults: usize, certified: usize) -> SeedSet {
    SeedSet {
        boundary: Vec::new(),
        critical: Vec::new(),
        census: SeedCensus {
            regularity_consults: consults,
            regularity_certified: certified,
            ..SeedCensus::default()
        },
    }
}

fn seed_set_with_seed(consults: usize, certified: usize) -> SeedSet {
    SeedSet {
        boundary: vec![BoundarySeed {
            face: 0,
            point: [0.5; 4],
            domain: unit_box(),
            edge_corner: false,
        }],
        critical: Vec::new(),
        census: SeedCensus {
            regularity_consults: consults,
            regularity_certified: certified,
            ..SeedCensus::default()
        },
    }
}

#[test]
fn regularity_counters_accumulate_additively_over_leaves() {
    let leaves = [unit_box(), unit_box(), unit_box()];
    let mut plan = [1usize, 2, 3].into_iter();
    let failure = seed_pair_over_leaves(&leaves, |_leaf| {
        let consults = plan.next().expect("one plan entry per leaf");
        Ok(empty_seed_set(consults, consults - 1))
    })
    .expect_err("all-empty leaves refuse typed");
    assert_eq!(failure.census.seed_leaf_boxes, 3);
    assert_eq!(failure.census.seeds.regularity_consults, 6);
    assert_eq!(failure.census.seeds.regularity_certified, 3);
}

#[test]
fn regularity_counters_accumulate_on_the_certified_path_too() {
    let leaves = [unit_box(), unit_box(), unit_box()];
    let mut index = 0usize;
    let (set, census) = seed_pair_over_leaves(&leaves, |_leaf| {
        let this = index;
        index += 1;
        if this == 0 {
            Ok(seed_set_with_seed(1, 1))
        } else {
            Ok(empty_seed_set(1, 0))
        }
    })
    .expect("one certifying leaf certifies the pair");
    assert!(!set.boundary.is_empty());
    assert_eq!(census.seed_leaf_certified, 1);
    assert_eq!(census.seeds.regularity_consults, 3);
    assert_eq!(census.seeds.regularity_certified, 1);
}

/// The new keys append at the END of the `SeedCensus` key list, and the
/// production per-leaf call site is present (the `#[cfg(not(test))]` gate the
/// established `#[path]` spine harnesses require).
#[test]
fn regularity_keys_append_at_the_seed_census_surface() {
    let source = include_str!("../src/atlas/characteristic.rs");
    let last_landed = source
        .find("pub face_interval_capped: usize")
        .expect("the last pre-packet SeedCensus key");
    let consults = source
        .find("pub regularity_consults: usize")
        .expect("the appended consults key");
    let certified = source
        .find("pub regularity_certified: usize")
        .expect("the appended certified key");
    assert!(
        last_landed < consults && consults < certified,
        "the regularity keys must append after the landed keys"
    );
    assert!(
        source.contains("target.regularity_consults += source.regularity_consults"),
        "the accumulate path must sum the consults counter"
    );
    assert!(
        source.contains("target.regularity_certified += source.regularity_certified"),
        "the accumulate path must sum the certified counter"
    );
    assert!(
        source.contains("certify_characteristic_regularity"),
        "the per-leaf call site must consume the adapter"
    );

    // The adapter is glue only: it builds the 3x4 ContactJacobian through the
    // existing from_entries and delegates to the landed device.
    let margin = include_str!("../src/atlas/margin.rs");
    assert!(margin.contains("pub fn certify_characteristic_regularity"));
    assert!(margin.contains("from_entries(3, 4"));
    assert!(margin.contains("certify_rank_margin(&ContactJacobian::from_entries(3, 4"));
}

// ---------------------------------------------------------------------------
// (d) Zero verdict drift: a regular affine fixture seeds deterministically and
// the adapter is a pure function.
// ---------------------------------------------------------------------------

const EPS: f64 = 0.5;

/// `F(x) = (x_0 - 1/2 + EPS (x_3 - 1/2), x_1 - 1/2 + EPS (x_3 - 1/2),
/// x_2 - 1/2 + EPS (x_3 - 1/2))`, an affine pair whose constant Jacobian
/// `[[1,0,0,EPS],[0,1,0,EPS],[0,0,1,EPS]]` has every `3 x 3` minor nonzero and
/// a diagonally dominant Gram, so the root at the box centre is regular.
struct EpsilonPair;

impl CharacteristicPair for EpsilonPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let shift = EPS * (x[3] - 0.5);
        [x[0] - 0.5 + shift, x[1] - 0.5 + shift, x[2] - 0.5 + shift]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let shift = iv_mul(deg(EPS), iv_sub(b[3], deg(0.5)));
        [
            iv_add(iv_sub(b[0], deg(0.5)), shift),
            iv_add(iv_sub(b[1], deg(0.5)), shift),
            iv_add(iv_sub(b[2], deg(0.5)), shift),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        jacobian3x4([
            [1.0, 0.0, 0.0, EPS],
            [0.0, 1.0, 0.0, EPS],
            [0.0, 0.0, 1.0, EPS],
        ])
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(-EPS), deg(EPS), deg(0.0)]
    }
}

#[test]
fn fixture_verdicts_are_deterministic_and_undrifted() {
    let pair = EpsilonPair;
    let cell = [[0.2, 0.8]; 4];

    let first = seed_pair(&pair, &cell, config()).expect("the regular affine pair seeds");
    assert!(
        !first.boundary.is_empty() || !first.critical.is_empty(),
        "the fixture must certify a seed: {first:?}"
    );
    let second = seed_pair(&pair, &cell, config()).expect("the pair seeds again");
    assert_eq!(first, second, "the seed stage must be deterministic");

    // The adapter is a pure function and does not change the verdict.
    let jacobian = pair.jacobian(&cell);
    let before = certify_characteristic_regularity(&jacobian);
    assert!(before.is_transversal());
    let again = certify_characteristic_regularity(&jacobian);
    assert_eq!(before, again);
    let third = seed_pair(&pair, &cell, config()).expect("the pair seeds once more");
    assert_eq!(first, third);
}

/// The `2 x 2` identity Gram and the axis-aligned identity still certify
/// exactly one: the adapter does not disturb the landed exactness.
#[test]
fn adapter_preserves_the_identity_exactness() {
    let identity = jacobian3x4([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ]);
    assert_eq!(
        certify_characteristic_regularity(&identity).answer,
        RankMargin::Transversal { sigma_min_lo: 1.0 }
    );
}
