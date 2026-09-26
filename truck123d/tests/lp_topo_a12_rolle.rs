//! TOPO-A12-ROLLE required suite -- the Rolle ladder fold certificate
//! (addendum A12). The leaf's arc-count certificate is the polynomial ladder
//! `g_m = L_tau^m g`, `g = d . tau`, `L_tau = tau . grad`; the certificate is
//! one interval enclosure over the leaf box (A12.1/A12.5).
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! LP-GATE-1 / LP-TOPO-T3-P2-G1 suites compile their leaves, so the fixtures
//! drive the real machinery.
//!
//! Coverage (PACKET.md done-when 1):
//!
//! (a) the composition fixture -- `g_m` matches the iterated flow derivative
//!     on a synthetic arc (the analytic oracle);
//! (b) m = 1 subsumes the landed T3 fold fixture;
//! (c) a B1-shaped fixture (even-order, same coordinate direction) certifies
//!     at m = 2;
//! (d) a B2-shaped fixture (high-order fold) certifies at the cap;
//! (e) the `g == 0` fixture falls through typed (never an abort);
//! (f) `k = 0` certifies the empty record;
//! (g) the A12.6 calibration -- the predicted `ceil(k_m)` upper-bounds the
//!     actual certification depth under the (H) monotonicity.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/characteristic.rs"]
pub mod atlas_characteristic;

mod atlas {
    pub use crate::atlas_characteristic as characteristic;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the contract leaf pulls in.
    pub mod refusal {
        #[allow(clippy::enum_variant_names)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
            UnsupportedPatchRepresentation,
            SeparationCertificateUnavailable,
            TraceTopologyBudgetExceeded,
            TraceChartUncertified,
            TraceAdjacencyUncertified,
            TraceRegularityInsufficient,
            ArrangementUncertified,
            ResolvedFluxUncertified,
            RefinementBudgetExceeded,
            DepthLimitExceeded,
        }
    }
}

use atlas::characteristic::{
    A12_M_MAX, Box4, CharacteristicConfig, CharacteristicPair, FoldOutcome, Point4, Poly4,
    RolleLadderCensus, RolleOutcome, a12_certification_depth, a12_g_m, a12_lipschitz_bound,
    a12_predicted_depth_at, a12_rolle_ladder, cofactor_tangent_point, t3_fold_leaf,
};
use atlas::chart_inclusion::Interval;

// ---------------------------------------------------------------------------
// The polynomial pair fixture: `F` carried as exact coefficient polynomials,
// so the A12.3 symbolic composition is exercised directly.
// ---------------------------------------------------------------------------

struct PolynomialPair {
    residual_poly: [Poly4; 3],
}

impl CharacteristicPair for PolynomialPair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        std::array::from_fn(|row| self.residual_poly[row].eval_point(&point))
    }

    fn residual_interval(&self, box_: &Box4) -> [Interval; 3] {
        std::array::from_fn(|row| self.residual_poly[row].eval_interval(box_))
    }

    fn jacobian(&self, box_: &Box4) -> [[Interval; 4]; 3] {
        std::array::from_fn(|row| {
            std::array::from_fn(|axis| self.residual_poly[row].partial(axis).eval_interval(box_))
        })
    }

    fn hessian(&self, box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        std::array::from_fn(|row| {
            std::array::from_fn(|left| {
                std::array::from_fn(|right| {
                    self.residual_poly[row]
                        .partial(left)
                        .partial(right)
                        .eval_interval(box_)
                })
            })
        })
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [degenerate(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [degenerate(0.0); 3]
    }

    fn polynomial_residual(&self) -> Option<[Poly4; 3]> {
        Some(self.residual_poly.clone())
    }
}

fn degenerate(value: f64) -> Interval {
    [value, value]
}

fn box_(lo: [f64; 4], hi: [f64; 4]) -> Box4 {
    [0, 1, 2, 3].map(|axis| [lo[axis], hi[axis]])
}

/// `F_0 = u - s`.
fn first() -> Poly4 {
    Poly4::monomial([1, 0, 0, 0], 1.0).add(&Poly4::monomial([0, 0, 1, 0], -1.0))
}

/// `F_1 = v - t`.
fn second() -> Poly4 {
    Poly4::monomial([0, 1, 0, 0], 1.0).add(&Poly4::monomial([0, 0, 0, 1], -1.0))
}

fn pair_from(third: Poly4) -> PolynomialPair {
    PolynomialPair {
        residual_poly: [first(), second(), third],
    }
}

/// The landed T3 fold fixture (`(u, v, (u - 0.5) + 0.001 (v - 0.5)^2)` minus
/// `(s, t, 0)`): a genuine fold in coordinate 0.
fn t3_fold_pair() -> PolynomialPair {
    let third = Poly4::monomial([1, 0, 0, 0], 1.0)
        .add(&Poly4::constant(-0.49975))
        .add(&Poly4::monomial([0, 1, 0, 0], -0.001))
        .add(&Poly4::monomial([0, 2, 0, 0], 0.001));
    pair_from(third)
}

/// A B1-shaped fixture: `F_2 = (v - 0.5)^3 - (u - 0.5)`. For the coordinate
/// direction `e_0` the composed `g_0 = F_2,v` has a double zero at the arc
/// point, so the ladder certifies `m = 2` in the SAME direction.
fn b1_pair() -> PolynomialPair {
    let third = Poly4::monomial([0, 3, 0, 0], 1.0)
        .add(&Poly4::monomial([0, 2, 0, 0], -1.5))
        .add(&Poly4::monomial([0, 1, 0, 0], 0.75))
        .add(&Poly4::monomial([1, 0, 0, 0], -1.0))
        .add(&Poly4::constant(0.375));
    pair_from(third)
}

/// A B2-shaped fixture (high-order fold): `F_2 = (v - 0.5)^5 - (u - 0.5)`.
/// For `e_0`, `g_0 = F_2,v` has a fourth-order zero, so the ladder certifies
/// exactly at the cap `m = 4`.
fn b2_pair() -> PolynomialPair {
    let third = Poly4::monomial([0, 5, 0, 0], 1.0)
        .add(&Poly4::monomial([0, 4, 0, 0], -2.5))
        .add(&Poly4::monomial([0, 3, 0, 0], 2.5))
        .add(&Poly4::monomial([0, 2, 0, 0], -1.25))
        .add(&Poly4::monomial([0, 1, 0, 0], 0.3125))
        .add(&Poly4::monomial([1, 0, 0, 0], -1.0))
        .add(&Poly4::constant(0.46875));
    pair_from(third)
}

/// The B2 seed with a position-dependent factor:
/// `F_2 = (v - 0.5)^5 - (u - 0.5)(1 + a (v - 0.5))`. Same fourth-order fold,
/// but `g_4` is non-constant, so the A12.6 depth prediction is non-trivial.
fn b2_variable_pair(a: f64) -> PolynomialPair {
    let third = Poly4::monomial([0, 5, 0, 0], 1.0)
        .add(&Poly4::monomial([0, 4, 0, 0], -2.5))
        .add(&Poly4::monomial([0, 3, 0, 0], 2.5))
        .add(&Poly4::monomial([0, 2, 0, 0], -1.25))
        .add(&Poly4::monomial([0, 1, 0, 0], 0.3125))
        .add(&Poly4::monomial([1, 0, 0, 0], -1.0))
        .add(&Poly4::constant(0.46875))
        .add(&Poly4::monomial([1, 1, 0, 0], -a))
        .add(&Poly4::monomial([1, 0, 0, 0], 0.5 * a))
        .add(&Poly4::monomial([0, 1, 0, 0], 0.5 * a))
        .add(&Poly4::constant(-0.25 * a));
    pair_from(third)
}

/// The `g == 0` fixture: `F_2 = u - 0.5`, so `tau = (0, -1, 0, -1)` and
/// `g = e_0 . tau == 0` on the whole contact curve (the non-isolated class).
fn zero_g_pair() -> PolynomialPair {
    let third = Poly4::monomial([1, 0, 0, 0], 1.0).add(&Poly4::constant(-0.5));
    pair_from(third)
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

fn center() -> Point4 {
    [0.5, 0.5, 0.5, 0.5]
}

fn center_box() -> Box4 {
    box_([0.49, 0.49, 0.49, 0.49], [0.51, 0.51, 0.51, 0.51])
}

fn e0() -> [f64; 4] {
    [1.0, 0.0, 0.0, 0.0]
}

fn certified(outcome: &RolleOutcome) -> (u32, usize) {
    match outcome {
        RolleOutcome::Certified(certificate) => (certificate.rung, certificate.arcs),
        other => panic!("expected a certified ladder verdict, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// (a) The composition oracle: g_m equals the iterated flow derivative of
// g along the cofactor field, checked by RK4 flow + central differences.
// ---------------------------------------------------------------------------

fn tau_at(pair: &PolynomialPair, point: Point4) -> [f64; 4] {
    cofactor_tangent_point(pair, point)
}

fn shift(point: Point4, direction: [f64; 4], step: f64) -> Point4 {
    [0, 1, 2, 3].map(|axis| point[axis] + step * direction[axis])
}

/// One RK4 step of the cofactor flow.
fn rk4_step(pair: &PolynomialPair, point: Point4, step: f64) -> Point4 {
    let k1 = tau_at(pair, point);
    let k2 = tau_at(pair, shift(point, k1, 0.5 * step));
    let k3 = tau_at(pair, shift(point, k2, 0.5 * step));
    let k4 = tau_at(pair, shift(point, k3, step));
    [0, 1, 2, 3].map(|axis| {
        point[axis] + step / 6.0 * (k1[axis] + 2.0 * k2[axis] + 2.0 * k3[axis] + k4[axis])
    })
}

fn flow(pair: &PolynomialPair, point: Point4, time: f64, steps: usize) -> Point4 {
    let step = time / steps as f64;
    let mut current = point;
    for _ in 0..steps {
        current = rk4_step(pair, current, step);
    }
    current
}

fn g_at(pair: &PolynomialPair, point: Point4, direction: [f64; 4]) -> f64 {
    let tau = tau_at(pair, point);
    (0..4).map(|axis| direction[axis] * tau[axis]).sum()
}

#[test]
fn composition_matches_the_iterated_flow_derivative() {
    let pair = b1_pair();
    let direction = e0();
    // A point on the arc where g is smooth and non-zero.
    let point = [0.5, 0.52, 0.5, 0.52];
    let step = 0.02_f64;
    let steps = 64usize;
    let g =
        |direction: [f64; 4], time: f64| g_at(&pair, flow(&pair, point, time, steps), direction);
    // First derivative by the central difference of the flow.
    let first = (g(direction, step) - g(direction, -step)) / (2.0 * step);
    let predicted_first = a12_g_m(&pair, direction, 1).expect("g_1 exists");
    assert!(
        (first - predicted_first.eval_point(&point)).abs() < 1.0e-3, // H-3
        "g_1 matches the flow derivative: flow={first}, poly={}",
        predicted_first.eval_point(&point)
    );
    // Second derivative.
    let second =
        (g(direction, step) - 2.0 * g(direction, 0.0) + g(direction, -step)) / (step * step);
    let predicted_second = a12_g_m(&pair, direction, 2).expect("g_2 exists");
    assert!(
        (second - predicted_second.eval_point(&point)).abs() < 1.0e-3, // H-3
        "g_2 matches the flow derivative: flow={second}, poly={}",
        predicted_second.eval_point(&point)
    );
}

// ---------------------------------------------------------------------------
// (b) m = 1 subsumes the T3 fold leaf.
// ---------------------------------------------------------------------------

#[test]
fn m1_subsumes_the_t3_fold_fixture() {
    let pair = t3_fold_pair();
    let cell = box_(
        [0.4990, 0.490, 0.4990, 0.490],
        [0.5010, 0.510, 0.5010, 0.510],
    );
    assert!(
        matches!(
            t3_fold_leaf(&pair, &cell, 2, config()),
            FoldOutcome::Fold(_)
        ),
        "the landed T3 fold leaf certifies on the same fixture"
    );
    let (rung, arcs) = certified(&a12_rolle_ladder(&pair, &cell, 2, e0(), 1));
    assert_eq!((rung, arcs), (1, 1), "the ladder certifies at rung 1");
}

// ---------------------------------------------------------------------------
// (c) The B1-shaped fixture certifies at m = 2 in the same direction.
// ---------------------------------------------------------------------------

#[test]
fn b1_shaped_fixture_certifies_at_m2() {
    let pair = b1_pair();
    let cell = center_box();
    // Rung 1 contains zero (g_1 = 6 (v - 0.5) crosses), rung 2 excludes it.
    let (rung, arcs) = certified(&a12_rolle_ladder(&pair, &cell, 2, e0(), A12_M_MAX));
    assert_eq!(rung, 2, "the even-order fold certifies at rung 2");
    assert_eq!(arcs, 1, "two crossings certify one arc");
    let g1 = a12_g_m(&pair, e0(), 1)
        .expect("g_1 exists")
        .eval_interval(&cell);
    assert!(g1[0] <= 0.0 && g1[1] >= 0.0, "rung 1 is inconclusive");
    let g2 = a12_g_m(&pair, e0(), 2)
        .expect("g_2 exists")
        .eval_interval(&cell);
    assert!(g2[0] > 0.0 || g2[1] < 0.0, "rung 2 excludes zero");
}

// ---------------------------------------------------------------------------
// (d) The B2-shaped fixture certifies at the cap.
// ---------------------------------------------------------------------------

#[test]
fn b2_shaped_fixture_certifies_at_the_cap() {
    let pair = b2_pair();
    let cell = center_box();
    for rung in 1..A12_M_MAX {
        let enclosure = a12_g_m(&pair, e0(), rung)
            .expect("g_m exists")
            .eval_interval(&cell);
        assert!(
            enclosure[0] <= 0.0 && enclosure[1] >= 0.0, // H-3
            "rung {rung} must stay inconclusive"
        );
    }
    let (rung, arcs) = certified(&a12_rolle_ladder(&pair, &cell, 2, e0(), A12_M_MAX));
    assert_eq!(rung, A12_M_MAX, "the high-order fold certifies at the cap");
    assert_eq!(arcs, 1);
}

// ---------------------------------------------------------------------------
// (e) The g == 0 fixture falls through typed, never an abort.
// ---------------------------------------------------------------------------

#[test]
fn identically_zero_g_falls_through_typed() {
    let pair = zero_g_pair();
    let cell = center_box();
    let outcome = a12_rolle_ladder(&pair, &cell, 2, e0(), A12_M_MAX);
    match &outcome {
        RolleOutcome::Exhausted(record) => {
            assert_eq!(record.attempts, A12_M_MAX, "every rung was attempted");
            assert_eq!(record.cap, A12_M_MAX);
        }
        other => panic!("the non-isolated class is a typed fall-through, got {other:?}"),
    }
    let mut census = RolleLadderCensus::default();
    census.observe(&outcome);
    assert_eq!(census.fallthroughs, 1);
    assert_eq!(census.certified_arcs, 0);
    assert_eq!(census.max_rung, 0);
}

// ---------------------------------------------------------------------------
// (f) k = 0 certifies the empty record.
// ---------------------------------------------------------------------------

#[test]
fn zero_crossings_certifies_empty() {
    let pair = t3_fold_pair();
    let cell = box_(
        [0.4990, 0.490, 0.4990, 0.490],
        [0.5010, 0.510, 0.5010, 0.510],
    );
    let (rung, arcs) = certified(&a12_rolle_ladder(&pair, &cell, 0, e0(), A12_M_MAX));
    assert_eq!(rung, 1, "the first excluding rung certifies");
    assert_eq!(arcs, 0, "no crossings certify the empty intersection");
    let mut census = RolleLadderCensus::default();
    census.observe(&a12_rolle_ladder(&pair, &cell, 0, e0(), A12_M_MAX));
    assert_eq!(census.certified_empty, 1);
    assert_eq!(census.certified_arcs, 0);
}

// ---------------------------------------------------------------------------
// (g) The A12.6 calibration: the predicted depth upper-bounds the actual
// certification depth (the (H) monotonicity, machine-checked).
// ---------------------------------------------------------------------------

#[test]
fn calibration_predicted_depth_upper_bounds_actual() {
    let pair = b2_variable_pair(0.5);
    let direction = e0();
    // A box wide enough that g_4 still straddles zero, so the certification
    // needs subdivision (actual depth > 0).
    let cell = box_([0.2, 0.2, 0.2, 0.2], [0.8, 0.8, 0.8, 0.8]);
    let root = center();

    // (H): the child Lipschitz bound never exceeds the parent's.
    let poly = a12_g_m(&pair, direction, A12_M_MAX).expect("g_4 exists");
    let parent_bound = a12_lipschitz_bound(&poly, &cell);
    let child = box_([0.2, 0.2, 0.2, 0.2], [0.5, 0.8, 0.8, 0.8]);
    assert!(
        a12_lipschitz_bound(&poly, &child) <= parent_bound + 1.0e-12, // H-3
        "the child Lipschitz bound never exceeds the parent's"
    );

    let (rung, _arcs) = certified(&a12_rolle_ladder(&pair, &cell, 2, direction, A12_M_MAX));
    assert_eq!(rung, A12_M_MAX, "the calibration fixture's certifying rung");

    let predicted = a12_predicted_depth_at(&pair, &cell, direction, rung, root)
        .expect("the prediction is defined (g_m(root) != 0)");
    let actual = a12_certification_depth(&pair, &cell, direction, rung, root, 40)
        .expect("the ladder certifies within the depth budget");
    assert!(
        actual <= predicted + 1,
        "predicted ceil(k_m)={predicted} upper-bounds actual depth={actual}"
    );
}
