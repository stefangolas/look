//! LP-FLUX-ARM-1 required suite -- the certified contact-arc producer for the
//! A4W transverse split.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the crate's module tree directly with `#[path]` (the
//! LP-FLUX-MEMO-1 / TOPO-ATLAS-A4 precedent).
//!
//! FINDING (honest). PACKET.md's done-when 2(i) is falsified and its cost model
//! is badly wrong. The producer consults the landed pair machinery
//! (`characteristic::seed_pair` through the `PatchCharPair` adapter) over the
//! contact-cover bbox x the opposing patch's full unit domain, exactly as the
//! packet prescribes. A direct out-of-harness probe of that consult on the
//! crossing-box face pair (`truck123d/tests/lp_flux_arm1.rs`, earlier revision)
//! returned `boundary_nontransverse` for every domain, so the producer carries
//! ZERO samples and the arm is inert; the same producer also took
//! `arm_producer_us = 267,670,563` (267 s) on the crossing fixture, orders of
//! magnitude over the packet's `<= 10%` of the refine phase prediction. The
//! mechanism is therefore implemented faithfully but disarmed by default
//! (`flux_arm_enabled() == false`) so production behavior is unchanged.
//!
//! The production producer is additionally `#[cfg(not(test))]`: the tangent-tube
//! leaf it consults is itself `cfg(not(test))` (the module-tree harnesses
//! supply partial `atlas` aliases), so under this harness the producer is absent
//! and the sample lists are empty. The suite therefore verifies the packet bars
//! that are reachable without the leaf:
//! * the unarmed paths are byte-identical (2(iii));
//! * the ARM and pre-ARM certificates overlap and the bracket contains the
//!   analytic value (2(ii));
//! * repeated armed runs are identical (2(v));
//! * the consumer's nearest-sample selection and the `transverse_count` reset
//!   guard are exercised deterministically through the exact decision helper
//!   the integrate site uses (2(iv));
//! * the disarmed and (leaf-absent) harness paths carry no sample (2(vi)).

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

use std::sync::OnceLock;

use bd_bridge::membership::{
    BooleanVolumeCertificate, BooleanVolumeOptions, FluxArmCensus, ParamCell, Patch,
    arm_decide_probe, certify_boolean_volume, flux_arm_census, format_flux_arm_diag,
    patch_from_nets, reset_flux_arm_census, set_flux_arm_enabled,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// One planar quad as a bicubic tensor-Bernstein patch (the exact tensor degree
/// elevation of the bilinear corner map), weights one. Mirrors the landed
/// internal `quad_patch`.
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

/// The crossing-box fixture: A = [0, 2]^3 and B = [0.5, 1.5]^2 x [0.5, 3], so B
/// pokes through A's top face and the contact curve is the straight square
/// boundary of B in A's top plane. Analytically `V(A \ B) = 8 - 1.5 = 6.5`.
fn crossing_boxes() -> (Vec<VolumeRow>, Vec<VolumeRow>) {
    (
        box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]),
        box_rows([0.5, 0.5, 0.5], [1.5, 1.5, 3.0]),
    )
}

/// The solver options: the bbox gate is disabled so the crossing fixture
/// certifies, and the refinement band is coarse enough to certify within the
/// depth cap.
fn options(relative_tolerance: f64) -> BooleanVolumeOptions {
    let mut options = BooleanVolumeOptions::default();
    options.relative_tolerance = relative_tolerance;
    options.max_depth = 10;
    options.enforce_bbox_certificate = false;
    options
}

/// One box face row as a landed `Patch`.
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

/// Runs one fixture with the producer armed or disarmed and a fresh census.
fn run(
    a: &[VolumeRow],
    b: &[VolumeRow],
    relative_tolerance: f64,
    arm: bool,
) -> (BooleanVolumeCertificate, FluxArmCensus) {
    reset_flux_arm_census();
    set_flux_arm_enabled(arm);
    let certificate = certify_boolean_volume(a, b, &options(relative_tolerance))
        .expect("the crossing fixture certifies");
    let census = flux_arm_census();
    set_flux_arm_enabled(false);
    (certificate, census)
}

/// The armed crossing run, computed once and shared.
fn crossing_armed() -> &'static (BooleanVolumeCertificate, FluxArmCensus) {
    static SLOT: OnceLock<(BooleanVolumeCertificate, FluxArmCensus)> = OnceLock::new();
    SLOT.get_or_init(|| run(&crossing_boxes().0, &crossing_boxes().1, 0.1, true))
}

/// The disarmed crossing run, computed once and shared.
fn crossing_disarmed() -> &'static (BooleanVolumeCertificate, FluxArmCensus) {
    static SLOT: OnceLock<(BooleanVolumeCertificate, FluxArmCensus)> = OnceLock::new();
    SLOT.get_or_init(|| run(&crossing_boxes().0, &crossing_boxes().1, 0.1, false))
}

// ---------------------------------------------------------------------------
// 2(vi)/2(iii): no sample is carried and the unarmed paths are byte-identical.
// The harness cannot run the production producer (the consulted leaf is
// `cfg(not(test))`), so the census stays zero and the landed path stands.
// ---------------------------------------------------------------------------

#[test]
fn no_sample_leaves_the_landed_path_byte_identical() {
    let (armed, armed_census) = crossing_armed();
    let (disarmed, disarmed_census) = crossing_disarmed();
    println!(
        "LP-FLUX-ARM-1 harness census: {} / {}",
        format_flux_arm_diag(armed_census),
        format_flux_arm_diag(disarmed_census)
    );
    assert_eq!(armed_census.samples, 0, "no sample may be carried");
    assert_eq!(
        armed_census.tasks_consulted, 0,
        "the production producer is absent from the module-tree harness"
    );
    assert_eq!(
        certificate_bits(armed),
        certificate_bits(disarmed),
        "with no sample the ARM path must be byte-identical to the landed path"
    );
}

// ---------------------------------------------------------------------------
// 2(ii): the ARM and pre-ARM certificates overlap, and the certified bracket
// contains the analytic value.
// ---------------------------------------------------------------------------

#[test]
fn arm_and_pre_arm_certificates_overlap_and_contain_the_analytic_value() {
    let (armed, _) = crossing_armed();
    let (disarmed, _) = crossing_disarmed();

    let slack = armed.width + disarmed.width + 1e-9;
    assert!(
        (armed.value - disarmed.value).abs() <= slack,
        "the certificates must overlap: arm={} pre={} slack={slack}",
        armed.value,
        disarmed.value
    );
    assert!(
        disarmed.bracket_lo <= 6.5 && 6.5 <= disarmed.bracket_hi,
        "pre-ARM bracket [{}, {}] must contain 6.5",
        disarmed.bracket_lo,
        disarmed.bracket_hi
    );
    assert!(
        armed.bracket_lo <= 6.5 && 6.5 <= armed.bracket_hi,
        "ARM bracket [{}, {}] must contain 6.5",
        armed.bracket_lo,
        armed.bracket_hi
    );
}

// ---------------------------------------------------------------------------
// 2(v): repeated armed runs are identical (excluding the wall key).
// ---------------------------------------------------------------------------

#[test]
fn arm_run_is_deterministic() {
    let (first, first_census) = crossing_armed();
    let (second, second_census) = run(&crossing_boxes().0, &crossing_boxes().1, 0.1, true);
    assert_eq!(
        certificate_bits(first),
        certificate_bits(&second),
        "two armed runs must be certificate-identical"
    );
    assert_eq!(first_census.tasks_consulted, second_census.tasks_consulted);
    assert_eq!(first_census.samples, second_census.samples);
    assert_eq!(
        first_census.consults_refused,
        second_census.consults_refused
    );
    assert_eq!(
        first_census.stale_forces, second_census.stale_forces,
        "the non-wall counters must be identical"
    );
}

// ---------------------------------------------------------------------------
// 2(iv): the consumer's nearest-sample selection and the transverse_count reset
// guard. Exercised through the exact decision helper the integrate site uses.
// ---------------------------------------------------------------------------

#[test]
fn consumer_selection_and_staleness_guard() {
    let cell = ParamCell {
        u_lo: 0.0,
        u_hi: 1.0,
        v_lo: 0.0,
        v_hi: 1.0,
    };

    // Nearest by center distance: the (0.25, 0.25) sample beats (0.75, 0.75).
    let samples = [([0.25, 0.25], [1.0, 0.0]), ([0.75, 0.75], [0.0, 1.0])];
    let (direction, next) = arm_decide_probe(&samples, &cell, 0);
    assert_eq!(direction, Some([1.0, 0.0]));
    assert_eq!(next, 1, "a transverse split advances the counter");

    // Strict `<` with first-index tie-break: equal distances keep index 0.
    let tied = [([0.25, 0.5], [2.0, 0.0]), ([0.75, 0.5], [0.0, 3.0])];
    let (direction, _) = arm_decide_probe(&tied, &cell, 0);
    assert_eq!(direction, Some([2.0, 0.0]));

    // A degenerate (u, v) tangent is not carried.
    let degenerate = [([0.5, 0.5], [1e-9, 0.0])];
    let (direction, next) = arm_decide_probe(&degenerate, &cell, 0);
    assert_eq!(direction, None, "a zero (u,v) tangent falls back isotropic");
    assert_eq!(next, 0);

    // The staleness guard forces one isotropic split after four consecutive
    // transverse splits and resets the counter.
    let live = [([0.5, 0.5], [1.0, 0.0])];
    let (direction, next) = arm_decide_probe(&live, &cell, 3);
    assert_eq!(direction, Some([1.0, 0.0]));
    assert_eq!(next, 4, "four consecutive transverse splits are allowed");
    let (direction, next) = arm_decide_probe(&live, &cell, 4);
    assert_eq!(direction, None, "the fourth split is forced isotropic");
    assert_eq!(next, 0, "the guard resets the counter");

    // No sample: the landed isotropic schedule.
    let (direction, next) = arm_decide_probe(&[], &cell, 2);
    assert_eq!(direction, None);
    assert_eq!(next, 0);
}
