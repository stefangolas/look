//! LP-M2-TANGENCY-ARM required suite — the certified tangent and
//! near-coincident pair contact leaf (`truck123d/src/atlas/tangency.rs`).
//!
//! The leaf is compiled here directly with `#[path]`, exactly as the 2N2R2 /
//! 2N3 suites compile their leaves, so the module's own `#[path]`-free body
//! builds unchanged as an isolated module. The fixtures implement the leaf's
//! [`TangencySystem`] trait directly, so the suite pins the certificate
//! semantics rather than any production adapter.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `near_coincident_pair_separates_at_the_predicted_depth` — a synthetic
//!     near-coincident pair (gap `delta`) separates at the depth predicted by
//!     `2 Lambda h < delta`, routes transversal, and the conditioning cell
//!     count satisfies the Theorem-22 bound within the recorded constant.
//! (b) `quadratic_tangency_certifies_a_contact_point` — a synthetic
//!     exact-tangency pair (quadratic contact) certifies `TangencyCertified`
//!     with a contact-point enclosure containing the origin.
//! (c) `cubic_contact_refuses_tangency_ambiguous` — a cubic contact,
//!     unresolved at the ceiling, refuses `TangencyAmbiguous` typed and the
//!     census counter increments.
//! (d) `census_integration_is_additive_and_gated` — the bridge records the new
//!     counters additively, the dispatch is gated on the tightened
//!     transversality refusal, and the leaf emits no seed/trace/stitch.
//! (e) `tangency_is_deterministic_across_repeated_runs` — repeated runs are
//!     bit-identical.
//!
//! The suite also pins the soundness invariant: a separated (transversal) pair
//! carries no tangency evidence, and coincident supports defer to the co-support
//! oracle.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::type_complexity
)]

pub use truck123d::test_internals::tangency as atlas_tangency;

use atlas_tangency::{
    Box4, Interval, Point4, TANGENCY_CONDITIONING_CONSTANT, TangencyConfig, TangencyOutcome,
    TangencySystem, certify_tangency, separation_depth,
};

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the leaf's private outward-rounded operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_add(a: Interval, b: Interval) -> Interval {
    [
        a[0].next_down() + b[0].next_down(),
        a[1].next_up() + b[1].next_up(),
    ]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [(a[0] - b[1]).next_down(), (a[1] - b[0]).next_up()]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [lo.next_down(), hi.next_up()]
}

/// The pair domain: a unit-side box centered on the synthetic contact.
fn cell() -> Box4 {
    [[-0.5, 0.5]; 4]
}

/// The bounded leaf configuration: a small separation ceiling keeps the
/// synthetic suites fast; the localization constant is supplied per test.
fn config() -> TangencyConfig {
    TangencyConfig {
        separation_ceiling: 3,
        tangency_ceiling: 2,
        lambda_bound: 1.0e3,
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Synthetic fixtures.
// ---------------------------------------------------------------------------

/// Two paraboloid supports separated by a physical gap `delta`:
/// `G = (u - s, v - t, u^2 + v^2 + delta)`. The residual is never zero.
struct SeparatedPair {
    delta: f64,
}

impl TangencySystem for SeparatedPair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        let (u, v, s, t) = (point[0], point[1], point[2], point[3]);
        [u - s, v - t, u * u + v * v + self.delta]
    }

    fn residual_interval(&self, box_: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (box_[0], box_[1], box_[2], box_[3]);
        [
            iv_sub(u, s),
            iv_sub(v, t),
            iv_add(iv_add(iv_mul(u, u), iv_mul(v, v)), deg(self.delta)),
        ]
    }

    fn jacobian(&self, box_: &Box4) -> [[Interval; 4]; 3] {
        let (u, v, _s, _t) = (box_[0], box_[1], box_[2], box_[3]);
        let mut jacobian = [[deg(0.0); 4]; 3];
        jacobian[0][0] = deg(1.0);
        jacobian[0][2] = deg(-1.0);
        jacobian[1][1] = deg(1.0);
        jacobian[1][3] = deg(-1.0);
        jacobian[2][0] = iv_mul(deg(2.0), u);
        jacobian[2][1] = iv_mul(deg(2.0), v);
        jacobian
    }

    fn hessian(&self, _box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let mut hessian = [[[deg(0.0); 4]; 4]; 3];
        hessian[2][0][0] = deg(2.0);
        hessian[2][1][1] = deg(2.0);
        hessian
    }
}

/// Two paraboloid supports touching exactly at the origin (quadratic contact):
/// `G = (u - s, v - t, u^2 + v^2)`. The augmented system is regular at the
/// origin, so the isolated tangency certifies.
struct QuadraticTangency;

impl TangencySystem for QuadraticTangency {
    fn residual(&self, point: Point4) -> [f64; 3] {
        let (u, v, s, t) = (point[0], point[1], point[2], point[3]);
        [u - s, v - t, u * u + v * v]
    }

    fn residual_interval(&self, box_: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (box_[0], box_[1], box_[2], box_[3]);
        [
            iv_sub(u, s),
            iv_sub(v, t),
            iv_add(iv_mul(u, u), iv_mul(v, v)),
        ]
    }

    fn jacobian(&self, box_: &Box4) -> [[Interval; 4]; 3] {
        let (u, v, _s, _t) = (box_[0], box_[1], box_[2], box_[3]);
        let mut jacobian = [[deg(0.0); 4]; 3];
        jacobian[0][0] = deg(1.0);
        jacobian[0][2] = deg(-1.0);
        jacobian[1][1] = deg(1.0);
        jacobian[1][3] = deg(-1.0);
        jacobian[2][0] = iv_mul(deg(2.0), u);
        jacobian[2][1] = iv_mul(deg(2.0), v);
        jacobian
    }

    fn hessian(&self, _box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let mut hessian = [[[deg(0.0); 4]; 4]; 3];
        hessian[2][0][0] = deg(2.0);
        hessian[2][1][1] = deg(2.0);
        hessian
    }
}

/// Two supports touching to third order: `G = (u - s, v - t, u^3)`. The
/// augmented point Jacobian is rank-deficient at the contact, so the leaf
/// refuses `TangencyAmbiguous` typed rather than fabricate a certificate.
struct CubicContact;

impl TangencySystem for CubicContact {
    fn residual(&self, point: Point4) -> [f64; 3] {
        let (u, v, s, t) = (point[0], point[1], point[2], point[3]);
        [u - s, v - t, u * u * u]
    }

    fn residual_interval(&self, box_: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (box_[0], box_[1], box_[2], box_[3]);
        [iv_sub(u, s), iv_sub(v, t), iv_mul(iv_mul(u, u), u)]
    }

    fn jacobian(&self, box_: &Box4) -> [[Interval; 4]; 3] {
        let (u, _v, _s, _t) = (box_[0], box_[1], box_[2], box_[3]);
        let mut jacobian = [[deg(0.0); 4]; 3];
        jacobian[0][0] = deg(1.0);
        jacobian[0][2] = deg(-1.0);
        jacobian[1][1] = deg(1.0);
        jacobian[1][3] = deg(-1.0);
        jacobian[2][0] = iv_mul(deg(3.0), iv_mul(u, u));
        jacobian
    }

    fn hessian(&self, box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let u = box_[0];
        let mut hessian = [[[deg(0.0); 4]; 4]; 3];
        hessian[2][0][0] = iv_mul(deg(6.0), u);
        hessian
    }
}

/// Two coincident planar supports: `P = Q = (u, v, 0)`. The cofactor tangent
/// vanishes identically, so the pair defers to the co-support oracle.
struct CoincidentPlanes;

impl TangencySystem for CoincidentPlanes {
    fn residual(&self, _point: Point4) -> [f64; 3] {
        [0.0; 3]
    }

    fn residual_interval(&self, _box_: &Box4) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn jacobian(&self, _box_: &Box4) -> [[Interval; 4]; 3] {
        let mut jacobian = [[deg(0.0); 4]; 3];
        jacobian[0][0] = deg(1.0);
        jacobian[0][2] = deg(-1.0);
        jacobian[1][1] = deg(1.0);
        jacobian[1][3] = deg(-1.0);
        jacobian
    }

    fn hessian(&self, _box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }
}

// ---------------------------------------------------------------------------
// (a) The near-coincident pair separates at the predicted depth.
// ---------------------------------------------------------------------------

#[test]
fn near_coincident_pair_separates_at_the_predicted_depth() {
    let lambda = 2.0_f64;
    let delta = 1.0_f64;
    let config = TangencyConfig {
        separation_ceiling: 5,
        lambda_bound: lambda,
        ..config()
    };
    let report = certify_tangency(&SeparatedPair { delta }, &cell(), config);
    let depth = match report.outcome {
        TangencyOutcome::Separated { depth, delta } => {
            assert!(
                (delta - 1.0).abs() < 1.0e-9,
                "the certified gap must be the fixture gap, got {delta}"
            );
            depth
        }
        other => panic!("expected Separated, got {other:?}"),
    };
    assert_eq!(
        depth,
        separation_depth(lambda, delta).expect("a finite predicted depth"),
        "the separation depth must match `2 Lambda h < delta`"
    );
    assert_eq!(report.census.tangency_separated, 1);
    assert_eq!(report.census.tangency_certified, 0);
    assert_eq!(report.census.tangency_ambiguous, 0);
    let bound = TANGENCY_CONDITIONING_CONSTANT * (lambda / delta).powi(2);
    assert!(
        report.census.tangency_conditioning_cells as f64 <= bound,
        "the conditioning cells {} must satisfy the recorded Theorem-22 bound {bound}",
        report.census.tangency_conditioning_cells
    );
}

// ---------------------------------------------------------------------------
// (b) The quadratic contact certifies.
// ---------------------------------------------------------------------------

#[test]
fn quadratic_tangency_certifies_a_contact_point() {
    let report = certify_tangency(&QuadraticTangency, &cell(), config());
    match report.outcome {
        TangencyOutcome::TangencyCertified { point, contact } => {
            for axis in 0..4 {
                assert!(
                    contact[axis][0] <= 0.0 && 0.0 <= contact[axis][1],
                    "the contact enclosure must contain the origin on axis {axis}"
                );
                assert!(
                    point[axis].abs() < 1.0e-9,
                    "the certified contact point must be the origin on axis {axis}"
                );
            }
        }
        other => panic!("expected TangencyCertified, got {other:?}"),
    }
    assert_eq!(report.census.tangency_certified, 1);
    assert_eq!(report.census.tangency_ambiguous, 0);
    assert_eq!(report.census.tangency_separated, 0);
}

// ---------------------------------------------------------------------------
// (c) The cubic contact refuses typed.
// ---------------------------------------------------------------------------

#[test]
fn cubic_contact_refuses_tangency_ambiguous() {
    let report = certify_tangency(&CubicContact, &cell(), config());
    assert!(
        matches!(report.outcome, TangencyOutcome::TangencyAmbiguous { .. }),
        "the rank-deficient augmented system must refuse typed, got {:?}",
        report.outcome
    );
    assert_eq!(report.census.tangency_ambiguous, 1);
    assert_eq!(report.census.tangency_certified, 0);
}

// ---------------------------------------------------------------------------
// (d) The census integration is additive and gated; the leaf emits no geometry.
// ---------------------------------------------------------------------------

#[test]
fn census_integration_is_additive_and_gated() {
    let bridge = include_str!("../src/bd_bridge.rs");
    for present in [
        "tangency_separated",
        "tangency_certified",
        "tangency_ambiguous",
        "tangency_conditioning_cells",
    ] {
        assert!(
            bridge.contains(present),
            "the tangency counter `{present}` must appear in bd_bridge"
        );
    }
    for present in [
        "seed_and_project",
        "cells_loop_free_pruned",
        "uncovered_seed_count",
        "r_selected_over_r_minus",
    ] {
        assert!(
            bridge.contains(present),
            "the existing 20.4 counter `{present}` must survive in bd_bridge"
        );
    }
    assert!(
        bridge.contains("BoundaryNontransverse"),
        "the tangency dispatch must be gated on the tightened transversality refusal"
    );
    assert!(
        bridge.contains("certify_tangency"),
        "the census must consult the tangency leaf"
    );

    let leaf = include_str!("../src/atlas/tangency.rs");
    for forbidden in [
        "SeedSet",
        "BoundarySeed",
        "TubeFragment",
        "stitch(",
        "continue_trace",
    ] {
        assert!(
            !leaf.contains(forbidden),
            "the tangency leaf must not emit `{forbidden}`"
        );
    }
}

// ---------------------------------------------------------------------------
// (e) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn tangency_is_deterministic_across_repeated_runs() {
    let config = config();
    let first = certify_tangency(&SeparatedPair { delta: 1.0 }, &cell(), config);
    let second = certify_tangency(&SeparatedPair { delta: 1.0 }, &cell(), config);
    assert_eq!(first, second);

    let first = certify_tangency(&QuadraticTangency, &cell(), config);
    let second = certify_tangency(&QuadraticTangency, &cell(), config);
    assert_eq!(first, second);

    let first = certify_tangency(&CubicContact, &cell(), config);
    let second = certify_tangency(&CubicContact, &cell(), config);
    assert_eq!(first, second);
}

// ---------------------------------------------------------------------------
// Soundness invariants.
// ---------------------------------------------------------------------------

#[test]
fn a_separated_pair_routes_transversal_without_tangency_evidence() {
    let report = certify_tangency(&SeparatedPair { delta: 1.0 }, &cell(), config());
    assert!(matches!(report.outcome, TangencyOutcome::Separated { .. }));
    assert_eq!(report.census.tangency_certified, 0);
    assert_eq!(report.census.tangency_ambiguous, 0);
}

#[test]
fn coincident_supports_defer_to_the_cosupport_oracle() {
    let report = certify_tangency(&CoincidentPlanes, &cell(), config());
    assert!(
        matches!(
            report.outcome,
            TangencyOutcome::CoincidentSupportUncertified
        ),
        "the structural rank deficiency must defer to the co-support oracle, got {:?}",
        report.outcome
    );
    assert_eq!(report.census.tangency_certified, 0);
}
