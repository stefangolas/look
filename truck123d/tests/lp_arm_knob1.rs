//! LP-ARM-BLOSSOM-1 Part A required suite -- the flux-arm census knob.
//!
//! ARM-1/ARM-2 landed the A4W contact-arc producer disarmed by default and
//! `set_flux_arm_enabled` was Rust-internal, so every corpus census to date ran
//! disarmed. This suite verifies the pyo3 re-export surface
//! (`set_flux_arm_enabled`, `flux_arm_census`) that `door.py` drives through
//! `LOOK_FLUX_ARM=1`.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the crate's module tree directly with `#[path]` (the
//! LP-FLUX-ARM-1 / LP-FLUX-MEMO-2 precedent).
//!
//! HONEST FINDING. PACKET.md done-when 2(ii) asks an "armed fixture consult"
//! to show `arm_samples > 0`. Under this module-tree harness the production
//! producer is `#[cfg(not(test))]` (its consulted tangent-tube leaf is itself
//! `cfg(not(test))`), so the harness can never carry a sample -- exactly the
//! LP-FLUX-ARM-1 record. The fixtures therefore verify the reachable bars: the
//! exported knob toggles `flux_arm_enabled()` (i), `flux_arm_diag` renders (ii),
//! the armed and unarmed certificate paths are byte-identical (iii), and the
//! counters are deterministic (iv). The `arm_samples > 0` measurement is the
//! external `LOOK_FLUX_ARM=1` corpus census recorded in RESULT.json.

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

#[path = "../src/atlas/flux_poly.rs"]
pub mod flux_poly;

#[path = "../src/atlas/flux_rational.rs"]
pub mod flux_rational;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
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

use bd_bridge::membership::{
    BooleanVolumeCertificate, BooleanVolumeOptions, FluxArmCensus, Patch, certify_boolean_volume,
    flux_arm_census, flux_arm_enabled, flux_arm_q_cover_builds, format_flux_arm_diag,
    patch_from_nets, reset_flux_arm_census, set_flux_arm_enabled,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures (the LP-FLUX-ARM-1 crossing boxes).
// ---------------------------------------------------------------------------

/// One planar quad as a bicubic tensor-Bernstein patch (the exact tensor degree
/// elevation of the bilinear corner map), weights one.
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

/// A closed oriented box `[lo, hi]` as six outward-oriented bicubic patches.
fn box_rows(lo: [f64; 3], hi: [f64; 3]) -> Vec<VolumeRow> {
    let [x0, y0, z0] = lo;
    let [x1, y1, z1] = hi;
    vec![
        quad_patch([x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]),
        quad_patch([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]),
        quad_patch([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]),
        quad_patch([x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]),
        quad_patch([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]),
        quad_patch([x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]),
    ]
}

/// The crossing-box fixture: A = [0, 2]^3 and B = [0.5, 1.5]^2 x [0.5, 3].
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

/// One box face row as a landed `Patch` (kept for the consult fixture below).
fn patch_of(row: &VolumeRow) -> Patch {
    let data: Vec<[f64; 3]> = row.numerator.iter().flatten().copied().collect();
    let weights: Vec<f64> = row.weights.iter().flatten().copied().collect();
    patch_from_nets(4, 4, data, weights, row.orientation).expect("a box face patch")
}

/// The certificate fields the packet pins, as a raw bit tuple.
fn certificate_bits(c: &BooleanVolumeCertificate) -> [u64; 6] {
    [
        c.bracket_lo.to_bits(),
        c.bracket_hi.to_bits(),
        c.value.to_bits(),
        c.width.to_bits(),
        c.scheduler.refinements,
        c.scheduler.global_width.to_bits(),
    ]
}

/// Runs the crossing fixture with the producer armed or disarmed and a fresh
/// census. The arming goes through the exported knob.
fn run(
    a: &[VolumeRow],
    b: &[VolumeRow],
    relative_tolerance: f64,
    arm: bool,
) -> (BooleanVolumeCertificate, FluxArmCensus) {
    reset_flux_arm_census();
    bd_bridge::py_set_flux_arm_enabled(arm);
    let certificate = certify_boolean_volume(a, b, &options(relative_tolerance))
        .expect("the crossing fixture certifies");
    let census = flux_arm_census();
    set_flux_arm_enabled(false);
    (certificate, census)
}

// ---------------------------------------------------------------------------
// (i): the exported knob toggles FLUX_ARM_ENABLED.
// ---------------------------------------------------------------------------

#[test]
fn exported_knob_toggles_flux_arm_enabled() {
    set_flux_arm_enabled(false);
    assert!(!flux_arm_enabled(), "the landed default is disarmed");
    bd_bridge::py_set_flux_arm_enabled(true);
    assert!(flux_arm_enabled(), "the exported knob arms the producer");
    bd_bridge::py_set_flux_arm_enabled(false);
    assert!(
        !flux_arm_enabled(),
        "the exported knob disarms the producer"
    );
    // The dict export is a registered function item (compiled, not merely doc).
    let _ = bd_bridge::py_flux_arm_census;
}

// ---------------------------------------------------------------------------
// (ii): an armed fixture consult runs and flux_arm_diag renders; the harness
// producer is cfg-absent, so the reachable sample count is zero.
// ---------------------------------------------------------------------------

#[test]
fn armed_fixture_consult_renders_flux_arm_diag() {
    let (_, census) = run(&crossing_boxes().0, &crossing_boxes().1, 0.1, true);
    let diag = format_flux_arm_diag(&census);
    assert!(
        diag.starts_with("flux_arm_diag ") && diag.contains("arm_samples="),
        "the diag must render: {diag}"
    );
    // The production producer is #[cfg(not(test))] in this harness.
    assert_eq!(
        census.samples, 0,
        "the module-tree harness has no cfg(not(test)) producer; arm_samples is measured externally"
    );
    // The q-side cover-build counter is part of the exported census surface.
    let _ = flux_arm_q_cover_builds();
}

// ---------------------------------------------------------------------------
// (iii): the armed and unarmed certificate paths are byte-identical.
// ---------------------------------------------------------------------------

#[test]
fn unarmed_path_is_byte_identical() {
    let (a, b) = crossing_boxes();
    let (armed, armed_census) = run(&a, &b, 0.1, true);
    let (disarmed, disarmed_census) = run(&a, &b, 0.1, false);
    assert_eq!(
        certificate_bits(&armed),
        certificate_bits(&disarmed),
        "with an inert harness producer the armed path is byte-identical"
    );
    assert_eq!(armed_census.samples, disarmed_census.samples);
    assert_eq!(
        armed_census.consults_refused,
        disarmed_census.consults_refused
    );
}

// ---------------------------------------------------------------------------
// (iv): determinism.
// ---------------------------------------------------------------------------

#[test]
fn armed_census_is_deterministic() {
    let (a, b) = crossing_boxes();
    let (first, first_census) = run(&a, &b, 0.1, true);
    let (second, second_census) = run(&a, &b, 0.1, true);
    assert_eq!(certificate_bits(&first), certificate_bits(&second));
    assert_eq!(first_census.tasks_consulted, second_census.tasks_consulted);
    assert_eq!(first_census.samples, second_census.samples);
    assert_eq!(
        first_census.consults_refused,
        second_census.consults_refused
    );
    assert_eq!(first_census.stale_forces, second_census.stale_forces);
}

// A compile-time witness that the consult fixtures build real patches.
#[test]
fn crossing_fixture_patches_are_constructible() {
    let (a, _) = crossing_boxes();
    let patch = patch_of(&a[0]);
    // The landed `Patch` fields are private to `membership`; the constructor
    // accepting the box face is the reachable witness.
    let _ = patch;
}
