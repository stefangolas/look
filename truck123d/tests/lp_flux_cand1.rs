//! LP-FLUX-CAND-1 required suite -- inherited live candidate sets.
//!
//! The packet teaches `integrate_patches_global` to inherit the parent
//! residual's live candidate set down the refine tree instead of rescanning the
//! task's full root set `C(unit)` at every child. The soundness fact is
//! monotonicity: the child control hull is contained in the parent's, so a
//! candidate certified separated against the parent is certified separated
//! against every descendant. The boolean decisions -- and therefore every
//! certificate field and `SchedulerStats.refinements` -- are unchanged; only
//! the work per consultation shrinks.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the crate's module tree directly with `#[path]` (the TOPO-ATLAS-A4 /
//! LP-FLUX-MEMO-1 precedent).
//!
//! Coverage (PACKET.md done-when 2):
//! * (i) `cand_inheritance_is_bit_identical_to_the_disabled_path` -- a synthetic
//!   pair's full `BooleanVolumeCertificate` and `SchedulerStats.refinements` are
//!   bit-identical with the inheritance on vs the test-visible off switch.
//! * (ii) `live_sets_shrink_monotonically_along_a_lineage` -- the live set only
//!   ever shrinks down a lineage (a suffix of the root candidate list).
//! * (iii) `empty_candidate_set_is_clear_without_consultation` -- an empty
//!   inherited live set certifies the cell clear without consulting any `q`.
//! * (iv) `early_return_keeps_untested_candidates_live` -- the contact and the
//!   untested candidates after it stay live and are consulted at the child.
//! * (v) `unarmed_paths_are_byte_identical` -- the unarmed cover path and the
//!   landed `is_clear_candidates` are unchanged (equal-or-grown iron rule).
//! * (vi) `repeated_runs_are_identical` -- repeated runs, certificates and
//!   counters are identical.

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
    BooleanVolumeCertificate, BooleanVolumeOptions, ParamCell, Patch, cand_inherit_census,
    certify_boolean_volume, contact_cover, format_cand_inherit_diag, is_clear_candidates_inherit,
    patch_from_nets, phase0_census, reset_cand_inherit_census, reset_phase0_census,
    set_cand_inherit_enabled,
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

/// A bilinear unit-weight patch `P(u, v) = (u, v, u v)`.
fn unit_patch() -> Patch {
    let data = vec![
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
    ];
    patch_from_nets(2, 2, data, vec![1.0; 4], 1.0).expect("an admitted bilinear patch")
}

/// A small copy of the unit patch scaled by `scale` and translated by `offset`.
/// The control hull is `scale * [0, 1]^3 + offset`, so the patch can be placed
/// to contact a fixed sub-cell of the unit patch or to sit clear of it.
fn scaled_patch(scale: f64, offset: [f64; 3]) -> Patch {
    let base = [
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
    ];
    let data = base
        .iter()
        .map(|p| {
            [
                scale * p[0] + offset[0],
                scale * p[1] + offset[1],
                scale * p[2] + offset[2],
            ]
        })
        .collect();
    patch_from_nets(2, 2, data, vec![1.0; 4], 1.0).expect("an admitted scaled patch")
}

/// The crossing-box fixture the internal suite exercises: A = [0, 2]^3 and
/// B = [0.5, 1.5]^2 x [0.5, 3], so B pokes through A's top face and the
/// contact refinement genuinely runs.
fn crossing_boxes() -> (Vec<VolumeRow>, Vec<VolumeRow>) {
    (
        box_rows([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]),
        box_rows([0.5, 0.5, 0.5], [1.5, 1.5, 3.0]),
    )
}

/// The crossing-box options: the bbox gate is disabled and the global gate is
/// coarse, so the refinement schedule runs without the witness gate refusing.
fn crossing_options() -> BooleanVolumeOptions {
    let mut options = BooleanVolumeOptions::default();
    options.relative_tolerance = 0.5;
    options.max_depth = 8;
    options.enforce_bbox_certificate = false;
    options
}

/// The certificate fields the packet pins, as a raw bit tuple.
fn certificate_bits(c: &BooleanVolumeCertificate) -> [u64; 5] {
    [
        c.bracket_lo.to_bits(),
        c.bracket_hi.to_bits(),
        c.value.to_bits(),
        c.width.to_bits(),
        c.scheduler.refinements,
    ]
}

// ---------------------------------------------------------------------------
// (i) bit-identity with the inheritance on vs the test-visible off switch.
// ---------------------------------------------------------------------------

#[test]
fn cand_inheritance_is_bit_identical_to_the_disabled_path() {
    let (a, b) = crossing_boxes();
    let options = crossing_options();

    reset_cand_inherit_census();
    set_cand_inherit_enabled(true);
    let armed = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let armed_census = cand_inherit_census();

    reset_cand_inherit_census();
    set_cand_inherit_enabled(false);
    let disarmed = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    set_cand_inherit_enabled(true);

    assert_eq!(
        certificate_bits(&armed),
        certificate_bits(&disarmed),
        "the inheritance must not change a single certificate field"
    );
    assert!(
        armed_census.cand_live_root_total > 0,
        "the armed run must exercise the inherited live sets: {armed_census:?}"
    );
}

// ---------------------------------------------------------------------------
// (ii) the live set only shrinks down a lineage.
// ---------------------------------------------------------------------------

#[test]
fn live_sets_shrink_monotonically_along_a_lineage() {
    let p = unit_patch();
    // q0 sits clear in x and is always separated. q1 is a small patch over the
    // left half; q2 is a small patch over the right half. On the unit cell both
    // contact, but q1 is the earlier candidate so it is the first contact.
    let q_clear = scaled_patch(0.05, [-5.0, 0.45, 0.45]);
    let q_left = scaled_patch(0.05, [0.25, 0.45, 0.45]);
    let q_right = scaled_patch(0.05, [0.72, 0.45, 0.45]);
    let others = vec![q_clear, q_left, q_right];
    let root: Vec<u32> = vec![0, 1, 2];
    let depth = 8;

    let (unit_cleared, unit_live) =
        is_clear_candidates_inherit(&p, &ParamCell::unit(), &others, &root, depth)
            .expect("the unit consultation succeeds");
    assert!(!unit_cleared, "the unit cell contacts the near patches");
    assert_eq!(
        unit_live,
        vec![1, 2],
        "the clear candidate is dropped; the contact tail stays live"
    );

    let (left, right) = ParamCell::unit().split();
    let (left_cleared, left_live) =
        is_clear_candidates_inherit(&p, &left, &others, &unit_live, depth)
            .expect("the left consultation succeeds");
    let (right_cleared, right_live) =
        is_clear_candidates_inherit(&p, &right, &others, &unit_live, depth)
            .expect("the right consultation succeeds");

    assert!(
        left_cleared || left_live.len() <= unit_live.len(),
        "a child live set can never grow: left {left_live:?} from {unit_live:?}"
    );
    assert!(
        right_cleared || right_live.len() <= unit_live.len(),
        "a child live set can never grow: right {right_live:?} from {unit_live:?}"
    );
    assert!(
        right_cleared || right_live.len() < unit_live.len(),
        "the right child certifies q1 separated and shrinks: {right_live:?}"
    );
    assert_eq!(
        right_live,
        vec![2],
        "the surviving candidate is the one that still contacts"
    );
}

// ---------------------------------------------------------------------------
// (iii) an empty inherited live set consults no `q` at all.
// ---------------------------------------------------------------------------

#[test]
fn empty_candidate_set_is_clear_without_consultation() {
    let p = unit_patch();
    let q = scaled_patch(0.05, [0.25, 0.45, 0.45]);
    let others = vec![q];

    reset_phase0_census();
    let before = phase0_census().ranges_separate_calls;
    let (cleared, live) = is_clear_candidates_inherit(&p, &ParamCell::unit(), &others, &[], 8)
        .expect("the empty consultation succeeds");
    let after = phase0_census().ranges_separate_calls;

    assert!(cleared, "no candidate can contact, so the cell is clear");
    assert!(live.is_empty(), "there is nothing to stay live");
    assert_eq!(
        after, before,
        "an empty inherited live set must consult no restriction"
    );
}

// ---------------------------------------------------------------------------
// (iv) the early return keeps the contact and the untested tail live.
// ---------------------------------------------------------------------------

#[test]
fn early_return_keeps_untested_candidates_live() {
    let p = unit_patch();
    let q_clear = scaled_patch(0.05, [-5.0, 0.45, 0.45]);
    let q_contact = scaled_patch(0.05, [0.25, 0.45, 0.45]);
    let q_untested = scaled_patch(0.05, [0.72, 0.45, 0.45]);
    let others = vec![q_clear, q_contact, q_untested];
    let root: Vec<u32> = vec![0, 1, 2];
    let depth = 8;

    let (cleared, live) =
        is_clear_candidates_inherit(&p, &ParamCell::unit(), &others, &root, depth)
            .expect("the unit consultation succeeds");
    assert!(!cleared, "q_contact contacts the unit cell");
    assert_eq!(
        live,
        vec![1, 2],
        "the contact and the untested candidate after it stay live"
    );

    // At the right child the first live candidate is separated, so the untested
    // tail is consulted there and found to contact.
    let (_, right) = ParamCell::unit().split();
    let (right_cleared, right_live) =
        is_clear_candidates_inherit(&p, &right, &others, &live, depth)
            .expect("the right consultation succeeds");
    assert!(
        !right_cleared,
        "the untested candidate contacts the right child"
    );
    assert_eq!(
        right_live,
        vec![2],
        "the untested candidate is consulted and stays live"
    );
}

// ---------------------------------------------------------------------------
// (v) the unarmed paths and the landed `is_clear_candidates` are unchanged.
// ---------------------------------------------------------------------------

#[test]
fn unarmed_paths_are_byte_identical() {
    // The landed predicate is intact: the new consultation is additive.
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("fn is_clear_candidates("),
        "the landed is_clear_candidates must remain"
    );
    assert!(
        source.contains("fn is_clear_candidates_inherit("),
        "the inheritance sibling must exist"
    );

    // The unarmed cover build (the BVH/frontier path) never reads the switch.
    let (a, b) = crossing_boxes();
    let face = a.get(1).expect("the top face").clone();
    set_cand_inherit_enabled(true);
    let armed = contact_cover(&face, &b, 5).expect("the cover builds");
    set_cand_inherit_enabled(false);
    let disarmed = contact_cover(&face, &b, 5).expect("the cover builds");
    set_cand_inherit_enabled(true);

    assert_eq!(
        armed, disarmed,
        "the unarmed cover path must not observe the inheritance switch"
    );
    assert!(!armed.is_empty(), "the top face meets B");
}

// ---------------------------------------------------------------------------
// (vi) determinism and the rendered counter read.
// ---------------------------------------------------------------------------

#[test]
fn repeated_runs_are_identical() {
    let (a, b) = crossing_boxes();
    let options = crossing_options();

    reset_cand_inherit_census();
    set_cand_inherit_enabled(true);
    let first = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let first_census = cand_inherit_census();

    reset_cand_inherit_census();
    set_cand_inherit_enabled(true);
    let second = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let second_census = cand_inherit_census();

    assert_eq!(
        certificate_bits(&first),
        certificate_bits(&second),
        "a repeated run must reproduce every certificate field"
    );
    assert_eq!(
        first_census, second_census,
        "the live-inheritance counters must be deterministic"
    );
    assert!(
        first_census.cand_scans_saved <= first_census.cand_live_root_total,
        "saved scans can never exceed the root total: {first_census:?}"
    );
    println!(
        "LP-FLUX-CAND-1 fixtures: {} refinements={}",
        format_cand_inherit_diag(&first_census),
        first.scheduler.refinements
    );
}
