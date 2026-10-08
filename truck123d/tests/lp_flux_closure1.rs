//! LP-FLUX-CLOSURE-1 required suite -- the closure certificate (P4), a
//! corollary of the landed section-12 branch-chaining.
//!
//! LP-AUDIT-LIFT-1 L6 found `TraceOutcome.closed` to be the margin-expanded
//! containment of a float Newton anchor in a certified reach box (`domain_margin`
//! 0.05) -- a heuristic, not a certificate -- and it flows verbatim into
//! `CertifiedComponent.closed`, which SOUNDNESS-1's closed-only eligibility
//! consumes as if certified. This packet adds the certificate as ADDITIVE
//! telemetry: `TraceOutcome::closure_certificate` / `CertifiedComponent::
//! closure_certificate` is `ClosedCertified` exactly when the heuristic `closed`
//! holds, the chain is unambiguous, and the final slab's certified box
//! `K(X_end)` meets the first slab's certified box `K(X_0)` outward-rounded
//! (`certified_boxes_meet`). The eligibility-facing `eligible_closed()` maps
//! `ClosedHeuristic` to `false`; the landed projection/census consumers keep the
//! heuristic meaning (a scheduling fact, not a certificate).
//!
//! Coverage (PACKET.md fixtures):
//! * (i)   a synthetic closed trace whose end/start boxes overlap => `ClosedCertified`;
//! * (ii)  a near-miss (boxes adjacent but disjoint after outward rounding)
//!   => `ClosedHeuristic` => the component refuses eligibility (`OpenBoundary`);
//! * (iii) the projection/census consumers unchanged (heuristic `closed` kept);
//! * (iv)  disarmed byte-identity;
//! * (v)   determinism.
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
use atlas::curve_flux::{CertifiedComponent, certified_component_from_trace};
use atlas::tangent_tube::{
    ClosureCertificate, ProjectionConfig, ProjectionPlane, Slab, TraceOutcome,
    certified_boxes_meet, project_trace,
};

use bd_bridge::membership::{
    BooleanVolumeCertificate, BooleanVolumeOptions, ComponentFootprint, CurveFluxCensus,
    CurveFluxIneligibility, PairFluxComponent, certify_boolean_volume, curve_flux_census,
    install_curve_flux_task, reset_curve_flux_door, set_curve_flux_enabled,
};
use python::binding::VolumeRow;

const PI: f64 = std::f64::consts::PI;
const GOLDEN: f64 = 0.024814214554489765163819678531_f64;

// ---------------------------------------------------------------------------
// The model problem (the LP-CURVEFLUX-1 circle pair), needed so the lift can
// recompute the cofactor gauge at each synthetic node midpoint.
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
// Synthetic certified slab chains. The certificate reads only the slab
// certified boxes, so the fixtures build minimal chains with controlled boxes.
// ---------------------------------------------------------------------------

fn box_radius(point: &Point4, rho: f64) -> Box4 {
    [
        [point[0] - rho, point[0] + rho],
        [point[1] - rho, point[1] + rho],
        [point[2] - rho, point[2] + rho],
        [point[3] - rho, point[3] + rho],
    ]
}

fn slab_at(point: Point4, rho: f64) -> Slab {
    let certified = box_radius(&point, rho);
    Slab {
        start: point,
        predictor: point,
        anchor: point,
        complement: [[0.0; 3]; 4],
        certified,
        reach: certified,
        radius: rho,
        r_minus: rho,
        r_plus: rho,
        r_selected_over_r_minus: 1.0,
        l0: 0.0,
        margin: 0.0,
        tangent: [0.0, 0.0, 0.0, 0.0],
    }
}

/// A synthetic closed trace through `points` with slab boxes of radius `rho`.
fn trace_of(points: &[Point4], rho: f64, closed: bool) -> TraceOutcome {
    let anchors: Vec<Point4> = points.to_vec();
    let slabs: Vec<Slab> = points.iter().map(|point| slab_at(*point, rho)).collect();
    TraceOutcome {
        anchors,
        slabs,
        closed,
        ambiguous: false,
        steps: points.len(),
        rank_floor_minimum: 1.0,
        r_selected_over_r_minus: 1.0,
        rejections: [0; 4],
        exit_face: None,
        exit_anchor: None,
        exit_tangent: None,
        exit_certified: false,
    }
}

/// A certified synthetic loop: the last slab's box overlaps the first slab's.
fn trace_closed_certified() -> TraceOutcome {
    let points = [
        [0.50, 0.50, 0.50, 0.50],
        [0.55, 0.50, 0.55, 0.50],
        [0.55, 0.55, 0.55, 0.55],
        [0.505, 0.50, 0.505, 0.50],
    ];
    trace_of(&points, 0.01, true)
}

/// A near-miss: the last slab's box is adjacent to but disjoint from the first
/// (a real gap survives outward rounding), so only the heuristic closure holds.
fn trace_closed_near_miss() -> TraceOutcome {
    let points = [
        [0.50, 0.50, 0.50, 0.50],
        [0.55, 0.50, 0.55, 0.50],
        [0.55, 0.55, 0.55, 0.55],
        [0.53, 0.50, 0.53, 0.50],
    ];
    trace_of(&points, 0.01, true)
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

fn eligibility_component(closed: bool) -> PairFluxComponent {
    PairFluxComponent {
        bracket: [0.0, 0.0],
        closed,
        edge_terminal: false,
        region_side: None,
        footprint: default_footprint(),
        orientation: 1.0,
        circulation: 1.0,
    }
}

// ---------------------------------------------------------------------------
// (i) a synthetic closed trace whose end/start boxes overlap => ClosedCertified.
// ---------------------------------------------------------------------------

#[test]
fn certified_closure_is_detected_and_eligible() {
    let pair = CirclePair::model();
    let trace = trace_closed_certified();
    assert!(trace.closed, "the synthetic walk declares closure");
    assert_eq!(
        trace.closure_certificate(),
        ClosureCertificate::ClosedCertified,
        "the end/start certified boxes meet: {:?}",
        trace.slabs
    );
    assert!(trace.eligible_closed());
    assert_eq!(trace.closure_certificate().code(), "closed_certified");

    let component = certified_component_from_trace(&pair, &trace).expect("lift");
    assert!(
        component.closed,
        "the landed heuristic projection of `closed` is preserved"
    );
    assert_eq!(
        component.closure_certificate(),
        ClosureCertificate::ClosedCertified
    );
    assert!(component.eligible_closed());

    // The eligibility boundary accepts the certified closure.
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let installed = install_curve_flux_task(
        0,
        true,
        &[Some(vec![eligibility_component(
            component.eligible_closed(),
        )])],
    )
    .expect("a certified closure is eligible");
    assert_eq!(installed, [0.0, 0.0]);
    assert_eq!(curve_flux_census().leaves_folded, 0);
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (ii) the near-miss near-miss => ClosedHeuristic => refuses eligibility.
// ---------------------------------------------------------------------------

#[test]
fn heuristic_closure_refuses_eligibility() {
    let pair = CirclePair::model();
    let trace = trace_closed_near_miss();
    assert!(
        trace.closed,
        "the near-miss still trips the heuristic margin"
    );
    assert_eq!(
        trace.closure_certificate(),
        ClosureCertificate::ClosedHeuristic,
        "the end/start boxes are disjoint after outward rounding: {:?}",
        trace.slabs
    );
    assert!(!trace.eligible_closed());

    let component = certified_component_from_trace(&pair, &trace).expect("lift");
    assert!(
        component.closed,
        "the landed `closed` field keeps the heuristic meaning"
    );
    assert_eq!(
        component.closure_certificate(),
        ClosureCertificate::ClosedHeuristic
    );
    assert!(!component.eligible_closed());

    // The L6 repro, now observable: the heuristic closure cannot close a trim
    // boundary, so the eligibility boundary refuses it typed.
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let refusal = install_curve_flux_task(
        0,
        true,
        &[Some(vec![eligibility_component(
            component.eligible_closed(),
        )])],
    )
    .expect_err("a heuristic-only closure cannot close a trim boundary");
    assert_eq!(refusal, CurveFluxIneligibility::OpenBoundary);
    assert_eq!(refusal.code(), "open_boundary");
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (iii) the projection/census consumers keep the heuristic meaning.
// ---------------------------------------------------------------------------

#[test]
fn projection_and_census_consumers_keep_the_heuristic() {
    let heuristic = trace_closed_near_miss();
    // `project_trace` reads the landed `closed` heuristic, NOT the certificate:
    // the fragment reports closed even though the closure is heuristic-only.
    let fragment = project_trace(
        &heuristic,
        ProjectionPlane::Uv,
        &ProjectionConfig::default(),
    );
    assert!(
        fragment.closed,
        "the projection keeps the heuristic `closed`"
    );
    assert_eq!(fragment.closed, heuristic.closed);
    assert!(!heuristic.eligible_closed());

    // The census consumer (`project_pair_tubes`) and the bd_bridge producer both
    // read `trace.closed`; the certificate is additive and never rewrites it.
    let tube = include_str!("../src/atlas/tangent_tube.rs");
    assert!(
        tube.contains("if trace.closed {"),
        "the tangent-tube census still counts the heuristic closed trace"
    );
    let bridge = include_str!("../src/bd_bridge.rs");
    assert!(
        bridge.contains("if trace.closed {"),
        "the bd_bridge census still counts the heuristic closed trace"
    );
}

// ---------------------------------------------------------------------------
// (iv) disarmed is byte-identical to the landed path.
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
// (v) determinism.
// ---------------------------------------------------------------------------

#[test]
fn closure_certificate_is_deterministic() {
    let first = trace_closed_certified();
    let second = trace_closed_certified();
    assert_eq!(first.closure_certificate(), second.closure_certificate());
    assert_eq!(first.eligible_closed(), second.eligible_closed());
    assert_eq!(format!("{first:?}"), format!("{second:?}"));

    let near_first = trace_closed_near_miss();
    let near_second = trace_closed_near_miss();
    assert_eq!(
        near_first.closure_certificate(),
        near_second.closure_certificate()
    );

    // The intersection predicate itself is symmetric and deterministic.
    let a = box_radius(&[0.5, 0.5, 0.5, 0.5], 0.01);
    let b = box_radius(&[0.53, 0.5, 0.53, 0.50], 0.01);
    let c = box_radius(&[0.45, 0.45, 0.45, 0.45], 0.08);
    assert_eq!(certified_boxes_meet(&a, &b), certified_boxes_meet(&b, &a));
    assert_eq!(certified_boxes_meet(&a, &c), certified_boxes_meet(&c, &a));
    assert!(!certified_boxes_meet(&a, &b));
    assert!(certified_boxes_meet(&a, &c));
}

// ---------------------------------------------------------------------------
// Fixture evidence: filed to `probe_out/flux_closure1/`.
// ---------------------------------------------------------------------------

#[test]
fn files_fixture_evidence() {
    let pair = CirclePair::model();
    let certified = trace_closed_certified();
    let near = trace_closed_near_miss();
    let certified_component = certified_component_from_trace(&pair, &certified).expect("lift");
    let near_component = certified_component_from_trace(&pair, &near).expect("lift");
    let report = format!(
        "{{\n  \"packet\": \"LP-FLUX-CLOSURE-1\",\n  \"certified\": \"{}\",\n  \"certified_eligible\": {},\n  \"near_miss\": \"{}\",\n  \"near_miss_eligible\": {},\n  \"certified_component\": \"{}\",\n  \"near_miss_component\": \"{}\",\n  \"floor\": \"{}\"\n}}\n",
        certified.closure_certificate().code(),
        certified.eligible_closed(),
        near.closure_certificate().code(),
        near.eligible_closed(),
        certified_component.closure_certificate().code(),
        near_component.closure_certificate().code(),
        ClosureCertificate::ClosedHeuristic.code(),
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|parent| parent.join("probe_out").join("flux_closure1"));
    if let Some(directory) = root {
        let _ = std::fs::create_dir_all(&directory);
        let _ = std::fs::write(directory.join("flux_closure1_fixtures.json"), report);
    }
}
