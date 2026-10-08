//! LP-FLUX-SOUNDNESS-1 required suite -- the audit's wrong-number classes
//! converted into typed refusals.
//!
//! The audit (LP-FLUX-THEOREM-AUDIT-1) found the landed certified curve-flux
//! fold admitted classes it could not integrate (edge-terminal components), did
//! not consume the component orientation, summed every component of every pair
//! with no single-coverage proof, and used an unguarded length constant. This
//! suite exercises the amendment:
//!
//! * (i)   an edge-terminal component WITHOUT a certified region side refuses
//!         `OpenBoundary` (LP-FLUX-WIRE-2 P2: the arm is probe-gated, not
//!         closed-only);
//! * (ii)  an orientation-mismatched component refuses `OrientationMismatch`;
//! * (iii) a zero-orientation component refuses `ZeroOrientation`;
//! * (iv)  a two-component candidate pair refuses `MultiComponent`;
//! * (v)   a degree-9 panel request refuses `PanelFit` at the guard;
//! * (vi)  a fully-closed single-component task still installs end-to-end;
//! * (vii) disarmed is byte-identical to the landed path.
//!
//! The CT-000 spine does not declare the curve-flux leaf, so the suite compiles
//! the crate's module tree directly with `#[path]` and re-exports the leaves
//! under an `atlas` alias (the LP-ELIGIBILITY-BRIDGE-1 precedent).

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
    CertifiedComponent, Integrand, PanelConfig, TubeRefusal, certified_component_from_trace,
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
// The model problem (the LP-CURVEFLUX-1 circle pair).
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

fn run_crossing() -> (BooleanVolumeCertificate, CurveFluxCensus) {
    let (a, b) = crossing_boxes();
    let certificate =
        certify_boolean_volume(&a, &b, &options(0.1)).expect("the crossing fixture certifies");
    let census = curve_flux_census();
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
    (certificate, census)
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

// ---------------------------------------------------------------------------
// (i) edge-terminal is probe-gated (LP-FLUX-WIRE-2 P2 re-expansion).
// ---------------------------------------------------------------------------

#[test]
fn edge_terminal_component_refuses_without_a_certified_region_side() {
    // LP-FLUX-WIRE-2: the positive edge-terminal arm needs a certified region
    // side (the region-choice probe). Without it, the typed OpenBoundary refusal
    // stands.
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let component = PairFluxComponent {
        bracket: [0.0, 0.0],
        closed: false,
        edge_terminal: true,
        region_side: None,
        footprint: default_footprint(),
        orientation: 1.0,
        circulation: 1.0,
    };
    let refusal = install_curve_flux_task(0, true, &[Some(vec![component])])
        .expect_err("an edge-terminal component without a certified region side refuses");
    assert_eq!(refusal, CurveFluxIneligibility::OpenBoundary);
    assert_eq!(refusal.code(), "open_boundary");
    assert_eq!(curve_flux_census().leaves_folded, 0);
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

#[test]
fn edge_terminal_component_with_region_side_installs() {
    // LP-FLUX-WIRE-2 P2: with a certified region side the edge-terminal arm is
    // eligible (the producer has already folded the u = 1 edge term into the
    // bracket).
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let component = PairFluxComponent {
        bracket: [0.25, 0.25],
        closed: false,
        edge_terminal: true,
        region_side: Some(true),
        footprint: default_footprint(),
        orientation: 1.0,
        circulation: 1.0,
    };
    let installed = install_curve_flux_task(0, true, &[Some(vec![component])])
        .expect("a probe-certified edge-terminal component is eligible");
    assert_eq!(installed, [0.25, 0.25]);
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (ii) the panel circulation sign must match the component orientation.
// ---------------------------------------------------------------------------

#[test]
fn orientation_mismatch_refuses() {
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let component = PairFluxComponent {
        bracket: [0.0, 0.0],
        closed: true,
        edge_terminal: false,
        region_side: None,
        footprint: default_footprint(),
        orientation: 1.0,
        circulation: -1.0,
    };
    let refusal = install_curve_flux_task(0, true, &[Some(vec![component])])
        .expect_err("a circulation/orientation mismatch is a wrong sign");
    assert_eq!(refusal, CurveFluxIneligibility::OrientationMismatch);
    assert_eq!(refusal.code(), "orientation_mismatch");
    assert_eq!(curve_flux_census().tasks_refused_orientation_mismatch, 1);
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (iii) a zero-orientation component refuses.
// ---------------------------------------------------------------------------

#[test]
fn zero_orientation_refuses() {
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let component = PairFluxComponent {
        bracket: [0.0, 0.0],
        closed: true,
        edge_terminal: false,
        region_side: None,
        footprint: default_footprint(),
        orientation: 0.0,
        circulation: 1.0,
    };
    let refusal = install_curve_flux_task(0, true, &[Some(vec![component])])
        .expect_err("a degenerate orientation cannot tie the sign");
    assert_eq!(refusal, CurveFluxIneligibility::ZeroOrientation);
    assert_eq!(refusal.code(), "zero_orientation");
    assert_eq!(curve_flux_census().tasks_refused_zero_orientation, 1);
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (iv) two components on one candidate pair refuse (single coverage unproven).
// ---------------------------------------------------------------------------

#[test]
fn two_components_on_one_pair_refuse() {
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let one = PairFluxComponent {
        bracket: [0.5, 0.5],
        closed: true,
        edge_terminal: false,
        region_side: None,
        footprint: default_footprint(),
        orientation: 1.0,
        circulation: 1.0,
    };
    let two = PairFluxComponent {
        bracket: [0.25, 0.25],
        closed: true,
        edge_terminal: false,
        region_side: None,
        footprint: default_footprint(),
        orientation: -1.0,
        circulation: -1.0,
    };
    let refusal = install_curve_flux_task(0, true, &[Some(vec![one, two])])
        .expect_err("two components on one pair would double the bracket");
    assert_eq!(refusal, CurveFluxIneligibility::MultiComponent);
    assert_eq!(refusal.code(), "multi_component");
    assert_eq!(curve_flux_census().tasks_refused_multi_component, 1);
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (v) the degree guard: a request above PANEL_FIT_MAX_DEGREE refuses PanelFit.
// ---------------------------------------------------------------------------

#[test]
fn degree_above_the_guard_refuses_panel_fit() {
    assert_eq!(atlas::curve_flux::PANEL_FIT_MAX_DEGREE, 8);
    let pair = CirclePair::model();
    let trace = trace_circle(&pair, 32, true);
    let component = certified_component_from_trace(&pair, &trace).expect("lift");
    let config = PanelConfig {
        degree: 9,
        ..PanelConfig::default()
    };
    let refusal =
        curve_flux_panels(&pair, &component, &config).expect_err("degree 9 is above the guard");
    assert_eq!(refusal, TubeRefusal::PanelFit);
    assert_eq!(refusal.code(), "panel_fit");

    // Degree 8 (the guard) is still permitted and fits.
    let permitted = PanelConfig {
        degree: 8,
        ..PanelConfig::default()
    };
    assert!(curve_flux_panels(&pair, &component, &permitted).is_ok());
}

// ---------------------------------------------------------------------------
// (vi) the golden path: a closed single-component task still installs.
// ---------------------------------------------------------------------------

#[test]
fn closed_single_component_still_installs() {
    let pair = CirclePair::model();
    let trace = trace_circle(&pair, 48, true);
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));

    let facts = curve_flux_component_facts(&pair, &trace).expect("component facts certify");
    assert!(facts.1, "the model loop is closed");
    assert!(!facts.2, "the model loop is not edge-terminal");
    assert_eq!(facts.3, 1.0, "the counter-clockwise walk is +1");
    assert_eq!(facts.4, 1.0, "the panel circulation matches");

    let component = certified_component_from_trace(&pair, &trace).expect("lift");
    let panels = curve_flux_panels(&pair, &component, &PanelConfig::default()).expect("panels");
    let (direct, _) = curve_flux_integral(&panels, &Integrand::constant(1.0));
    assert_eq!(facts.0, direct, "producer bracket agrees bit-identically");

    let installed = install_curve_flux_task(0, true, &[Some(vec![component_of(facts)])])
        .expect("a closed single-component task stays eligible");
    assert_eq!(installed, direct);

    let (_, census) = run_crossing();
    assert_eq!(census.leaves_folded, 1, "the eligible leaf folds once");
    assert_eq!(census.leaves_ineligible, 0);
    assert_eq!(census.tasks_refused_zero_orientation, 0);
    assert_eq!(census.tasks_refused_orientation_mismatch, 0);
    assert_eq!(census.tasks_refused_multi_component, 0);
}

// ---------------------------------------------------------------------------
// (vii) disarmed is byte-identical to the landed path.
// ---------------------------------------------------------------------------

#[test]
fn disarmed_is_byte_identical_to_the_landed_path() {
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(false));
    let (landed, census_off) = run_crossing();
    assert_eq!(census_off.leaves_consulted, 0);

    reset_curve_flux_door();
    set_curve_flux_enabled(None);
    let (landed_none, census_none) = run_crossing();
    assert_eq!(certificate_bits(&landed), certificate_bits(&landed_none));
    assert_eq!(census_none.leaves_consulted, 0);
}

// ---------------------------------------------------------------------------
// Fixture evidence: filed to `probe_out/flux_soundness1/`.
// ---------------------------------------------------------------------------

#[test]
fn files_fixture_evidence() {
    let pair = CirclePair::model();
    let trace = trace_circle(&pair, 48, true);
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let facts = curve_flux_component_facts(&pair, &trace).expect("facts");
    install_curve_flux_task(0, true, &[Some(vec![component_of(facts)])]).expect("install");
    let (_, census) = run_crossing();
    let report = format!(
        "{{\n  \"packet\": \"LP-FLUX-SOUNDNESS-1\",\n  \"degree_guard\": {},\n  \"model_bracket\": [{:.17}, {:.17}],\n  \"model_contains_golden\": {},\n  \"model_orientation\": {:.1},\n  \"model_circulation\": {:.1},\n  \"leaves_folded\": {},\n  \"tasks_refused_zero_orientation\": {},\n  \"tasks_refused_orientation_mismatch\": {},\n  \"tasks_refused_multi_component\": {}\n}}\n",
        atlas::curve_flux::PANEL_FIT_MAX_DEGREE,
        facts.0[0],
        facts.0[1],
        facts.0[0] <= GOLDEN && GOLDEN <= facts.0[1],
        facts.3,
        facts.4,
        census.leaves_folded,
        census.tasks_refused_zero_orientation,
        census.tasks_refused_orientation_mismatch,
        census.tasks_refused_multi_component,
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|parent| parent.join("probe_out").join("flux_soundness1"));
    if let Some(directory) = root {
        let _ = std::fs::create_dir_all(&directory);
        let _ = std::fs::write(directory.join("soundness1_fixtures.json"), report);
    }
}
