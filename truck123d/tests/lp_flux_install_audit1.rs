//! LP-FLUX-INSTALL-AUDIT-1 required suite -- the eligibility producer made
//! observable.
//!
//! The three producer packets before this one landed green synthetic fixtures
//! while BOTH real rows stayed bit-identical to disarmed: the install verdict
//! was discarded, the producer census never reached the run counters, and the
//! `curve_flux_diag` was emitted only on the success path. This suite pins the
//! new instrumentation:
//!
//! * (i)   the per-task install verdict counters count constructed cond1/2/3
//!   failures correctly;
//! * (ii)  the run-level fold carries the per-pair component classification to
//!   the census that the diag renders;
//! * (iii) the diag emits on a REFUSAL path;
//! * (iv)  the trimmed real-trace fixture classifies exactly as captured
//!   (S1: the 1e-12 edge-terminal POINT test misses a slab whose certified box
//!   reaches the edge);
//! * (v)   the disarmed run is byte-identical.
//!
//! The producer body itself is `#[cfg(not(test))]`; this suite exercises the
//! install rule, the fold and the emit directly (the LP-ELIGIBILITY-BRIDGE-1 /
//! LP-SEPARATED-RECORDS-1 harness precedent), compiling the crate's module tree
//! with `#[path]`.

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
    CURVE_FLUX_EDGE_TOLERANCE, certified_component_from_trace, curve_flux_component_facts,
};
use atlas::tangent_tube::{Slab, TraceOutcome};

use bd_bridge::membership::{
    ComponentFootprint,
    BooleanVolumeCertificate, BooleanVolumeOptions, CurveFluxInstallVerdict, PairFluxComponent,
    PairProjectionCensus, certify_boolean_volume, classify_curve_flux_install, curve_flux_census,
    fold_curve_flux_component_census, install_curve_flux_task_verdict, no_contact_flux_record,
    reset_curve_flux_door, set_curve_flux_enabled,
};
use bd_bridge::with_trace_capture;
use python::binding::VolumeRow;

use std::sync::Mutex;

const PI: f64 = std::f64::consts::PI;
const GOLDEN: f64 = 0.024814214554489765163819678531_f64;

/// Serializes the one fixture that arms the process-global `LOOK_TRACE`.
static ENV_LOCK: Mutex<()> = Mutex::new(());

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

fn model_contact() -> ([f64; 2], bool, bool, f64, f64) {
    let pair = CirclePair::model();
    let trace = trace_circle(&pair, 48, true);
    curve_flux_component_facts(&pair, &trace).expect("the model component facts certify")
}

fn component_of(facts: ([f64; 2], bool, bool, f64, f64)) -> PairFluxComponent {
    PairFluxComponent {
        bracket: facts.0,
        closed: facts.1,
        edge_terminal: facts.2,
        // LP-FLUX-WIRE-2 fields: the facts carry the component's real
        // orientation and circulation; the footprint stays neutral (this
        // audit's classification uses closed/edge_terminal only).
        region_side: None,
        footprint: ComponentFootprint {
            uv_box: [0.0, 0.0, 0.0, 0.0],
            lambda_range: [0.0, 0.0],
        },
        orientation: facts.3,
        circulation: facts.4,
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
// (iv) The trimmed real-trace fixture (S1).
//
// The real contact traces stop ~one slab-width short of the patch-domain edge:
// the slab's certified box reaches the boundary, but its float MIDPOINT sits at
// `slab_width`. The landed edge-terminal test (`curve_flux_component_facts`,
// `atlas/curve_flux.rs:360-367`) probes the POINT against `CURVE_FLUX_EDGE_TOLERANCE`
// (1e-12), so it reads `edge_terminal = false` and condition 3 refuses. This is
// the exact shape captured from the real dump (Part B): an OPEN trace, no node
// point within 1e-12 of an edge, and a terminal certified box touching `u = 0`.
// ---------------------------------------------------------------------------

/// The trimmed real-trace capture: `(u, v) = (w, v(w))` for `w = 1e-6`, with
/// each node's certified box spanning `[0, 2w] x [v-w, v+w]` so the midpoint is
/// exactly `w` and the box reaches the domain edge.
const REAL_TRACE_SLAB_WIDTH: f64 = 1.0e-6;
const REAL_TRACE_NODES: usize = 4;

fn real_trace_fixture(pair: &CirclePair) -> TraceOutcome {
    let r = pair.radius;
    let mut anchors = Vec::with_capacity(REAL_TRACE_NODES);
    let mut slabs = Vec::with_capacity(REAL_TRACE_NODES);
    for index in 0..REAL_TRACE_NODES {
        let u = REAL_TRACE_SLAB_WIDTH * (index as f64 + 1.0);
        let v = (r * r - u * u).sqrt();
        let point = [u, v, u, v];
        anchors.push(point);
        let certified: Box4 = [
            [0.0, 2.0 * u],
            [v - REAL_TRACE_SLAB_WIDTH, v + REAL_TRACE_SLAB_WIDTH],
            [u - REAL_TRACE_SLAB_WIDTH, u + REAL_TRACE_SLAB_WIDTH],
            [v - REAL_TRACE_SLAB_WIDTH, v + REAL_TRACE_SLAB_WIDTH],
        ];
        slabs.push(Slab {
            start: point,
            predictor: point,
            anchor: point,
            complement: [[0.0; 3]; 4],
            certified,
            reach: certified,
            radius: REAL_TRACE_SLAB_WIDTH,
            r_minus: REAL_TRACE_SLAB_WIDTH,
            r_plus: REAL_TRACE_SLAB_WIDTH,
            r_selected_over_r_minus: 1.0,
            l0: 0.0,
            margin: 0.0,
            tangent: [0.0, 0.0, 0.0, 0.0],
        });
    }
    TraceOutcome {
        anchors,
        slabs,
        closed: false,
        ambiguous: false,
        steps: REAL_TRACE_NODES,
        rank_floor_minimum: 1.0,
        r_selected_over_r_minus: 1.0,
        rejections: [0; 4],
        exit_face: None,
        exit_anchor: None,
        exit_tangent: None,
        exit_certified: false,
    }
}

#[test]
fn real_trace_fixture_classifies_as_captured() {
    let pair = CirclePair::model();
    let trace = real_trace_fixture(&pair);
    let component = certified_component_from_trace(&pair, &trace).expect("the real trace lifts");
    assert!(!component.closed, "the captured trace is OPEN");
    assert_eq!(component.nodes.len(), REAL_TRACE_NODES);

    // S1: the point test reads every node coordinate as strictly interior.
    let point_edge_terminal = component.nodes.iter().any(|node| {
        let on_edge = |coordinate: f64| {
            coordinate.abs() <= CURVE_FLUX_EDGE_TOLERANCE
                || (coordinate - 1.0).abs() <= CURVE_FLUX_EDGE_TOLERANCE
        };
        on_edge(node.point[0]) || on_edge(node.point[1])
    });
    assert!(
        !point_edge_terminal,
        "S1: the 1e-12 point test misses the edge"
    );

    // The terminal slab's certified box DOES reach the domain edge, so a
    // certified-box test would read edge-terminal instead.
    let box_reaches_edge = component.nodes.iter().any(|node| {
        node.domain[0][0] <= CURVE_FLUX_EDGE_TOLERANCE
            || node.domain[1][0] <= CURVE_FLUX_EDGE_TOLERANCE
    });
    assert!(
        box_reaches_edge,
        "S1: the terminal certified box reaches the edge"
    );

    // The classification, under the CURRENT contract: LP-FLUX-WIRE-2 item 5a
    // (S1) replaced the 1e-12 point test with the certified-box test, so the
    // component whose boxes reach the edge now reads edge_terminal = true
    // (the audit capture recorded the superseded point-test result, false).
    // Condition 3 no longer refuses on this alone: the component is
    // edge-terminal and proceeds to the certified region probe.
    let facts = curve_flux_component_facts(&pair, &trace).expect("the fixture facts certify");
    assert!(!facts.1, "captured: not closed");
    assert!(
        facts.2,
        "S1 fixed: the landed edge_terminal flag is the certified-box test"
    );
    assert_ne!(
        facts.2, point_edge_terminal,
        "point test vs certified-box test disagree on this fixture (the S1 finding)"
    );
}

// ---------------------------------------------------------------------------
// (i) the per-task install verdict counters.
// ---------------------------------------------------------------------------

#[test]
fn verdict_counters_count_constructed_failures() {
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));

    let contact = component_of(model_contact());
    let interior = PairFluxComponent {
        bracket: [0.0, 0.0],
        closed: false,
        edge_terminal: false,
        region_side: None,
        footprint: ComponentFootprint {
            uv_box: [0.0, 0.0, 0.0, 0.0],
            lambda_range: [0.0, 0.0],
        },
        orientation: 1.0,
        circulation: 1.0,
    };
    let empty = no_contact_flux_record(0, 1).components.expect("a record");

    assert_eq!(
        classify_curve_flux_install(true, &[Some(vec![contact])]),
        CurveFluxInstallVerdict::Installed
    );
    assert_eq!(
        classify_curve_flux_install(true, &[None]),
        CurveFluxInstallVerdict::Cond1Blocked
    );
    assert_eq!(
        classify_curve_flux_install(false, &[Some(vec![contact])]),
        CurveFluxInstallVerdict::Cond2Blocked
    );
    assert_eq!(
        classify_curve_flux_install(true, &[Some(vec![interior])]),
        CurveFluxInstallVerdict::Cond3Blocked
    );
    assert_eq!(
        classify_curve_flux_install(true, &[Some(empty.clone())]),
        CurveFluxInstallVerdict::EmptySetSkipped
    );
    assert_eq!(
        classify_curve_flux_install(true, &[]),
        CurveFluxInstallVerdict::NoCandidates
    );

    let _ = install_curve_flux_task_verdict(0, true, &[Some(vec![contact])]);
    let _ = install_curve_flux_task_verdict(1, true, &[None]);
    let _ = install_curve_flux_task_verdict(2, false, &[Some(vec![contact])]);
    let _ = install_curve_flux_task_verdict(3, true, &[Some(vec![interior])]);
    let _ = install_curve_flux_task_verdict(4, true, &[Some(empty)]);
    let _ = install_curve_flux_task_verdict(5, true, &[]);

    let census = curve_flux_census();
    assert_eq!(census.installed, 1, "one leaf installed");
    assert_eq!(census.cond1_blocked, 1);
    assert_eq!(census.cond2_blocked, 1);
    assert_eq!(census.cond3_blocked, 1);
    assert_eq!(census.empty_set_skipped, 1);
    assert_eq!(census.no_candidates, 1);

    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (ii) the run-level fold carries the per-pair component census.
// ---------------------------------------------------------------------------

#[test]
fn component_census_folds_into_the_run_counters() {
    reset_curve_flux_door();

    let mut pair = PairProjectionCensus::default();
    pair.flux_components_closed = 2;
    pair.flux_components_edge_terminal = 3;
    pair.flux_components_interior_open = 5;
    pair.flux_panel_panel_fit = 7;
    pair.flux_panel_krawczyk_open = 11;
    pair.flux_panel_rank_deficient = 13;
    fold_curve_flux_component_census(&pair);

    let census = curve_flux_census();
    assert_eq!(census.components_closed, 2);
    assert_eq!(census.components_edge_terminal, 3);
    assert_eq!(census.components_interior_open, 5);
    assert_eq!(census.panels_panel_fit, 7);
    assert_eq!(census.panels_krawczyk_open, 11);
    assert_eq!(census.panels_rank_deficient, 13);
    assert_eq!(census.installed, 0, "the fold touches no verdict counter");

    // A second fold is additive (the ordered fold contract).
    let mut second = PairProjectionCensus::default();
    second.flux_components_closed = 1;
    second.flux_components_interior_open = 4;
    fold_curve_flux_component_census(&second);
    let census = curve_flux_census();
    assert_eq!(census.components_closed, 3);
    assert_eq!(census.components_interior_open, 9);

    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (iii) the diag emits on a refusal path.
// ---------------------------------------------------------------------------

#[test]
fn diag_emits_on_a_refusal_path() {
    let _guard = ENV_LOCK.lock().expect("env lock");
    // SAFETY: serialized by ENV_LOCK; the only env-using fixture in this file.
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    let (outcome, lines) = with_trace_capture(|| {
        reset_curve_flux_door();
        // An empty operand refuses before any pair work; the wrapper still
        // emits the diag on this refusal exit (the trap-13 class).
        certify_boolean_volume(&[], &[], &options(0.1))
    });
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    assert!(outcome.is_err(), "the empty operand refuses");
    assert!(
        lines
            .iter()
            .any(|line| line.contains("curve_flux_diag leaves_consulted=")),
        "the refusal path emits the curve_flux_diag: {lines:?}"
    );
}

// ---------------------------------------------------------------------------
// (v) the disarmed run is byte-identical.
// ---------------------------------------------------------------------------

#[test]
fn disarmed_run_is_byte_identical() {
    let run = || {
        reset_curve_flux_door();
        set_curve_flux_enabled(Some(false));
        let (a, b) = crossing_boxes();
        let certificate = certify_boolean_volume(&a, &b, &options(0.1)).expect("certifies");
        let census = curve_flux_census();
        reset_curve_flux_door();
        (certificate, census)
    };
    let (first, census_first) = run();
    let (second, census_second) = run();
    assert_eq!(certificate_bits(&first), certificate_bits(&second));
    assert_eq!(census_first, census_second);
    assert_eq!(
        census_first,
        bd_bridge::membership::CurveFluxCensus::default()
    );
    set_curve_flux_enabled(None);
}

// ---------------------------------------------------------------------------
// Fixture evidence: filed to `probe_out/flux_install_audit1/`.
// ---------------------------------------------------------------------------

#[test]
fn files_fixture_evidence() {
    let pair = CirclePair::model();
    let trace = real_trace_fixture(&pair);
    let component = certified_component_from_trace(&pair, &trace).expect("lifts");
    let facts = curve_flux_component_facts(&pair, &trace);

    let mut trace_dump = String::new();
    trace_dump.push_str("# LP-FLUX-INSTALL-AUDIT-1 Part B trimmed real-trace fixture\n");
    trace_dump.push_str(&format!(
        "# slab_width={REAL_TRACE_SLAB_WIDTH:.17e} closed={} nodes={}\n",
        component.closed,
        component.nodes.len()
    ));
    trace_dump.push_str("# node lambda u v u_box v_box\n");
    for node in &component.nodes {
        trace_dump.push_str(&format!(
            "{:.17e} {:.17e} {:.17e} {:.17e} {:.17e} {:.17e} {:.17e}\n",
            node.lambda,
            node.point[0],
            node.point[1],
            node.domain[0][0],
            node.domain[0][1],
            node.domain[1][0],
            node.domain[1][1],
        ));
    }

    let report = format!(
        "{{\n  \"packet\": \"LP-FLUX-INSTALL-AUDIT-1\",\n  \"fixture\": \"real_trace_open_slab_edge\",\n  \"closed\": {},\n  \"point_edge_terminal\": {},\n  \"box_reaches_edge\": {},\n  \"facts_edge_terminal\": {},\n  \"slab_width\": {:.17e}\n}}\n",
        component.closed,
        component.nodes.iter().any(|n| {
            let on = |c: f64| {
                c.abs() <= CURVE_FLUX_EDGE_TOLERANCE || (c - 1.0).abs() <= CURVE_FLUX_EDGE_TOLERANCE
            };
            on(n.point[0]) || on(n.point[1])
        }),
        component
            .nodes
            .iter()
            .any(|n| n.domain[0][0] <= CURVE_FLUX_EDGE_TOLERANCE),
        facts.map(|f| f.2).unwrap_or(false),
        REAL_TRACE_SLAB_WIDTH,
    );

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|parent| parent.join("probe_out").join("flux_install_audit1"));
    if let Some(directory) = root {
        let _ = std::fs::create_dir_all(&directory);
        let _ = std::fs::write(directory.join("real_trace_fixture.txt"), trace_dump);
        let _ = std::fs::write(directory.join("audit1_fixtures.json"), report);
    }
}
