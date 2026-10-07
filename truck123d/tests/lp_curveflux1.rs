//! LP-CURVEFLUX-1 required suite — the certified curve-flux core.
//!
//! The harness under test is `truck123d/src/atlas/curve_flux.rs`. The CT-000
//! spine does not declare this leaf and the packet's `write_allow` covers only
//! the module and this suite, so no module-registration edit is made (the
//! CT-405A / LP-TRACE-EXIT / LP-SLAB-CHAIN precedent). The suite compiles the
//! landed `characteristic` / `tangent_tube` leaves and `curve_flux.rs` with
//! `#[path]` and re-exports them under an `atlas` alias so the module's
//! `crate::atlas::...` paths resolve.
//!
//! The validation ladder (PACKET.md design item 3):
//!   (i)   the model-problem closed loop contains the 40-digit golden reference;
//!   (ii)  an arc leaving through an edge (the terminal-panel case);
//!   (iii) the convergence-rate assertion (`2^(p+1)` per panel doubling);
//!   (iv)  a rank-deficient construction refuses typed `RankDeficient`;
//!   (v)   a panel that fails the tube test splits and retries per the ladder;
//!   (vi)  determinism;
//!   (vii) the landed reuse anchors and the additive door.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

#[path = "../src/atlas/curve_flux.rs"]
pub mod atlas_curve_flux;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_curve_flux as curve_flux;
    pub use crate::atlas_tangent_tube as tangent_tube;
    pub use crate::atlas_tangent_tube::characteristic;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the landed leaves pull in.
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

use atlas::characteristic::{Box4, CharacteristicPair, Point4, certify_direction_root};
use atlas::chart_inclusion::Interval;
use atlas::curve_flux::{
    CertifiedArcNode, CertifiedComponent, Integrand, PanelConfig, TubeRefusal, curve_flux_integral,
    curve_flux_panels, curve_flux_trace,
};

/// The owner prototype's 40-digit golden: the flux of the model integrand over
/// the closed loop interior. It is pinned as a literal; the model's loop radius
/// is chosen so the exact reference equals it (see [`CirclePair`]).
const GOLDEN: f64 = 0.024814214554489765163819678531_f64;

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the landed private operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_add(a: Interval, b: Interval) -> Interval {
    [a[0] + b[0], a[1] + b[1]]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [a[0] - b[1], a[1] - b[0]]
}

fn iv_scale(a: Interval, s: f64) -> Interval {
    if s >= 0.0 {
        [a[0] * s, a[1] * s]
    } else {
        [a[1] * s, a[0] * s]
    }
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [lo, hi]
}

// ---------------------------------------------------------------------------
// The model problem: a warped sheet vs a cap whose contact is one closed loop.
//
// P_p(u, v) = (u, v, u^2 + v^2), P_q(s, t) = (s, t, r^2), so the contact system
// is F = (u - s, v - t, u^2 + v^2 - r^2). The contact curve projects onto the
// circle of radius `r`; it is one closed loop. The radius is chosen so the
// exact area integral (g = 1) over the loop interior is the pinned golden:
// `pi r^2 = GOLDEN`.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct CirclePair {
    radius: f64,
}

impl CirclePair {
    fn model() -> CirclePair {
        CirclePair {
            radius: (GOLDEN / std::f64::consts::PI).sqrt(),
        }
    }
}

impl CharacteristicPair for CirclePair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let r2 = self.radius * self.radius;
        [x[0] - x[2], x[1] - x[3], x[0] * x[0] + x[1] * x[1] - r2]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let r2 = self.radius * self.radius;
        [
            iv_sub(b[0], b[2]),
            iv_sub(b[1], b[3]),
            iv_sub(iv_add(iv_mul(b[0], b[0]), iv_mul(b[1], b[1])), deg(r2)),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(-1.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(-1.0)],
            [iv_scale(b[0], 2.0), iv_scale(b[1], 2.0), deg(0.0), deg(0.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let mut hessian = [[[deg(0.0); 4]; 4]; 3];
        hessian[2][0][0] = deg(2.0);
        hessian[2][1][1] = deg(2.0);
        hessian
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        [iv_scale(u, -2.0), iv_scale(v, -2.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }
}

/// The rank-deficient model: `F = (u - s, v - t, 0)` has rank at most two, so
/// every cofactor minor collapses and no Krawczyk tube can close.
#[derive(Clone, Copy)]
struct RankDeficientPair;

impl CharacteristicPair for RankDeficientPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - x[2], x[1] - x[3], 0.0]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [iv_sub(b[0], b[2]), iv_sub(b[1], b[3]), deg(0.0)]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(-1.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(-1.0)],
            [deg(0.0), deg(0.0), deg(0.0), deg(0.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }
}

// ---------------------------------------------------------------------------
// Fixture helpers.
// ---------------------------------------------------------------------------

fn normalize4(mut vector: [f64; 4]) -> [f64; 4] {
    let norm = vector.iter().map(|value| value * value).sum::<f64>().sqrt();
    for value in &mut vector {
        *value /= norm;
    }
    vector
}

fn box_radius(point: &Point4, rho: f64) -> Box4 {
    [
        [point[0] - rho, point[0] + rho],
        [point[1] - rho, point[1] + rho],
        [point[2] - rho, point[2] + rho],
        [point[3] - rho, point[3] + rho],
    ]
}

/// Builds a certified component for the circle model by driving the landed
/// Krawczyk certifier at each node.
fn circle_component(
    pair: &CirclePair,
    node_count: usize,
    range: [f64; 2],
    closed: bool,
) -> CertifiedComponent {
    let r = pair.radius;
    let mut nodes = Vec::with_capacity(node_count + 1);
    for index in 0..=node_count {
        let lambda = range[0] + (range[1] - range[0]) * (index as f64) / (node_count as f64);
        let theta = 2.0 * std::f64::consts::PI * lambda;
        let point = [
            r * theta.cos(),
            r * theta.sin(),
            r * theta.cos(),
            r * theta.sin(),
        ];
        let direction = normalize4([-theta.sin(), theta.cos(), -theta.sin(), theta.cos()]);
        let domain = box_radius(&point, 1.0e-3);
        let certificate = certify_direction_root(pair, direction, point, &domain);
        assert!(
            certificate.is_some(),
            "component node {index} failed to Krawczyk-certify"
        );
        let pivot = direction
            .iter()
            .enumerate()
            .fold((0usize, 0.0_f64), |best, (axis, value)| {
                if value.abs() > best.1 {
                    (axis, value.abs())
                } else {
                    best
                }
            })
            .0;
        nodes.push(CertifiedArcNode {
            lambda,
            point,
            domain,
            direction,
            pivot,
        });
    }
    CertifiedComponent {
        nodes,
        closed,
        lambda_range: range,
        oriented_area: 1.0,
    }
}

fn width(bracket: [f64; 2]) -> f64 {
    bracket[1] - bracket[0]
}

// ---------------------------------------------------------------------------
// (i) The model-problem closed loop contains the 40-digit golden reference.
// ---------------------------------------------------------------------------

#[test]
fn model_problem_closed_loop_contains_the_golden_reference() {
    let pair = CirclePair::model();
    let component = circle_component(&pair, 64, [0.0, 1.0], true);
    let config = PanelConfig {
        degree: 3,
        panels: 32,
        max_ladder: 6,
        tube_safety: 8.0,
        tube_samples: 16,
    };
    let panels = curve_flux_panels(&pair, &component, &config).expect("panels certify");
    assert_eq!(panels.len(), 32);
    let (bracket, proof) = curve_flux_integral(&panels, &Integrand::constant(1.0));
    assert!(
        bracket[0] <= GOLDEN && GOLDEN <= bracket[1],
        "golden {GOLDEN} not in bracket {bracket:?}"
    );
    assert!(proof.swap_bound > 0.0, "the swap bound is active");
    assert!(
        proof.swap_bound < 1.0e-3,
        "the certified bracket must be tight, got {}",
        proof.swap_bound
    );
    let trace = curve_flux_trace(&panels);
    assert!(trace.contains("panels=32"));
}

// ---------------------------------------------------------------------------
// (ii) An arc leaving through an edge (the terminal-panel case).
// ---------------------------------------------------------------------------

#[test]
fn edge_exit_arc_certifies_terminal_panel() {
    let pair = CirclePair::model();
    // A half-circle arc: the two endpoints are the edge exits.
    let component = circle_component(&pair, 32, [0.0, 0.5], false);
    let config = PanelConfig::default();
    let panels = curve_flux_panels(&pair, &component, &config).expect("arc panels certify");
    assert!(!panels.is_empty());
    // The terminal panels are pinned at the arc's certified exit nodes.
    let first = &panels[0];
    let last = panels.last().expect("non-empty");
    assert!(first.lambda_range[0].abs() < 1.0e-12);
    assert!((last.lambda_range[1] - 0.5).abs() < 1.0e-12);
    let (bracket, proof) = curve_flux_integral(&panels, &Integrand::monomial(0, 0, 1.0));
    assert!(bracket[0].is_finite() && bracket[1].is_finite());
    assert!(proof.strip_area >= 0.0);
}

// ---------------------------------------------------------------------------
// (iii) The convergence-rate assertion: `2^(p+1)` per panel doubling.
// ---------------------------------------------------------------------------

fn bracket_width_for(degree: usize, panels: usize) -> f64 {
    let pair = CirclePair::model();
    let component = circle_component(&pair, 64, [0.0, 1.0], true);
    let config = PanelConfig {
        degree,
        panels,
        max_ladder: 6,
        tube_safety: 8.0,
        tube_samples: 16,
    };
    let certified = curve_flux_panels(&pair, &component, &config).expect("panels certify");
    let (bracket, _) = curve_flux_integral(&certified, &Integrand::constant(1.0));
    width(bracket)
}

#[test]
fn convergence_rate_matches_two_to_the_p_plus_one() {
    let degree = 3usize;
    let coarse = bracket_width_for(degree, 8);
    let fine = bracket_width_for(degree, 16);
    assert!(
        fine > 0.0 && coarse > fine,
        "widths must shrink: {coarse} -> {fine}"
    );
    let ratio = coarse / fine;
    let expected = 2.0_f64.powi(degree as i32 + 1);
    // The certified width scales as 2^(p+1); allow a factor-two band around it.
    assert!(
        ratio > expected * 0.5 && ratio < expected * 2.0,
        "ratio {ratio} not within a factor two of 2^(p+1) = {expected}"
    );
    // And a genuinely higher order converges faster at the same refinement.
    let quadratic = bracket_width_for(2, 16);
    assert!(
        quadratic > fine,
        "degree 2 width {quadratic} should exceed degree 3 width {fine}"
    );
}

// ---------------------------------------------------------------------------
// (iv) A rank-deficient construction refuses typed `RankDeficient`.
// ---------------------------------------------------------------------------

#[test]
fn rank_deficient_construction_refuses_typed() {
    let pair = RankDeficientPair;
    let point = [0.5_f64, 0.5, 0.5, 0.5];
    let component = CertifiedComponent {
        nodes: vec![CertifiedArcNode {
            lambda: 0.0,
            point,
            domain: box_radius(&point, 1.0e-3),
            direction: [1.0, 0.0, 0.0, 0.0],
            pivot: 0,
        }],
        closed: false,
        lambda_range: [0.0, 1.0],
        oriented_area: 0.0,
    };
    let config = PanelConfig::default();
    let refusal = curve_flux_panels(&pair, &component, &config).expect_err("must refuse");
    assert_eq!(refusal, TubeRefusal::RankDeficient);
    assert_eq!(refusal.code(), "rank_deficient");
}

// ---------------------------------------------------------------------------
// (v) A panel that fails the tube test splits and retries per the ladder.
// ---------------------------------------------------------------------------

#[test]
fn open_panel_splits_and_retries_on_the_ladder() {
    let pair = CirclePair::model();
    let component = circle_component(&pair, 64, [0.0, 1.0], true);
    // Start with one coarse quadratic panel over the whole loop: it cannot pass
    // the tube test, so the ladder must split.
    let config = PanelConfig {
        degree: 2,
        panels: 1,
        max_ladder: 6,
        tube_safety: 8.0,
        tube_samples: 12,
    };
    let panels = curve_flux_panels(&pair, &component, &config)
        .expect("the ladder eventually closes the coarse panel");
    assert!(
        panels.len() > 1,
        "the ladder must have split the coarse panel"
    );
    // With no ladder budget at all, the same construction refuses KrawczykOpen.
    let no_ladder = PanelConfig {
        degree: 2,
        panels: 1,
        max_ladder: 0,
        tube_safety: 8.0,
        tube_samples: 12,
    };
    let refusal = curve_flux_panels(&pair, &component, &no_ladder).expect_err("must stay open");
    assert_eq!(refusal, TubeRefusal::KrawczykOpen);
    assert_eq!(refusal.code(), "krawczyk_open");
}

// ---------------------------------------------------------------------------
// (vi) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn panels_are_bit_deterministic() {
    let pair = CirclePair::model();
    let component = circle_component(&pair, 48, [0.0, 1.0], true);
    let config = PanelConfig::default();
    let first = curve_flux_panels(&pair, &component, &config).expect("first");
    let second = curve_flux_panels(&pair, &component, &config).expect("second");
    assert_eq!(first, second);
    let (bracket_first, proof_first) = curve_flux_integral(&first, &Integrand::constant(1.0));
    let (bracket_second, proof_second) = curve_flux_integral(&second, &Integrand::constant(1.0));
    assert_eq!(bracket_first, bracket_second);
    assert_eq!(proof_first, proof_second);
}

// ---------------------------------------------------------------------------
// (vii) The landed reuse anchors and the additive door.
// ---------------------------------------------------------------------------

#[test]
fn reuse_map_anchors_are_the_landed_machinery() {
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    let tangent_tube = include_str!("../src/atlas/tangent_tube.rs");
    assert!(characteristic.contains("fn certify_direction_root"));
    assert!(characteristic.contains("fn seed_pair"));
    assert!(tangent_tube.contains("fn det3_dd"));
    assert!(tangent_tube.contains("fn det3_dd_residual"));
    assert!(characteristic.contains("fn pivot_minor_sign_definite"));
    // LP-ELIGIBILITY-BRIDGE-1: the additive door registered the curve-flux
    // leaf in the CT-500 registration block (the module now resolves in the
    // production crate). The `#[path]` harness is otherwise untouched.
    let spine = include_str!("../src/atlas/mod.rs");
    assert!(spine.contains("pub mod curve_flux;"));
}

// ---------------------------------------------------------------------------
// Fixture evidence: filed to `probe_out/curveflux1/`.
// ---------------------------------------------------------------------------

#[test]
fn files_fixture_evidence() {
    let pair = CirclePair::model();
    let component = circle_component(&pair, 64, [0.0, 1.0], true);
    let config = PanelConfig::default();
    let panels = curve_flux_panels(&pair, &component, &config).expect("panels certify");
    let (bracket, proof) = curve_flux_integral(&panels, &Integrand::constant(1.0));
    let coarse = bracket_width_for(3, 8);
    let fine = bracket_width_for(3, 16);
    let report = format!(
        "{{\n  \"packet\": \"LP-CURVEFLUX-1\",\n  \"model_radius\": {:.17},\n  \"golden\": {:.30},\n  \"bracket\": [{:.17}, {:.17}],\n  \"contains_golden\": {},\n  \"swap_bound\": {:.6e},\n  \"sup_g\": {:.6e},\n  \"strip_area\": {:.6e},\n  \"panels\": {},\n  \"width_degree3_8panels\": {:.6e},\n  \"width_degree3_16panels\": {:.6e},\n  \"convergence_ratio\": {:.6},\n  \"allowed_ratio\": {:.6}\n}}\n",
        pair.radius,
        GOLDEN,
        bracket[0],
        bracket[1],
        bracket[0] <= GOLDEN && GOLDEN <= bracket[1],
        proof.swap_bound,
        proof.sup_g,
        proof.strip_area,
        panels.len(),
        coarse,
        fine,
        coarse / fine,
        2.0_f64.powi(4),
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|parent| parent.join("probe_out").join("curveflux1"));
    if let Some(directory) = root {
        let _ = std::fs::create_dir_all(&directory);
        let _ = std::fs::write(directory.join("ladder.json"), report);
        let _ = std::fs::write(directory.join("trace.txt"), curve_flux_trace(&panels));
    }
}
