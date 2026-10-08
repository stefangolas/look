//! LP-ELIGIBILITY-BRIDGE-1 required suite -- the eligibility producer.
//!
//! The curve-flux core (`src/atlas/curve_flux.rs`) is lifted from the certified
//! slab chain (`atlas::tangent_tube::TraceOutcome`) into a `CertifiedComponent`,
//! the panel ladder certifies the per-component trim-flux bracket, and the
//! `bd_bridge` producer assembles each patch task's three-condition eligibility
//! facts and installs the folded leaf. The CT-000 spine did not declare the
//! tangent-tube or curve-flux leaves, so this suite compiles the crate's module
//! tree directly with `#[path]` and re-exports the leaves under an `atlas`
//! alias (the LP-CURVEFLUX-1 / LP-CURVEFLUX-WIRE-1 precedent).
//!
//! Coverage (PACKET.md Part C):
//! * (i)   the lift from a synthetic certified slab chain;
//! * (ii)  the producer end-to-end and the bracket agreement with the core;
//! * (iii) the refusal side (non-unit weight / rank-deficient lift);
//! * (iv)  determinism;
//! * (v)   the `curve_flux` registration resolves.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    dead_code,
    unused_imports
)]

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

#[path = "../src/atlas/curve_flux.rs"]
pub mod atlas_curve_flux;

#[path = "../src/atlas/flux_poly.rs"]
pub mod flux_poly;

#[path = "../src/atlas/flux_rational.rs"]
pub mod flux_rational;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_curve_flux as curve_flux;
    pub use crate::atlas_spine::{contract, refusal};
    pub use crate::atlas_tangent_tube as tangent_tube;
    pub use crate::atlas_tangent_tube::characteristic;
    pub use crate::{flux_poly, flux_rational};
}

#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/exceptions.rs"]
mod exceptions;
#[path = "../src/facade.rs"]
mod facade;
#[path = "../src/gil.rs"]
mod gil;
#[path = "../src/glb_emit.rs"]
mod glb_emit;
#[path = "../src/marshal.rs"]
mod marshal;
#[path = "../src/python.rs"]
mod python;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use atlas::characteristic::{Box4, CharacteristicPair, Point4};
use atlas::chart_inclusion::Interval;
use atlas::curve_flux::{
    CertifiedComponent, Integrand, PanelConfig, certified_component_from_trace,
    curve_flux_component_facts, curve_flux_integral, curve_flux_panels,
};
use atlas::tangent_tube::{Slab, TraceOutcome};

use bd_bridge::membership::{
    BooleanVolumeCertificate, BooleanVolumeOptions, ComponentFootprint, CurveFluxCensus,
    CurveFluxIneligibility, PairFluxComponent, certify_boolean_volume, curve_flux_census,
    install_curve_flux_task, reset_curve_flux_door, set_curve_flux_enabled,
};
use python::binding::VolumeRow;

const PI: f64 = std::f64::consts::PI;
const GOLDEN: f64 = 0.024814214554489765163819678531_f64;

// ---------------------------------------------------------------------------
// The model problem (the LP-CURVEFLUX-1 circle pair): a warped sheet vs a cap
// whose contact projects onto a circle.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct CirclePair {
    radius: f64,
}

impl CirclePair {
    fn model() -> CirclePair {
        CirclePair {
            radius: (GOLDEN / PI).sqrt(),
        }
    }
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

fn deg(x: f64) -> Interval {
    [x, x]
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
/// the cofactor gauge (and the lift) refuses.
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
// Synthetic certified slab chain around the model circle.
// ---------------------------------------------------------------------------

fn box_radius(point: &Point4, rho: f64) -> Box4 {
    [
        [point[0] - rho, point[0] + rho],
        [point[1] - rho, point[1] + rho],
        [point[2] - rho, point[2] + rho],
        [point[3] - rho, point[3] + rho],
    ]
}

/// One certified slab whose `certified` box is tight around `point`.
fn slab_at(point: Point4) -> Slab {
    let certified = box_radius(&point, 1.0e-6);
    Slab {
        start: point,
        predictor: point,
        anchor: point,
        complement: [[0.0; 3]; 4],
        certified,
        reach: certified,
        radius: 1.0e-6,
        r_minus: 1.0e-6,
        r_plus: 1.0e-6,
        r_selected_over_r_minus: 1.0,
        l0: 0.0,
        margin: 0.0,
        tangent: [0.0, 0.0, 0.0, 0.0],
    }
}

/// A synthetic trace whose certified boxes sit on a circle in `(u, v)`
/// (`s = u`, `t = v`).
fn trace_circle(pair: &CirclePair, count: usize, closed: bool) -> TraceOutcome {
    let radius = pair.radius;
    let mut anchors = Vec::with_capacity(count);
    let mut slabs = Vec::with_capacity(count);
    for index in 0..count {
        let theta = 2.0 * PI * (index as f64) / (count as f64);
        let point = [
            radius * theta.cos(),
            radius * theta.sin(),
            radius * theta.cos(),
            radius * theta.sin(),
        ];
        anchors.push(point);
        slabs.push(slab_at(point));
    }
    TraceOutcome {
        anchors,
        slabs,
        closed,
        ambiguous: false,
        steps: count,
        rank_floor_minimum: 1.0,
        r_selected_over_r_minus: 1.0,
        rejections: [0; 4],
        exit_face: None,
        exit_anchor: None,
        exit_tangent: None,
        exit_certified: false,
    }
}

// ---------------------------------------------------------------------------
// The crossing-box boolean fixture (the door's consumer).
// ---------------------------------------------------------------------------

fn quad_patch(c00: [f64; 3], c10: [f64; 3], c11: [f64; 3], c01: [f64; 3]) -> VolumeRow {
    let e0 = [1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0];
    let e1 = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
    let corners = [[c00, c01], [c10, c11]];
    let mut numerator = vec![vec![[0.0f64; 3]; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            let mut acc = [0.0f64; 3];
            for (a, pair) in corners.iter().enumerate() {
                for (b, corner) in pair.iter().enumerate() {
                    let wa = if a == 0 { e0[i] } else { e1[i] };
                    let wb = if b == 0 { e0[j] } else { e1[j] };
                    let coeff = wa * wb;
                    for (slot, value) in acc.iter_mut().zip(corner.iter()) {
                        *slot += coeff * value;
                    }
                }
            }
            numerator[i][j] = acc;
        }
    }
    VolumeRow {
        numerator,
        weights: vec![vec![1.0f64; 4]; 4],
        orientation: 1.0,
    }
}

fn box_rows(lo: [f64; 3], hi: [f64; 3]) -> Vec<VolumeRow> {
    let [x0, y0, z0] = lo;
    let [x1, y1, z1] = hi;
    vec![
        quad_patch([x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]),
        quad_patch([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]),
        quad_patch([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]),
        quad_patch([x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]),
        quad_patch([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]),
        quad_patch([x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]),
    ]
}

fn crossing_boxes() -> (Vec<VolumeRow>, Vec<VolumeRow>) {
    (
        box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]),
        box_rows([0.5, 0.5, 0.5], [1.5, 1.5, 3.0]),
    )
}

fn options(relative_tolerance: f64) -> BooleanVolumeOptions {
    let mut options = BooleanVolumeOptions::default();
    options.relative_tolerance = relative_tolerance;
    options.max_depth = 10;
    options.enforce_bbox_certificate = false;
    options
}

/// Runs the crossing fixture against whatever leaf is currently installed. Does
/// NOT reset the door first, so an installed producer leaf is consumed.
fn run_crossing() -> (BooleanVolumeCertificate, CurveFluxCensus) {
    let (a, b) = crossing_boxes();
    let certificate =
        certify_boolean_volume(&a, &b, &options(0.1)).expect("the crossing fixture certifies");
    let census = curve_flux_census();
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
    (certificate, census)
}

fn default_footprint() -> ComponentFootprint {
    ComponentFootprint {
        uv_box: [0.0, 1.0, 0.0, 1.0],
        lambda_range: [0.0, 1.0],
    }
}

fn component_of(facts: ([f64; 2], bool, bool, f64, f64)) -> PairFluxComponent {
    PairFluxComponent {
        bracket: facts.0,
        closed: facts.1,
        edge_terminal: facts.2,
        region_side: None,
        footprint: default_footprint(),
        orientation: facts.3,
        circulation: facts.4,
    }
}

fn certificate_bits(c: &BooleanVolumeCertificate) -> [u64; 8] {
    [
        c.bracket_lo.to_bits(),
        c.bracket_hi.to_bits(),
        c.value.to_bits(),
        c.width.to_bits(),
        c.intersection_lo.to_bits(),
        c.intersection_hi.to_bits(),
        c.scheduler.refinements,
        c.scheduler.global_width.to_bits(),
    ]
}

// ---------------------------------------------------------------------------
// (i) the lift from a synthetic certified slab chain.
// ---------------------------------------------------------------------------

#[test]
fn lift_matches_the_certified_slab_chain() {
    let pair = CirclePair::model();
    let trace = trace_circle(&pair, 8, true);
    let component = certified_component_from_trace(&pair, &trace).expect("lift");
    assert_eq!(component.nodes.len(), 8);
    assert!(component.closed);
    assert_eq!(component.lambda_range, [0.0, 1.0]);
    assert_eq!(component.oriented_area, 1.0, "counter-clockwise walk is +1");
    assert_eq!(component.nodes[0].lambda, 0.0);
    assert_eq!(component.nodes[7].lambda, 1.0);
    for window in component.nodes.windows(2) {
        assert!(window[0].lambda < window[1].lambda, "lambda ascends");
    }
    for (index, node) in component.nodes.iter().enumerate() {
        let theta = 2.0 * PI * (index as f64) / 8.0;
        let u = pair.radius * theta.cos();
        let v = pair.radius * theta.sin();
        assert!(
            (node.point[0] - u).abs() < 1.0e-9 && (node.point[1] - v).abs() < 1.0e-9,
            "node {index} midpoint matches the construction"
        );
    }

    let mut ambiguous = trace.clone();
    ambiguous.ambiguous = true;
    assert!(certified_component_from_trace(&pair, &ambiguous).is_none());
    let mut empty = trace;
    empty.anchors.clear();
    assert!(certified_component_from_trace(&pair, &empty).is_none());
}

// ---------------------------------------------------------------------------
// (ii) the producer end-to-end and the bracket agreement with the core.
// ---------------------------------------------------------------------------

#[test]
fn producer_installs_an_eligible_leaf_and_agrees_with_the_core() {
    let pair = CirclePair::model();
    let trace = trace_circle(&pair, 48, true);
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));

    let facts = curve_flux_component_facts(&pair, &trace).expect("component facts certify");
    assert!(facts.1, "the model loop is closed");
    assert!(!facts.2, "the model loop is not edge-terminal");

    let component = certified_component_from_trace(&pair, &trace).expect("lift");
    let panels = curve_flux_panels(&pair, &component, &PanelConfig::default()).expect("panels");
    let (direct, _) = curve_flux_integral(&panels, &Integrand::constant(1.0));
    assert_eq!(facts.0, direct, "producer bracket agrees bit-identically");

    let installed =
        install_curve_flux_task(0, true, &[Some(vec![component_of(facts)])]).expect("eligible");
    assert_eq!(installed, direct);

    let (_, census) = run_crossing();
    assert_eq!(census.leaves_folded, 1, "the eligible leaf folds once");
    assert_eq!(census.leaves_ineligible, 0);

    // Disarmed: the producer does not run and no leaf installs.
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(false));
    let (_, census_off) = run_crossing();
    assert_eq!(census_off.leaves_folded, 0);
    assert_eq!(census_off.leaves_consulted, 0);
}

// ---------------------------------------------------------------------------
// (iii) the refusal side.
// ---------------------------------------------------------------------------

#[test]
fn refusal_side_installs_nothing() {
    let pair = CirclePair::model();
    let trace = trace_circle(&pair, 48, true);
    let facts = curve_flux_component_facts(&pair, &trace).expect("facts");

    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let non_unit =
        install_curve_flux_task(0, false, &[Some(vec![component_of(facts)])]).expect_err("unit");
    assert_eq!(non_unit, CurveFluxIneligibility::NonUnitWeightPolynomial);
    assert_eq!(non_unit.code(), "non_unit_weight_polynomial");
    assert_eq!(curve_flux_census().leaves_folded, 0);

    // A rank-deficient pair cannot be lifted at all -> uncertified condition 1.
    let rank_deficient = RankDeficientPair;
    let rd_trace = trace_circle(&pair, 8, true);
    assert!(curve_flux_component_facts(&rank_deficient, &rd_trace).is_none());
    let uncertified = install_curve_flux_task(1, true, &[None]).expect_err("contact uncertified");
    assert_eq!(uncertified, CurveFluxIneligibility::ContactUncertified);
    assert_eq!(uncertified.code(), "contact_uncertified");
    assert_eq!(curve_flux_census().leaves_folded, 0);

    // LP-FLUX-WIRE-2 (P2): the model above is closed and stays eligible; the
    // edge-terminal arm is now probe-gated (region-choice lemma), so an
    // edge-terminal component WITHOUT a certified region side stays ineligible
    // and refuses typed.
    let edge_terminal = PairFluxComponent {
        bracket: [0.0, 0.0],
        closed: false,
        edge_terminal: true,
        region_side: None,
        footprint: default_footprint(),
        orientation: 1.0,
        circulation: 1.0,
    };
    let open = install_curve_flux_task(2, true, &[Some(vec![edge_terminal])])
        .expect_err("an edge-terminal component without a certified region side refuses");
    assert_eq!(open, CurveFluxIneligibility::OpenBoundary);

    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (iv) determinism.
// ---------------------------------------------------------------------------

#[test]
fn producer_is_deterministic() {
    let pair = CirclePair::model();
    let trace = trace_circle(&pair, 32, true);
    let first = curve_flux_component_facts(&pair, &trace).expect("first");
    let second = curve_flux_component_facts(&pair, &trace).expect("second");
    assert_eq!(first, second);

    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let a = install_curve_flux_task(0, true, &[Some(vec![component_of(first)])]).expect("a");
    reset_curve_flux_door();
    let b = install_curve_flux_task(0, true, &[Some(vec![component_of(second)])]).expect("b");
    assert_eq!(a, b);

    set_curve_flux_enabled(Some(true));
    reset_curve_flux_door();
    install_curve_flux_task(0, true, &[Some(vec![component_of(first)])]).expect("first install");
    let (certificate_first, census_first) = run_crossing();

    set_curve_flux_enabled(Some(true));
    reset_curve_flux_door();
    install_curve_flux_task(0, true, &[Some(vec![component_of(second)])]).expect("second install");
    let (certificate_second, census_second) = run_crossing();

    assert_eq!(
        certificate_bits(&certificate_first),
        certificate_bits(&certificate_second)
    );
    assert_eq!(census_first, census_second);
    assert_eq!(census_first.leaves_folded, 1);
}

// ---------------------------------------------------------------------------
// (v) the registration resolves.
// ---------------------------------------------------------------------------

#[test]
fn curve_flux_registration_resolves() {
    let spine = include_str!("../src/atlas/mod.rs");
    assert!(spine.contains("pub mod curve_flux;"));
    let config = atlas::curve_flux::PanelConfig::default();
    assert_eq!(config.degree, 3);
    // The registered path resolves from the production-crate harness.
    let _panels = atlas::curve_flux::curve_flux_panels::<CirclePair>;
}

// ---------------------------------------------------------------------------
// Fixture evidence: filed to `probe_out/bridge1/`.
// ---------------------------------------------------------------------------

#[test]
fn files_fixture_evidence() {
    let pair = CirclePair::model();
    let trace = trace_circle(&pair, 48, true);
    let facts = curve_flux_component_facts(&pair, &trace).expect("facts");
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    install_curve_flux_task(0, true, &[Some(vec![component_of(facts)])]).expect("install");
    let (_, census) = run_crossing();
    let report = format!(
        "{{\n  \"packet\": \"LP-ELIGIBILITY-BRIDGE-1\",\n  \"model_bracket\": [{:.17}, {:.17}],\n  \"model_contains_golden\": {},\n  \"leaves_consulted\": {},\n  \"leaves_folded\": {},\n  \"leaves_ineligible\": {}\n}}\n",
        facts.0[0],
        facts.0[1],
        facts.0[0] <= GOLDEN && GOLDEN <= facts.0[1],
        census.leaves_consulted,
        census.leaves_folded,
        census.leaves_ineligible,
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|parent| parent.join("probe_out").join("bridge1"));
    if let Some(directory) = root {
        let _ = std::fs::create_dir_all(&directory);
        let _ = std::fs::write(directory.join("bridge1_fixtures.json"), report);
    }
}
