//! LP-FLUX-TRIM-1 required suite -- the trim-integral core.
//!
//! The audit wave named four wrong-number classes; this packet closes the
//! three that live in the core and the install:
//!
//! * P1 the oriented-density integrand (`Integrand` already polynomial);
//! * P2 the `u = 1` edge term + the region-choice lemma;
//! * P3 the certified whole-strip `sup|g|` and certified length bounds;
//! * P5 covered-once (the conservative overlap refusal).
//!
//! The CT-000 spine does not declare the curve-flux leaf, so this suite
//! compiles the crate's module tree directly with `#[path]` and re-exports the
//! leaves under an `atlas` alias (the LP-FLUX-SOUNDNESS-1 precedent).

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

use atlas::curve_flux::{CurvePanel, Integrand, TubeCert, curve_flux_integral, edge_term_integral};

use bd_bridge::membership::{
    BooleanVolumeCertificate, BooleanVolumeOptions, ComponentFootprint, CurveFluxIneligibility,
    PairFluxComponent, certify_boolean_volume, curve_flux_census, density_integrand_from_net,
    install_curve_flux_task_overlap, reset_curve_flux_door, set_curve_flux_enabled,
};
use python::binding::VolumeRow;

const PI: f64 = std::f64::consts::PI;

// ---------------------------------------------------------------------------
// Direct panel construction (no CharacteristicPair needed for the core arms).
// ---------------------------------------------------------------------------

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

fn closed_component(bracket: [f64; 2]) -> PairFluxComponent {
    PairFluxComponent {
        bracket,
        closed: true,
        edge_terminal: false,
        region_side: None,
        footprint: ComponentFootprint {
            uv_box: [0.0, 1.0, 0.0, 1.0],
            lambda_range: [0.0, 1.0],
        },
        orientation: 1.0,
        circulation: 1.0,
    }
}

fn footprint(uv: [f64; 4], lambda: [f64; 2]) -> ComponentFootprint {
    ComponentFootprint {
        uv_box: uv,
        lambda_range: lambda,
    }
}

// ---------------------------------------------------------------------------
// (i) the oriented-density integrand is the exact polynomial (P1).
// ---------------------------------------------------------------------------

#[test]
fn density_integrand_matches_the_exact_polynomial() {
    // P(u, v) = (u, v, u*v) as the bilinear net; then
    // g = (1/3) P . (P_u x P_v) = -u*v/3, whose unit-square integral is -1/12.
    let data = vec![
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
    ];
    let g = density_integrand_from_net(2, 2, &data).expect("a well-formed net");
    // int_0^1 int_0^1 sum c u^a v^b = sum c / ((a+1)(b+1)).
    let integral: f64 = g
        .iter()
        .map(|m| m.coeff / ((m.u_pow as f64 + 1.0) * (m.v_pow as f64 + 1.0)))
        .sum();
    assert!(
        (integral + 1.0 / 12.0).abs() < 1.0e-12,
        "the exact density integral is -1/12, got {integral}"
    );
}

// ---------------------------------------------------------------------------
// (ii) the `u = 1` edge term completes the half-square (the K2 reproduction).
// ---------------------------------------------------------------------------

#[test]
fn u1_edge_term_completes_the_half_square() {
    // Omega = [0, 1] x [0, 1/2]; the contact curve is the horizontal top edge
    // v = 1/2. The true trim integral of g = 1 is area = 1/2.
    let panels = vec![horizontal_panel(0.5)];
    let g = Integrand::constant(1.0);
    let (contact, proof) = curve_flux_integral(&panels, &g);

    // The contact is horizontal (dv = 0), so it alone contributes ~0.
    assert!(contact[0] <= 0.0 && contact[1] >= 0.0, "contact is ~0");
    assert!(proof.swap_bound < 1.0e-12, "no strip: radius 0");

    // K2 reproduction: WITHOUT the edge term the bracket does NOT contain 1/2.
    assert!(
        !(contact[0] <= 0.5 && 0.5 <= contact[1]),
        "the contact-only bracket misses the half-square area"
    );

    // The u = 1 edge term carries the missing 1/2.
    let edge = edge_term_integral(&g, [0.0, 0.5], 1.0);
    let lo = contact[0] + edge[0];
    let hi = contact[1] + edge[1];
    assert!(lo <= 0.5 && 0.5 <= hi, "the edge term contains 1/2");

    // The orientation applies once: a flip flips the edge term.
    let flipped = edge_term_integral(&g, [0.0, 0.5], -1.0);
    assert!(flipped[0] <= -0.5 && -0.5 <= flipped[1]);
}

/// A hand-computable univariate density: `g = u*v`, so `G(1, v) = v/2` and
/// `int_0^1 G(1, v) dv = 1/4`.
#[test]
fn edge_term_matches_a_hand_computable_density() {
    let g = Integrand::monomial(1, 1, 1.0);
    let edge = edge_term_integral(&g, [0.0, 1.0], 1.0);
    assert!(edge[0] <= 0.25 && 0.25 <= edge[1], "int_0^1 v/2 dv = 1/4");
}

// ---------------------------------------------------------------------------
// (iv) the old float bound is BELOW the true sup; the rho-inflated bound contains it.
// ---------------------------------------------------------------------------

#[test]
fn rho_inflated_sup_g_contains_the_whole_strip() {
    // u(lambda) = v(lambda) = lambda in [0, 1]; tube radius rho = 0.1. The true
    // branch's (u, v) coordinates move by rho, so the strip can reach
    // u_max = v_max = 1.1 and sup|u*v| = 1.21. The old nominal-box bound was
    // 1.0 - below the true sup. The landed bound must contain it.
    let panels = vec![CurvePanel {
        coeffs: vec![[0.0, 0.0], [1.0, 1.0]],
        lambda_range: [0.0, 1.0],
        tube: TubeCert {
            radius: 0.1,
            residual_bound: 0.0,
            sign_definite: true,
        },
    }];
    let g = Integrand::monomial(1, 1, 1.0);
    let (_, proof) = curve_flux_integral(&panels, &g);
    assert!(
        proof.sup_g >= 1.21,
        "certified sup|g| covers the rho-inflated strip: {}",
        proof.sup_g
    );
}

// ---------------------------------------------------------------------------
// (v) covered-once: overlapping footprints refuse, disjoint pass.
// ---------------------------------------------------------------------------

#[test]
fn overlapping_components_refuse_and_disjoint_pass() {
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
        .expect_err("overlapping footprints must refuse");
    assert_eq!(refusal, CurveFluxIneligibility::OverlappingComponents);
    assert_eq!(refusal.code(), "overlapping_components");
    assert_eq!(curve_flux_census().tasks_refused_overlapping, 1);
    assert_eq!(curve_flux_census().leaves_folded, 0);

    reset_curve_flux_door();
    let disjoint = vec![
        Some(vec![footprint([0.0, 0.4, 0.0, 0.4], [0.0, 1.0])]),
        Some(vec![footprint([0.6, 1.0, 0.6, 1.0], [0.0, 1.0])]),
    ];
    let bracket =
        install_curve_flux_task_overlap(0, true, &candidates, &disjoint).expect("disjoint pass");
    assert_eq!(bracket, [3.0, 3.0]);

    // Same (u, v) box but non-overlapping lambda ranges: the shared boundary is
    // traversed at different arc parameters, so conservatively NOT an overlap.
    reset_curve_flux_door();
    let lambda_disjoint = vec![
        Some(vec![footprint([0.0, 1.0, 0.0, 1.0], [0.0, 0.4])]),
        Some(vec![footprint([0.0, 1.0, 0.0, 1.0], [0.6, 1.0])]),
    ];
    let bracket = install_curve_flux_task_overlap(0, true, &candidates, &lambda_disjoint)
        .expect("lambda-disjoint footprints pass");
    assert_eq!(bracket, [3.0, 3.0]);

    set_curve_flux_enabled(None);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// (vii) determinism of the overlap entry.
// ---------------------------------------------------------------------------

#[test]
fn overlap_install_is_deterministic() {
    let candidates = vec![Some(vec![closed_component([1.0, 1.0])])];
    let footprints = vec![Some(vec![footprint([0.0, 1.0, 0.0, 1.0], [0.0, 1.0])])];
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

fn run_crossing() -> BooleanVolumeCertificate {
    let (a, b) = crossing_boxes();
    certify_boolean_volume(&a, &b, &options(0.1)).expect("the crossing fixture certifies")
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
    reset_curve_flux_door();
    set_curve_flux_enabled(Some(false));
    let armed_off = run_crossing();
    let census_off = curve_flux_census();
    assert_eq!(census_off.leaves_consulted, 0);

    reset_curve_flux_door();
    set_curve_flux_enabled(None);
    let landed_none = run_crossing();
    let census_none = curve_flux_census();
    assert_eq!(certificate_bits(&armed_off), certificate_bits(&landed_none));
    assert_eq!(census_none.leaves_consulted, 0);
    reset_curve_flux_door();
}

// ---------------------------------------------------------------------------
// Fixture evidence: filed to `probe_out/flux_trim1/`.
// ---------------------------------------------------------------------------

#[test]
fn files_fixture_evidence() {
    let panels = vec![horizontal_panel(0.5)];
    let g = Integrand::constant(1.0);
    let (contact, proof) = curve_flux_integral(&panels, &g);
    let edge = edge_term_integral(&g, [0.0, 0.5], 1.0);
    let lo = contact[0] + edge[0];
    let hi = contact[1] + edge[1];
    let report = format!(
        "{{\n  \"packet\": \"LP-FLUX-TRIM-1\",\n  \"contact_bracket\": [{:.17}, {:.17}],\n  \"edge_term\": [{:.17}, {:.17}],\n  \"total_contains_half\": {},\n  \"contact_only_contains_half\": {},\n  \"overlap_tolerance\": {:.3e}\n}}\n",
        contact[0],
        contact[1],
        edge[0],
        edge[1],
        lo <= 0.5 && 0.5 <= hi,
        contact[0] <= 0.5 && 0.5 <= contact[1],
        bd_bridge::membership::CURVE_FLUX_OVERLAP_TOLERANCE,
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|parent| parent.join("probe_out").join("flux_trim1"));
    if let Some(directory) = root {
        let _ = std::fs::create_dir_all(&directory);
        let _ = std::fs::write(directory.join("trim1_fixtures.json"), report);
    }
}

#[test]
fn registration_resolves() {
    let spine = include_str!("../src/atlas/mod.rs");
    assert!(spine.contains("pub mod curve_flux;"));
    let _ = PI;
}
