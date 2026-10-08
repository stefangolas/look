//! LP-FLUX-WIRE-2 required suite -- wire the deferred core into the producer.
//!
//! The producer path is `#[cfg(not(test))]`, so the end-to-end
//! producer-vs-straddle verification is the orchestrator's armed census read.
//! This suite pins the HELPER-LEVEL contract the producer is built from:
//!
//! * (i)   O1 identity: the constructed density integrand's Green bracket equals
//!         the direct (straddle) integral of the same constructed task;
//! * (ii)  an edge-terminal component with a certifiable region side installs,
//!         with the `u = 1` edge term present (the K2 reproduction, positive);
//! * (iii) a region-probe failure refuses typed and counted;
//! * (iv)  the covered-once overlap predicate refuses;
//! * (v)   the re-expanded condition 3 (closed OR probe-certified edge-terminal);
//! * (vi)  disarmed byte-identity;
//! * (vii) determinism.
//!
//! The CT-000 spine declares `curve_flux`, but the module-tree harness mirrors
//! the LP-FLUX-TRIM-1 precedent and compiles the crate's modules directly.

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

use atlas::curve_flux::{
    CurvePanel, Integrand, Monomial, TubeCert, curve_flux_integral, edge_term_integral,
};

use bd_bridge::membership::{
    BooleanVolumeCertificate, BooleanVolumeOptions, ComponentFootprint, CurveFluxIneligibility,
    PairFluxComponent, certify_boolean_volume, curve_flux_census, density_integrand_from_net,
    install_curve_flux_task, install_curve_flux_task_overlap, region_side_probe,
    reset_curve_flux_door, set_curve_flux_enabled,
};
use python::binding::VolumeRow;

const PI: f64 = std::f64::consts::PI;

// ---------------------------------------------------------------------------
// Direct constructions.
// ---------------------------------------------------------------------------

fn footprint(uv: [f64; 4], lambda: [f64; 2]) -> ComponentFootprint {
    ComponentFootprint {
        uv_box: uv,
        lambda_range: lambda,
    }
}

fn default_footprint() -> ComponentFootprint {
    footprint([0.0, 1.0, 0.0, 1.0], [0.0, 1.0])
}

/// The horizontal contact `v = const`, `u` from `0` to `1`.
fn horizontal_panel(v: f64) -> CurvePanel {
    CurvePanel {
        coeffs: vec![[0.0, v], [1.0, 0.0]],
        lambda_range: [0.0, 1.0],
        tube: TubeCert {
            radius: 0.0,
            residual_bound: 0.0,
            sign_definite: true,
        },
    }
}

/// The four CCW linear panels of the unit square.
fn unit_square_panels() -> Vec<CurvePanel> {
    let linear = |a: [f64; 2], b: [f64; 2]| CurvePanel {
        coeffs: vec![a, [b[0] - a[0], b[1] - a[1]]],
        lambda_range: [0.0, 1.0],
        tube: TubeCert {
            radius: 0.0,
            residual_bound: 0.0,
            sign_definite: true,
        },
    };
    vec![
        linear([0.0, 0.0], [1.0, 0.0]),
        linear([1.0, 0.0], [1.0, 1.0]),
        linear([1.0, 1.0], [0.0, 1.0]),
        linear([0.0, 1.0], [0.0, 0.0]),
    ]
}

fn closed_component(bracket: [f64; 2]) -> PairFluxComponent {
    PairFluxComponent {
        bracket,
        closed: true,
        edge_terminal: false,
        region_side: None,
        footprint: default_footprint(),
        orientation: 1.0,
        circulation: 1.0,
    }
}

// ---------------------------------------------------------------------------
// (i) O1 identity: the constructed density's Green bracket equals the direct
//     (straddle) integral of the same constructed task.
// ---------------------------------------------------------------------------

#[test]
fn density_integrand_bracket_equals_the_straddle_integral() {
    // P(u, v) = (1, v, u): P_u = (0, 0, 1), P_v = (0, 1, 0),
    // P_u x P_v = (-1, 0, 0), so g_P = (1/3) P . (P_u x P_v) = -1/3 exactly.
    // The control net is the bilinear grid, row-major [c00, c01, c10, c11].
    let data = vec![
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
    ];
    let terms = density_integrand_from_net(2, 2, &data).expect("a well-formed net");
    // The direct (straddle) integral over the unit square:
    // sum c / ((a+1)(b+1)) = -1/3.
    let direct: f64 = terms
        .iter()
        .map(|m| m.coeff / ((m.u_pow as f64 + 1.0) * (m.v_pow as f64 + 1.0)))
        .sum();
    assert!(
        (direct + 1.0 / 3.0).abs() < 1.0e-12,
        "the constructed density integrates to -1/3, got {direct}"
    );

    // The Green path (the producer's integrand) over the unit square.
    let g = Integrand {
        terms: terms
            .iter()
            .map(|m| Monomial {
                u_pow: m.u_pow,
                v_pow: m.v_pow,
                coeff: m.coeff,
            })
            .collect(),
    };
    let panels = unit_square_panels();
    let (bracket, proof) = curve_flux_integral(&panels, &g);
    assert!(
        bracket[0] <= direct && direct <= bracket[1],
        "the Green bracket {bracket:?} contains the straddle integral {direct}"
    );
    assert!(
        bracket[1] - bracket[0] < 1.0e-9,
        "a zero-radius tube gives a tight bracket"
    );

    // The producer's install path folds that same bracket verbatim.
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let circulation = if proof.orientation == 0.0 {
        1.0
    } else {
        proof.orientation
    };
    let component = PairFluxComponent {
        bracket,
        closed: true,
        edge_terminal: false,
        region_side: None,
        footprint: default_footprint(),
        orientation: circulation,
        circulation,
    };
    let installed =
        install_curve_flux_task(0, true, &[Some(vec![component])]).expect("the task installs");
    assert_eq!(
        installed, bracket,
        "the installed bracket is the Green bracket"
    );
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (ii) the K2 reproduction, now positive: an edge-terminal component with a
//      certifiable region side installs, with the u = 1 edge term present.
// ---------------------------------------------------------------------------

#[test]
fn edge_terminal_with_region_side_folds_the_u1_edge_term() {
    // Omega = [0, 1] x [0, 1/2]; the contact is the horizontal top edge
    // v = 1/2. The contact alone misses the 1/2 area; the u = 1 edge term
    // carries it. The region side is the probe's certificate.
    let g = Integrand::constant(1.0);
    let panels = vec![horizontal_panel(0.5)];
    let (contact, _) = curve_flux_integral(&panels, &g);
    let edge = edge_term_integral(&g, [0.0, 0.5], 1.0);
    let bracket = [contact[0] + edge[0], contact[1] + edge[1]];
    assert!(
        bracket[0] <= 0.5 && 0.5 <= bracket[1],
        "the u = 1 edge term completes the half square"
    );

    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let component = PairFluxComponent {
        bracket,
        closed: false,
        edge_terminal: true,
        region_side: Some(true),
        footprint: footprint([0.0, 1.0, 0.0, 0.5], [0.0, 1.0]),
        orientation: 1.0,
        circulation: 1.0,
    };
    let installed = install_curve_flux_task(0, true, &[Some(vec![component])])
        .expect("a probe-certified edge-terminal component installs");
    assert_eq!(installed, bracket);
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (iii) the region-choice probe: a simple CCW arc certifies; an uncertified
//       probe refuses typed and counted.
// ---------------------------------------------------------------------------

#[test]
fn region_probe_certifies_a_simple_arc() {
    let ccw = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
    assert_eq!(
        region_side_probe(&ccw, 1.0),
        Some(true),
        "the orientation-signed probe lands inside the CCW walk"
    );
    // The reversed orientation offsets to the outside of the unit square, so
    // the probe does not certify.
    assert_eq!(region_side_probe(&ccw, -1.0), None);
    // A degenerate polyline cannot certify a region.
    assert_eq!(region_side_probe(&[[0.0, 0.0]], 1.0), None);
}

#[test]
fn region_probe_failure_refuses_typed_and_counted() {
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
        .expect_err("a probe failure is not certified-closed");
    assert_eq!(refusal, CurveFluxIneligibility::OpenBoundary);
    assert_eq!(refusal.code(), "open_boundary");
    assert_eq!(curve_flux_census().tasks_refused_open_boundary, 1);
    assert_eq!(curve_flux_census().leaves_folded, 0);
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (iv) covered-once: overlapping footprints refuse, disjoint pass.
// ---------------------------------------------------------------------------

#[test]
fn overlap_refuses_and_disjoint_passes() {
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let candidates = vec![
        Some(vec![closed_component([1.0, 1.0])]),
        Some(vec![closed_component([2.0, 2.0])]),
    ];
    let overlapping = vec![
        Some(vec![footprint([0.0, 0.5, 0.0, 0.5], [0.0, 1.0])]),
        Some(vec![footprint([0.4, 1.0, 0.4, 1.0], [0.0, 1.0])]),
    ];
    let refusal = install_curve_flux_task_overlap(0, true, &candidates, &overlapping)
        .expect_err("overlapping footprints refuse");
    assert_eq!(refusal, CurveFluxIneligibility::OverlappingComponents);
    assert_eq!(refusal.code(), "overlapping_components");
    assert_eq!(curve_flux_census().tasks_refused_overlapping, 1);

    reset_curve_flux_door();
    let disjoint = vec![
        Some(vec![footprint([0.0, 0.4, 0.0, 0.4], [0.0, 1.0])]),
        Some(vec![footprint([0.6, 1.0, 0.6, 1.0], [0.0, 1.0])]),
    ];
    let bracket = install_curve_flux_task_overlap(0, true, &candidates, &disjoint)
        .expect("disjoint footprints pass");
    assert_eq!(bracket, [3.0, 3.0]);
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (v) the re-expanded condition 3 and the new fields.
// ---------------------------------------------------------------------------

#[test]
fn condition3_is_closed_or_probe_certified_edge_terminal() {
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    // Closed: eligible, region_side irrelevant.
    let closed = closed_component([0.5, 0.5]);
    assert_eq!(
        install_curve_flux_task(0, true, &[Some(vec![closed])]).expect("closed installs"),
        [0.5, 0.5]
    );
    // Edge-terminal + region side: eligible.
    let edge = PairFluxComponent {
        closed: false,
        edge_terminal: true,
        region_side: Some(true),
        ..closed_component([0.25, 0.25])
    };
    assert_eq!(
        install_curve_flux_task(1, true, &[Some(vec![edge])]).expect("probe-certified installs"),
        [0.25, 0.25]
    );
    // Edge-terminal + no region side: refused.
    let uncertified = PairFluxComponent {
        closed: false,
        edge_terminal: true,
        region_side: None,
        ..closed_component([0.25, 0.25])
    };
    assert_eq!(
        install_curve_flux_task(2, true, &[Some(vec![uncertified])]).expect_err("probe failure"),
        CurveFluxIneligibility::OpenBoundary
    );
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (vii) determinism of the overlap install entry.
// ---------------------------------------------------------------------------

#[test]
fn overlap_install_is_deterministic() {
    let candidates = vec![Some(vec![closed_component([1.0, 1.0])])];
    let footprints = vec![Some(vec![default_footprint()])];
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(true));
    let a = install_curve_flux_task_overlap(0, true, &candidates, &footprints).expect("a");
    reset_curve_flux_door();
    let b = install_curve_flux_task_overlap(0, true, &candidates, &footprints).expect("b");
    assert_eq!(a, b);
    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (vi) disarmed byte-identity (the crossing-box consumer).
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

#[test]
fn disarmed_is_byte_identical_to_the_landed_path() {
    let (a, b) = crossing_boxes();
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(false));
    let off = certify_boolean_volume(&a, &b, &options(0.1)).expect("certifies");
    let census_off = curve_flux_census();
    assert_eq!(census_off.leaves_consulted, 0);

    reset_curve_flux_door();
    set_curve_flux_enabled(None);
    let none = certify_boolean_volume(&a, &b, &options(0.1)).expect("certifies");
    let census_none = curve_flux_census();
    assert_eq!(certificate_bits(&off), certificate_bits(&none));
    assert_eq!(census_none.leaves_consulted, 0);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// Fixture evidence: filed to `probe_out/flux_wire2/`.
// ---------------------------------------------------------------------------

#[test]
fn files_fixture_evidence() {
    let data = vec![
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
    ];
    let terms = density_integrand_from_net(2, 2, &data).expect("net");
    let direct: f64 = terms
        .iter()
        .map(|m| m.coeff / ((m.u_pow as f64 + 1.0) * (m.v_pow as f64 + 1.0)))
        .sum();
    let g = Integrand {
        terms: terms
            .iter()
            .map(|m| Monomial {
                u_pow: m.u_pow,
                v_pow: m.v_pow,
                coeff: m.coeff,
            })
            .collect(),
    };
    let (bracket, _) = curve_flux_integral(&unit_square_panels(), &g);
    let report = format!(
        "{{\n  \"packet\": \"LP-FLUX-WIRE-2\",\n  \"density_direct_integral\": {direct:.17},\n  \"green_bracket\": [{:.17}, {:.17}],\n  \"bracket_contains_direct\": {},\n  \"region_probe_ccw\": {}\n}}\n",
        bracket[0],
        bracket[1],
        bracket[0] <= direct && direct <= bracket[1],
        format!(
            "{:?}",
            region_side_probe(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]], 1.0)
        ),
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|parent| parent.join("probe_out").join("flux_wire2"));
    if let Some(directory) = root {
        let _ = std::fs::create_dir_all(&directory);
        let _ = std::fs::write(directory.join("wire2_fixtures.json"), report);
    }
    let _ = PI;
}
