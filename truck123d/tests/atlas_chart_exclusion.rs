//! CT-401B-CHART-EXCLUSION required suite — the C0 exclusion predicate.
//!
//! The harness under test is `truck123d/src/atlas/chart_exclusion.rs`. The
//! CT-000 spine (`truck123d/src/atlas/mod.rs`) is frozen and does not declare
//! this Wave-4 leaf, and the packet's `write_allow` covers only the module and
//! this suite, so no module-registration edit is made (that would be a
//! writeset violation). The suite compiles `contract.rs`, `chart_inclusion.rs`
//! and `chart_exclusion.rs` directly with `#[path]` and re-exports them under
//! an `atlas` module so the module's `crate::atlas::chart_inclusion` paths
//! resolve exactly as they will once a later integration packet registers it —
//! the landed `atlas_chart_inclusion.rs` pattern.
//!
//! The suite pins the packet's four obligations: (a) a box far from the contact
//! curve of two intersecting boxes excludes on the first component; (b) a box
//! straddling the curve answers `Inconclusive` (the adversarial box that
//! contains the curve); (c) a box near but not touching the curve excludes on a
//! later component, so all components are consulted in order; and (d)
//! determinism: bit-identical answers on repeated runs.

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

#[path = "../src/atlas/chart_exclusion.rs"]
pub mod chart_exclusion;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract.rs` symbols this suite pulls in.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
        }
    }
    pub use crate::{chart_exclusion, chart_inclusion, contract};
}

use atlas::chart_exclusion::{ExclusionAnswer, exclude_box, exclude_ranges, excludes};
use atlas::chart_inclusion::{ContactBox, ContactJacobian, ContactSystem, Interval};
use atlas::contract::{interval_add, interval_scale};

// ---------------------------------------------------------------------------
// Fixture: the contact of two intersecting boxes, read on their two crossing
// faces. Box A occupies `x <= 0` (face `x = 0`, outward normal `+x`); box B
// occupies `y <= 0` (face `y = 0`, outward normal `+y`). Their boundary
// surfaces meet in the `z` axis, the contact curve
// `F1 = x = 0`, `F2 = y = 0`.
// ---------------------------------------------------------------------------

/// `F1 = n1 . p - d1`, `F2 = n2 . p - d2`: two planar box faces.
struct TwoBoxFaces {
    n1: [f64; 3],
    d1: f64,
    n2: [f64; 3],
    d2: f64,
}

impl ContactSystem for TwoBoxFaces {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [
            point[0] * self.n1[0] + point[1] * self.n1[1] + point[2] * self.n1[2] - self.d1,
            point[0] * self.n2[0] + point[1] * self.n2[1] + point[2] * self.n2[2] - self.d2,
        ]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        let mut first = [-self.d1, -self.d1];
        let mut second = [-self.d2, -self.d2];
        for axis in 0..3 {
            first = interval_add(first, interval_scale(domain[axis], self.n1[axis]));
            second = interval_add(second, interval_scale(domain[axis], self.n2[axis]));
        }
        [first, second]
    }

    fn jacobian(&self, _domain: &ContactBox) -> ContactJacobian {
        [
            [
                [self.n1[0], self.n1[0]],
                [self.n1[1], self.n1[1]],
                [self.n1[2], self.n1[2]],
            ],
            [
                [self.n2[0], self.n2[0]],
                [self.n2[1], self.n2[1]],
                [self.n2[2], self.n2[2]],
            ],
        ]
    }
}

/// The two crossing box faces `x = 0` and `y = 0`.
fn two_box_faces() -> TwoBoxFaces {
    TwoBoxFaces {
        n1: [1.0, 0.0, 0.0],
        d1: 0.0,
        n2: [0.0, 1.0, 0.0],
        d2: 0.0,
    }
}

/// The axis-aligned box `[center - half, center + half]^3`.
fn box_around(center: [f64; 3], half: f64) -> ContactBox {
    [
        [center[0] - half, center[0] + half],
        [center[1] - half, center[1] + half],
        [center[2] - half, center[2] + half],
    ]
}

// ---------------------------------------------------------------------------
// (a) A box far from the contact curve excludes on the first component.
// ---------------------------------------------------------------------------

#[test]
fn far_box_excludes_on_the_first_component() {
    // The box around `(1, 1, 0)` is far from the `z` axis: `x` and `y` are both
    // sign-definite positive, so the first component fires.
    let system = two_box_faces();
    let domain = box_around([1.0, 1.0, 0.0], 0.1);
    let ranges = system.residual_interval(&domain);
    assert!(excludes(ranges[0]), "the first range must be sign-definite");
    assert!(
        excludes(ranges[1]),
        "the second range must also be sign-definite"
    );

    let answer = exclude_box(&system, &domain);
    assert_eq!(answer, ExclusionAnswer::Excluded(0));
    assert_eq!(answer.component(), Some(0));
    assert!(answer.is_excluded());
}

// ---------------------------------------------------------------------------
// (b) A box straddling the curve answers `Inconclusive` — the adversarial box
// that contains the curve cannot be certified empty.
// ---------------------------------------------------------------------------

#[test]
fn straddling_box_is_inconclusive() {
    // The box `[-0.1, 0.1]^3` contains the contact curve (the `z` axis); both
    // component ranges straddle zero, so the honest answer is inconclusive.
    let system = two_box_faces();
    let domain = box_around([0.0, 0.0, 0.0], 0.1);
    let answer = exclude_box(&system, &domain);
    assert_eq!(answer, ExclusionAnswer::Inconclusive);
    assert_eq!(answer.component(), None);
    assert!(!answer.is_excluded());
}

// ---------------------------------------------------------------------------
// (c) A box near but not touching the curve excludes on a later component:
// every component is consulted in order.
// ---------------------------------------------------------------------------

#[test]
fn near_box_excludes_on_a_later_component() {
    // The box around `(0, 0.15, 0)` straddles the curve in `x` (component 0 is
    // inconclusive) but is sign-definite positive in `y`, so component 1 fires.
    let system = two_box_faces();
    let domain = box_around([0.0, 0.15, 0.0], 0.1);
    let ranges = system.residual_interval(&domain);
    assert!(
        !excludes(ranges[0]),
        "component 0 must be consulted first and must not fire"
    );
    assert!(excludes(ranges[1]), "component 1 must fire");

    let answer = exclude_box(&system, &domain);
    assert_eq!(answer, ExclusionAnswer::Excluded(1));
    assert_eq!(answer.component(), Some(1));
}

// ---------------------------------------------------------------------------
// (d) Determinism: repeated runs give the bit-identical answer.
// ---------------------------------------------------------------------------

#[test]
fn repeated_exclusion_is_bit_identical() {
    let system = two_box_faces();
    let domain = box_around([0.0, 0.15, 0.0], 0.1);
    let first = exclude_box(&system, &domain);
    let second = exclude_box(&system, &domain);
    assert_eq!(first, second, "the exclusion answer must be bit-identical");
    assert_eq!(first, ExclusionAnswer::Excluded(1));
}

// ---------------------------------------------------------------------------
// Totality: sign-definiteness on raw ranges, including the honest edges.
// ---------------------------------------------------------------------------

#[test]
fn range_sign_definiteness_is_total() {
    assert!(excludes([1.0, 2.0]));
    assert!(excludes([-2.0, -1.0]));
    assert!(excludes([f64::INFINITY, f64::INFINITY]));
    assert!(excludes([f64::NEG_INFINITY, f64::NEG_INFINITY]));
    assert!(!excludes([-1.0, 1.0]));
    assert!(!excludes([0.0, 0.0]));
    assert!(!excludes([0.0, 1.0]));
    assert!(!excludes([-1.0, 0.0]));
    assert!(!excludes([f64::NAN, 1.0]));
    assert!(!excludes([-1.0, f64::NAN]));
    assert!(!excludes([f64::NEG_INFINITY, f64::INFINITY]));

    assert_eq!(
        exclude_ranges(&[[1.0, 2.0], [-1.0, 1.0]]),
        ExclusionAnswer::Excluded(0)
    );
    assert_eq!(
        exclude_ranges(&[[-1.0, 1.0], [1.0, 2.0]]),
        ExclusionAnswer::Excluded(1)
    );
    assert_eq!(
        exclude_ranges(&[[-1.0, 1.0], [-1.0, 1.0]]),
        ExclusionAnswer::Inconclusive
    );
    assert_eq!(exclude_ranges(&[]), ExclusionAnswer::Inconclusive);
}
