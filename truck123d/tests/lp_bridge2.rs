//! LP-SEPARATED-RECORDS-1 required suite -- certified no-contact records.
//!
//! LP-ELIGIBILITY-BRIDGE-1 landed the eligibility producer, but its condition 1
//! required every candidate pair to carry `Some(record)`. Certified-separated
//! pairs (hull-excluded / SSI-disjoint / sign-closed / LP-SEED-CLOSE-1
//! curve-free) emitted NO record, so any task with at least one separated
//! candidate was blocked and the producer installed zero leaves on real
//! geometry. This packet makes every certified no-contact outcome carry an
//! EMPTY component list (`no_contact_flux_record`) and makes
//! `install_curve_flux_task` refuse to install a leaf for a task whose
//! concatenated component set is empty (the soundness trap: a zero trim bracket
//! would silently zero the patch's contribution).
//!
//! The producer body itself is `#[cfg(not(test))]`; this suite exercises the
//! install rule and the scheduler door directly (the LP-ELIGIBILITY-BRIDGE-1 /
//! LP-CURVEFLUX-WIRE-1 harness precedent), compiling the crate's module tree
//! with `#[path]`.
//!
//! Coverage (PACKET.md fixtures):
//! * (i)   one separated candidate (parametrized over all four certificate
//!   kinds) plus one contact candidate: the leaf installs with exactly the
//!   contact bracket and folds once;
//! * (ii)  all candidates separated: no leaf installs and the scheduler takes
//!   the landed clear path;
//! * (iii) a refused candidate still blocks (no install);
//! * (iv)  two armed passes are bit-identical;
//! * (v)   the lp_bridge1 suite is unchanged (run separately).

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
use atlas::curve_flux::{certified_component_from_trace, curve_flux_component_facts};
use atlas::tangent_tube::{Slab, TraceOutcome};

use bd_bridge::membership::{
    BooleanVolumeCertificate, BooleanVolumeOptions, ComponentFootprint, CurveFluxCensus,
    CurveFluxIneligibility, PairFluxComponent, certify_boolean_volume, curve_flux_census,
    install_curve_flux_task, no_contact_flux_record, reset_curve_flux_door, set_curve_flux_enabled,
};
use python::binding::VolumeRow;

const PI: f64 = std::f64::consts::PI;
const GOLDEN: f64 = 0.024814214554489765163819678531_f64;

// ---------------------------------------------------------------------------
// The model problem (the LP-CURVEFLUX-1 / LP-ELIGIBILITY-BRIDGE-1 circle pair).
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
// The four certified no-contact outcomes (the producer sites, named).
// ---------------------------------------------------------------------------

/// LP-SEPARATED-RECORDS-1: the four (and only four) certificates whose producer
/// site emits `no_contact_flux_record`. The install rule observes only the
/// resulting empty component list, so all four are indistinguishable here; the
/// parametrization documents that every one of them must stop blocking.
#[derive(Clone, Copy, Debug)]
enum NoContactCertificate {
    /// `pair_projection_census_body`: the `hull_separated` gate exit.
    HullSeparated,
    /// `pair_projection_census_body`: the SSI `Disjoint` verdict, empty leaves.
    SsiDisjoint,
    /// `pair_projection_census_body`: the `seed_sign_pairs_closed` early exit.
    SignClosed,
    /// `pair_projection_census_body`: the LP-SEED-CLOSE-1 `seed_curve_free`
    /// close (both the `Ok` certified-empty route and the `Err` `NoContactCurve`
    /// route).
    CurveFree,
}

const NO_CONTACT_CERTIFICATES: [NoContactCertificate; 4] = [
    NoContactCertificate::HullSeparated,
    NoContactCertificate::SsiDisjoint,
    NoContactCertificate::SignClosed,
    NoContactCertificate::CurveFree,
];

/// The candidate slice entry of one certified no-contact pair: the producer's
/// `no_contact_flux_record` empty component list.
fn separated_candidate(certificate: NoContactCertificate) -> Option<Vec<PairFluxComponent>> {
    let _ = certificate;
    no_contact_flux_record(0, 1).components
}

fn model_contact() -> ([f64; 2], bool, bool, f64, f64) {
    let pair = CirclePair::model();
    let trace = trace_circle(&pair, 48, true);
    curve_flux_component_facts(&pair, &trace).expect("the model component facts certify")
}

// ---------------------------------------------------------------------------
// (i) one separated candidate + one contact candidate installs the contact.
// ---------------------------------------------------------------------------

#[test]
fn separated_candidate_does_not_block_a_contact_task() {
    let facts = model_contact();
    assert!(facts.1, "the model contact loop is closed");
    let contact = component_of(facts);

    // The no-contact record really is an empty component list.
    assert_eq!(
        no_contact_flux_record(3, 4).components,
        Some(Vec::new()),
        "a certified no-contact record carries no components"
    );

    for certificate in NO_CONTACT_CERTIFICATES {
        reset_curve_flux_door();
        set_curve_flux_enabled(Some(true));
        let candidates = [separated_candidate(certificate), Some(vec![contact])];
        let bracket =
            install_curve_flux_task(0, true, &candidates).expect("the task stays eligible");
        assert_eq!(
            bracket, facts.0,
            "{certificate:?}: the separated candidate contributes no bracket"
        );

        let (_, census) = run_crossing();
        assert_eq!(
            census.leaves_folded, 1,
            "{certificate:?}: the contact leaf folds exactly once"
        );
        assert_eq!(census.leaves_ineligible, 0);
    }

    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (ii) all candidates separated: no leaf, the landed clear path.
// ---------------------------------------------------------------------------

#[test]
fn all_separated_task_installs_no_leaf_and_takes_the_landed_path() {
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(false));
    let (landed, _) = run_crossing();

    for certificate in NO_CONTACT_CERTIFICATES {
        reset_curve_flux_door();
        set_curve_flux_enabled(Some(true));
        let candidates = [
            separated_candidate(certificate),
            separated_candidate(certificate),
        ];
        // Eligible (all candidates certified), but the EMPTY concatenated
        // component set must NOT install a zero-bracket leaf.
        let bracket =
            install_curve_flux_task(0, true, &candidates).expect("the task stays eligible");
        assert_eq!(bracket, [0.0, 0.0]);

        let (armed, census) = run_crossing();
        assert_eq!(
            census.leaves_consulted, 0,
            "{certificate:?}: no leaf is installed to consult"
        );
        assert_eq!(census.leaves_folded, 0);
        assert_eq!(
            certificate_bits(&landed),
            certificate_bits(&armed),
            "{certificate:?}: an all-separated task takes the landed clear path"
        );
    }

    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (iii) a refused candidate still blocks.
// ---------------------------------------------------------------------------

#[test]
fn refused_candidate_still_blocks() {
    let contact = component_of(model_contact());

    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let lone = install_curve_flux_task(0, true, &[None]).expect_err("a refusal is uncertified");
    assert_eq!(lone, CurveFluxIneligibility::ContactUncertified);

    let mixed = install_curve_flux_task(0, true, &[Some(vec![contact]), None])
        .expect_err("a refusal blocks the whole task");
    assert_eq!(mixed, CurveFluxIneligibility::ContactUncertified);
    assert_eq!(mixed.code(), "contact_uncertified");

    let (_, census) = run_crossing();
    assert_eq!(census.leaves_consulted, 0, "no leaf installs on a refusal");
    assert_eq!(census.leaves_folded, 0);

    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (iv) determinism.
// ---------------------------------------------------------------------------

#[test]
fn separated_records_are_deterministic() {
    let facts = model_contact();
    let contact = component_of(facts);

    let mixed_pass = || {
        reset_curve_flux_door();
        set_curve_flux_enabled(Some(true));
        let candidates = [
            separated_candidate(NoContactCertificate::CurveFree),
            Some(vec![contact]),
        ];
        install_curve_flux_task(0, true, &candidates).expect("eligible")
    };
    let first = mixed_pass();
    let second = mixed_pass();
    assert_eq!(first, second, "the bracket sum is bit-identical");
    set_curve_flux_enabled(None);
    reset_curve_flux_door();

    // The full armed crossing certificate is bit-identical across passes too.
    let armed_first = {
        reset_curve_flux_door();
        set_curve_flux_enabled(Some(true));
        let candidates = [
            separated_candidate(NoContactCertificate::HullSeparated),
            Some(vec![contact]),
        ];
        install_curve_flux_task(0, true, &candidates).expect("eligible");
        run_crossing()
    };
    let armed_second = {
        reset_curve_flux_door();
        set_curve_flux_enabled(Some(true));
        let candidates = [
            separated_candidate(NoContactCertificate::HullSeparated),
            Some(vec![contact]),
        ];
        install_curve_flux_task(0, true, &candidates).expect("eligible");
        run_crossing()
    };
    assert_eq!(
        certificate_bits(&armed_first.0),
        certificate_bits(&armed_second.0)
    );
    assert_eq!(armed_first.1, armed_second.1);
    assert_eq!(armed_first.1.leaves_folded, 1);
}

// ---------------------------------------------------------------------------
// Fixture evidence: filed to `probe_out/bridge2/`.
// ---------------------------------------------------------------------------

#[test]
fn files_fixture_evidence() {
    let facts = model_contact();
    let contact = component_of(facts);

    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let mixed = [
        separated_candidate(NoContactCertificate::CurveFree),
        Some(vec![contact]),
    ];
    let mixed_bracket = install_curve_flux_task(0, true, &mixed).expect("eligible");
    let (_, mixed_census) = run_crossing();

    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let separated = [
        separated_candidate(NoContactCertificate::SsiDisjoint),
        separated_candidate(NoContactCertificate::SsiDisjoint),
    ];
    let separated_bracket = install_curve_flux_task(0, true, &separated).expect("eligible");
    let (_, separated_census) = run_crossing();

    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let refused = install_curve_flux_task(0, true, &[None]);
    let refused_code = refused.err().map(|reason| reason.code());
    let (_, refused_census) = run_crossing();
    set_curve_flux_enabled(None);
    reset_curve_flux_door();

    let report = format!(
        "{{\n  \"packet\": \"LP-SEPARATED-RECORDS-1\",\n  \"contact_bracket\": [{:.17}, {:.17}],\n  \"mixed_bracket\": [{:.17}, {:.17}],\n  \"mixed_leaves_folded\": {},\n  \"all_separated_bracket\": [{:.17}, {:.17}],\n  \"all_separated_leaves_consulted\": {},\n  \"refused_outcome\": {:?},\n  \"refused_leaves_consulted\": {}\n}}\n",
        facts.0[0],
        facts.0[1],
        mixed_bracket[0],
        mixed_bracket[1],
        mixed_census.leaves_folded,
        separated_bracket[0],
        separated_bracket[1],
        separated_census.leaves_consulted,
        refused_code,
        refused_census.leaves_consulted,
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|parent| parent.join("probe_out").join("bridge2"));
    if let Some(directory) = root {
        let _ = std::fs::create_dir_all(&directory);
        let _ = std::fs::write(directory.join("bridge2_fixtures.json"), report);
    }
}
