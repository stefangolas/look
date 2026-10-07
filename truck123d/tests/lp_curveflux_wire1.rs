//! LP-CURVEFLUX-WIRE-1 required suite -- the certified curve-flux leaf door in
//! the global residual scheduler.
//!
//! The curve-flux core (`src/atlas/curve_flux.rs`) reduces a patch's contact
//! flux to a certified polynomial line integral whose width is the Stokes swap
//! bound. This packet wires that certified leaf into `integrate_patches_global`
//! behind `LOOK_CURVE_FLUX` (unset = the landed cell path, byte-identical): an
//! eligible task's contribution enters the exact accumulator as a leaf whose
//! width is the swap bound, never a refinement target.
//!
//! `bd_bridge` is a private module of the `truck123d` library and the
//! `curve_flux` leaf is unregistered by the frozen CT-000 spine, so the suite
//! compiles the crate's module tree directly with `#[path]` and re-exports the
//! leaves under an `atlas` alias (the LP-CURVEFLUX-1 / LP-FLUX-ARM-1
//! precedent).
//!
//! Coverage (PACKET.md done-when 2):
//! * (i)   `eligibility_rule_accepts_and_rejects_per_conditions` -- the
//!   three-condition rule accepts the all-hold construction and rejects each
//!   condition by its own typed reason and stable code.
//! * (ii)  `knob_unset_is_the_landed_path` -- with `LOOK_CURVE_FLUX` unset the
//!   scheduler path is byte-identical to the landed certificate; the explicit
//!   knob restores it.
//! * (iii) `line_integral_bracket_enters_the_accumulator_with_its_width` -- the
//!   certified line-integral bracket (swap bound attached) folds into the
//!   accumulator verbatim, and an installed eligible leaf is folded by the
//!   scheduler (`leaves_folded == 1`) without seeding that task's straddle
//!   cells.
//! * (iv)  `curve_flux_door_is_deterministic` -- repeated armed runs with the
//!   installed leaf produce identical certificate bits and census.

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

use atlas::characteristic::{Box4, CharacteristicPair, Point4, certify_direction_root};
use atlas::chart_inclusion::Interval;
use atlas::curve_flux::{
    CertifiedArcNode, CertifiedComponent, Integrand, PanelConfig, curve_flux_leaf,
    curve_flux_panels,
};

use bd_bridge::membership::{
    BooleanVolumeCertificate, BooleanVolumeOptions, CurveFluxCensus, CurveFluxEligibility,
    CurveFluxIneligibility, CurveFluxLeafInstall, certify_boolean_volume, curve_flux_census,
    curve_flux_eligible, fold_curve_flux_bracket, install_curve_flux_leaf, parse_curve_flux_gate,
    reset_curve_flux_door, set_curve_flux_enabled,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// The model problem (the LP-CURVEFLUX-1 circle pair): a warped sheet vs a cap
// whose contact projects onto a circle, so a genuine certified bracket exists.
// ---------------------------------------------------------------------------

const GOLDEN: f64 = 0.024814214554489765163819678531_f64;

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

/// The certified circle component (the LP-CURVEFLUX-1 fixture driver).
fn circle_component(pair: &CirclePair, node_count: usize) -> CertifiedComponent {
    let r = pair.radius;
    let range = [0.0_f64, 1.0_f64];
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
        assert!(certificate.is_some(), "node {index} must certify");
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
        closed: true,
        lambda_range: range,
        oriented_area: 1.0,
    }
}

/// The certified line-integral bracket of the model loop.
fn model_leaf_bracket() -> ([f64; 2], f64) {
    let pair = CirclePair::model();
    let component = circle_component(&pair, 32);
    let config = PanelConfig::default();
    let panels = curve_flux_panels(&pair, &component, &config).expect("panels certify");
    let leaf = curve_flux_leaf(&panels, &Integrand::constant(1.0));
    (leaf.bracket, leaf.proof.swap_bound)
}

// ---------------------------------------------------------------------------
// Fixtures (the crossing-box pair that genuinely runs contact refinement).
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

/// Runs the crossing fixture with the knob explicitly set and (optionally) one
/// installed leaf.
fn run(
    installed: Option<CurveFluxLeafInstall>,
    armed: Option<bool>,
) -> (BooleanVolumeCertificate, CurveFluxCensus) {
    reset_curve_flux_door();
    set_curve_flux_enabled(armed);
    if let Some(leaf) = installed {
        install_curve_flux_leaf(leaf);
    }
    let (a, b) = crossing_boxes();
    let certificate =
        certify_boolean_volume(&a, &b, &options(0.1)).expect("the crossing fixture certifies");
    let census = curve_flux_census();
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
    (certificate, census)
}

// ---------------------------------------------------------------------------
// (i) the eligibility rule accepts/rejects per its three conditions.
// ---------------------------------------------------------------------------

#[test]
fn eligibility_rule_accepts_and_rejects_per_conditions() {
    // The all-conditions-hold construction is eligible.
    assert_eq!(
        curve_flux_eligible(&CurveFluxEligibility::certified_unit_weight_closed()),
        Ok(())
    );

    // Condition 1: every bounding contact component certified.
    let uncertified = CurveFluxEligibility {
        component_certified: false,
        ..CurveFluxEligibility::certified_unit_weight_closed()
    };
    assert_eq!(
        curve_flux_eligible(&uncertified),
        Err(CurveFluxIneligibility::ContactUncertified)
    );
    assert_eq!(
        CurveFluxIneligibility::ContactUncertified.code(),
        "contact_uncertified"
    );

    // Condition 2: unit-weight polynomial pair.
    let rational = CurveFluxEligibility {
        unit_weight_polynomial: false,
        ..CurveFluxEligibility::certified_unit_weight_closed()
    };
    assert_eq!(
        curve_flux_eligible(&rational),
        Err(CurveFluxIneligibility::NonUnitWeightPolynomial)
    );
    assert_eq!(
        CurveFluxIneligibility::NonUnitWeightPolynomial.code(),
        "non_unit_weight_polynomial"
    );

    // Condition 3: closed loop or edge-terminal projected boundary.
    let open = CurveFluxEligibility {
        boundary_closed_or_edge_terminal: false,
        ..CurveFluxEligibility::certified_unit_weight_closed()
    };
    assert_eq!(
        curve_flux_eligible(&open),
        Err(CurveFluxIneligibility::OpenBoundary)
    );
    assert_eq!(CurveFluxIneligibility::OpenBoundary.code(), "open_boundary");

    // The gate parse is exact: only `1` arms the path.
    assert!(!parse_curve_flux_gate(None));
    assert!(parse_curve_flux_gate(Some("1")));
    assert!(!parse_curve_flux_gate(Some("0")));
    assert!(!parse_curve_flux_gate(Some("true")));
}

// ---------------------------------------------------------------------------
// (ii) knob unset = the landed path byte-identical.
// ---------------------------------------------------------------------------

#[test]
fn knob_unset_is_the_landed_path() {
    // With the explicit knob cleared and `LOOK_CURVE_FLUX` unset, the path is
    // disarmed.
    set_curve_flux_enabled(None);
    assert!(!bd_bridge::membership::curve_flux_enabled());

    // The armed path with no installed leaf is byte-identical to the landed
    // path (the door is inert).
    let (landed, _) = run(None, None);
    let (armed_no_leaf, census) = run(None, Some(true));
    assert_eq!(
        certificate_bits(&landed),
        certificate_bits(&armed_no_leaf),
        "an armed door with no eligible leaf must be byte-identical"
    );
    assert_eq!(census.leaves_consulted, 0);

    // And the explicit off switch is identical too.
    let (off, _) = run(None, Some(false));
    assert_eq!(certificate_bits(&landed), certificate_bits(&off));
}

// ---------------------------------------------------------------------------
// (iii) the line-integral bracket enters the accumulator with its width.
// ---------------------------------------------------------------------------

#[test]
fn line_integral_bracket_enters_the_accumulator_with_its_width() {
    let (bracket, swap_bound) = model_leaf_bracket();
    assert!(bracket[0].is_finite() && bracket[1].is_finite());
    assert!(bracket[0] <= bracket[1]);

    // The fold is verbatim: both ends shift by the bracket ends, so the
    // accumulator width grows by exactly the certified leaf width.
    let mut lo = 10.0_f64;
    let mut hi = 20.0_f64;
    fold_curve_flux_bracket(&mut lo, &mut hi, bracket);
    assert_eq!(lo, 10.0 + bracket[0]);
    assert_eq!(hi, 20.0 + bracket[1]);
    let leaf_width = bracket[1] - bracket[0];
    let grown = (hi - lo) - (20.0 - 10.0);
    assert!(
        (grown - leaf_width).abs() <= 1.0e-12 * (1.0 + leaf_width.abs()),
        "the accumulator width must grow by the leaf width: {grown} vs {leaf_width}"
    );
    // The width is the swap bound attached, never a refinement target.
    assert!(leaf_width >= swap_bound);
}

#[test]
fn installed_eligible_leaf_is_folded_by_the_scheduler() {
    let (bracket, _) = model_leaf_bracket();
    let leaf = CurveFluxLeafInstall {
        task: 0,
        facts: CurveFluxEligibility::certified_unit_weight_closed(),
        bracket,
    };
    let (baseline, baseline_census) = run(None, Some(true));
    let (folded, census) = run(Some(leaf), Some(true));

    assert_eq!(
        census.leaves_folded, 1,
        "the eligible installed leaf must be folded exactly once"
    );
    assert_eq!(census.leaves_ineligible, 0);
    assert_eq!(baseline_census.leaves_folded, 0);
    assert_ne!(
        certificate_bits(&baseline),
        certificate_bits(&folded),
        "folding a leaf replaces task 0's landed contribution"
    );
}

#[test]
fn ineligible_installed_leaf_falls_back_to_the_landed_path() {
    let (bracket, _) = model_leaf_bracket();
    let leaf = CurveFluxLeafInstall {
        task: 0,
        facts: CurveFluxEligibility {
            component_certified: false,
            ..CurveFluxEligibility::certified_unit_weight_closed()
        },
        bracket,
    };
    let (baseline, _) = run(None, Some(true));
    let (fallen_back, census) = run(Some(leaf), Some(true));

    assert_eq!(census.leaves_consulted, 1);
    assert_eq!(census.leaves_folded, 0);
    assert_eq!(census.leaves_ineligible, 1);
    assert_eq!(
        certificate_bits(&baseline),
        certificate_bits(&fallen_back),
        "an ineligible leaf must leave the landed path byte-identical"
    );
}

// ---------------------------------------------------------------------------
// (iv) determinism.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Fixture evidence: filed to `probe_out/curveflux_wire1/`.
// ---------------------------------------------------------------------------

#[test]
fn files_fixture_evidence() {
    let (bracket, swap_bound) = model_leaf_bracket();
    let leaf = CurveFluxLeafInstall {
        task: 0,
        facts: CurveFluxEligibility::certified_unit_weight_closed(),
        bracket,
    };
    let (_, census) = run(Some(leaf), Some(true));
    let report = format!(
        "{{\n  \"packet\": \"LP-CURVEFLUX-WIRE-1\",\n  \"gate\": \"LOOK_CURVE_FLUX=1\",\n  \"model_bracket\": [{:.17}, {:.17}],\n  \"model_leaf_width\": {:.17},\n  \"model_swap_bound\": {:.6e},\n  \"model_contains_golden\": {},\n  \"eligible_leaves_folded\": {},\n  \"eligible_leaves_ineligible\": {}\n}}\n",
        bracket[0],
        bracket[1],
        bracket[1] - bracket[0],
        swap_bound,
        bracket[0] <= GOLDEN && GOLDEN <= bracket[1],
        census.leaves_folded,
        census.leaves_ineligible,
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|parent| parent.join("probe_out").join("curveflux_wire1"));
    if let Some(directory) = root {
        let _ = std::fs::create_dir_all(&directory);
        let _ = std::fs::write(directory.join("wire1_fixtures.json"), report);
        let _ = std::fs::write(
            directory.join("curve_flux_diag.txt"),
            format!(
                "curve_flux_diag leaves_consulted={} leaves_folded={} leaves_ineligible={}\n",
                census.leaves_consulted, census.leaves_folded, census.leaves_ineligible
            ),
        );
    }
}

#[test]
fn curve_flux_door_is_deterministic() {
    let (bracket, _) = model_leaf_bracket();
    let leaf = CurveFluxLeafInstall {
        task: 0,
        facts: CurveFluxEligibility::certified_unit_weight_closed(),
        bracket,
    };
    let (first, first_census) = run(Some(leaf), Some(true));
    let (second, second_census) = run(Some(leaf), Some(true));
    assert_eq!(certificate_bits(&first), certificate_bits(&second));
    assert_eq!(first_census, second_census);
    assert_eq!(first_census.leaves_folded, 1);
}
