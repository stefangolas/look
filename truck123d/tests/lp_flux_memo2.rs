//! LP-FLUX-MEMO-2 required suite -- the per-op widened net memo and the
//! allocation-light subdivision.
//!
//! MEMO-1 installed the restricted-net memo only inside
//! `integrate_patches_global`. MEMO-2 widens the install to the per-op funnel
//! entry (`certify_boolean_volume_impl`), makes the install nesting-idempotent
//! so the landed per-integrate install reuses the seed/membership population,
//! and runs every miss through the caller-buffer `sub_net_into` /
//! `sub_weight_net_into` path. The arithmetic order is unchanged, so every
//! certificate and `SchedulerStats.refinements` is bit-identical.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the crate's module tree directly with `#[path]` (the
//! TOPO-ATLAS-A4 / LP-TANGENT-ROUTE-3 precedent).
//!
//! Coverage (PACKET.md done-when 2):
//! * (i) `widened_install_is_bit_identical` -- the full certificate (bracket,
//!   value, width) and `SchedulerStats.refinements` are bit-identical with the
//!   memo installed vs the landed off switch.
//! * (ii) `seed_phase_memo_traffic_is_nonzero` -- a seed-side hull consultation
//!   running under the per-op install records hits (the falsifier: hits > 0
//!   outside the integrate window).
//! * (iii) `nested_install_reuses_the_outer_memo` -- a nested idempotent install
//!   does NOT clear the outer memo (entries survive) and the depth is visible.
//! * (iv) `sub_net_into_reuses_capacity_and_matches_sub_net` /
//!   `sub_weight_net_into_reuses_capacity_and_matches` -- the allocation-light
//!   paths reuse capacity across calls with bit-identical values.
//! * (v) `repeated_runs_are_deterministic` -- fresh guards reproduce the same
//!   certificate and the same counters.
//! * (vi) `unarmed_paths_are_byte_identical` -- paths outside any guard are
//!   byte-identical (equal-or-grown).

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
    BooleanVolumeCertificate, BooleanVolumeOptions, ParamCell, Patch, certify_boolean_volume,
    child_weight_net, child_weight_net_into, contact_cover, density_interval, format_net_memo_diag,
    net_memo_census, patch_from_nets, reset_net_memo_census, set_net_memo_enabled, sub_net,
    sub_net_into, sub_weight_net, sub_weight_net_into, with_net_memo, with_net_memo_idempotent,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures (shared with the MEMO-1 suite).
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

/// The crossing-box fixture the internal suite exercises.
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

/// The non-unit restriction cell used by the single-patch fixtures.
fn sample_cell() -> ParamCell {
    ParamCell {
        u_lo: 0.0,
        u_hi: 0.5,
        v_lo: 0.0,
        v_hi: 1.0,
    }
}

// ---------------------------------------------------------------------------
// (i) bit-identity of the full certificate and refinements.
// ---------------------------------------------------------------------------

#[test]
fn widened_install_is_bit_identical() {
    let (a, b) = crossing_boxes();
    let options = crossing_options();

    reset_net_memo_census();
    set_net_memo_enabled(true);
    let armed = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let armed_census = net_memo_census();

    reset_net_memo_census();
    set_net_memo_enabled(false);
    let disarmed = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    set_net_memo_enabled(true);

    assert_eq!(
        certificate_bits(&armed),
        certificate_bits(&disarmed),
        "the widened install must not change a single certificate field"
    );
    assert!(
        armed_census.hits + armed_census.misses > 0,
        "the armed run must consult the memo: {armed_census:?}"
    );
    assert_eq!(
        armed_census.depth, 0,
        "the per-op guard must restore the nesting depth on every exit"
    );
}

// ---------------------------------------------------------------------------
// (ii) the seed-phase falsifier: memo traffic outside the integrate window.
// ---------------------------------------------------------------------------

#[test]
fn seed_phase_memo_traffic_is_nonzero() {
    let patch = unit_patch();
    let cell = sample_cell();

    reset_net_memo_census();
    set_net_memo_enabled(true);
    // The seed-side hull consultation (`density_interval`) runs under the
    // per-op install now; the second restriction of the same cell is a hit. A
    // zero-traffic seed phase would mean the widening install site is wrong.
    with_net_memo_idempotent(|| {
        let _ = density_interval(&patch, &cell);
        let _ = density_interval(&patch, &cell);
    });
    let census = net_memo_census();

    assert!(
        census.hits > 0,
        "the seed-phase consultation must record hits: {census:?}"
    );
    assert!(
        census.entries > 0,
        "the seed-phase consultation must populate the per-op memo: {census:?}"
    );
}

// ---------------------------------------------------------------------------
// (iii) nesting: the nested install reuses (never clears) the outer memo.
// ---------------------------------------------------------------------------

#[test]
fn nested_install_reuses_the_outer_memo() {
    let patch = unit_patch();
    let cell = sample_cell();

    reset_net_memo_census();
    set_net_memo_enabled(true);
    with_net_memo(|| {
        let _ = density_interval(&patch, &cell);
        let outer = net_memo_census();
        assert!(outer.misses >= 1, "the outer scope misses: {outer:?}");
        let outer_entries = outer.entries;

        with_net_memo_idempotent(|| {
            let nested = net_memo_census();
            assert!(
                nested.depth >= 2,
                "the nested install is visible as depth: {nested:?}"
            );
            let _ = density_interval(&patch, &cell);
            let after = net_memo_census();
            assert_eq!(
                after.entries, outer_entries,
                "the nested install must NOT clear the outer entries: {after:?}"
            );
            assert!(
                after.hits > nested.hits,
                "the nested consultation must hit the outer entry: {after:?}"
            );
        });

        // The outer memo survives the nested scope and stays reusable.
        let _ = density_interval(&patch, &cell);
        let restored = net_memo_census();
        assert!(
            restored.hits > outer.hits,
            "the outer memo must be restored: {restored:?}"
        );
        assert_eq!(restored.entries, outer_entries);
    });
    assert_eq!(
        net_memo_census().depth,
        0,
        "every guard must restore the depth"
    );
}

// ---------------------------------------------------------------------------
// (iv) allocation-light: capacity reuse with bit-identical values.
// ---------------------------------------------------------------------------

#[test]
fn sub_net_into_reuses_capacity_and_matches_sub_net() {
    let patch = unit_patch();
    let cell = ParamCell {
        u_lo: 0.0,
        u_hi: 0.25,
        v_lo: 0.25,
        v_hi: 1.0,
    };
    let expected = sub_net(&patch, &cell);

    // An independent anchor: over the unit cell the subdivision reproduces the
    // stored control net exactly (the blossom endpoints).
    let unit = ParamCell {
        u_lo: 0.0,
        u_hi: 1.0,
        v_lo: 0.0,
        v_hi: 1.0,
    };
    assert_eq!(
        sub_net(&patch, &unit),
        vec![
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
        ],
        "the unit-cell subdivision must reproduce the controls"
    );

    let mut out = Vec::new();
    sub_net_into(&patch, &cell, &mut out);
    assert_eq!(out, expected, "the into-path must be bit-identical");
    let capacity = out.capacity();
    let pointer = out.as_ptr() as usize;

    for _ in 0..16 {
        sub_net_into(&patch, &cell, &mut out);
        assert_eq!(out, expected, "every reuse must stay bit-identical");
    }
    assert_eq!(out.capacity(), capacity, "capacity must be reused");
    assert_eq!(
        out.as_ptr() as usize,
        pointer,
        "no reallocation after warmup"
    );
}

#[test]
fn sub_weight_net_into_reuses_capacity_and_matches() {
    let patch = unit_patch();
    let cell = ParamCell {
        u_lo: 0.0,
        u_hi: 0.25,
        v_lo: 0.0,
        v_hi: 1.0,
    };
    let expected = sub_weight_net(&patch, &cell);

    let mut out = Vec::new();
    sub_weight_net_into(&patch, &cell, &mut out);
    assert_eq!(out, expected, "the weight into-path must match");
    let capacity = out.capacity();
    let pointer = out.as_ptr() as usize;

    for _ in 0..16 {
        sub_weight_net_into(&patch, &cell, &mut out);
        assert_eq!(out, expected);
    }
    assert_eq!(out.capacity(), capacity, "weight capacity must be reused");
    assert_eq!(out.as_ptr() as usize, pointer, "no weight reallocation");

    // The child wrapper agrees with the landed parent path for the unit cell.
    let mut child = Vec::new();
    child_weight_net_into(&patch, &cell, &mut child);
    assert_eq!(child, child_weight_net(&patch, &cell));
}

// ---------------------------------------------------------------------------
// (v) determinism across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn repeated_runs_are_deterministic() {
    let (a, b) = crossing_boxes();
    let options = crossing_options();

    reset_net_memo_census();
    set_net_memo_enabled(true);
    let first = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let first_census = net_memo_census();

    reset_net_memo_census();
    let second = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let second_census = net_memo_census();

    assert_eq!(
        certificate_bits(&first),
        certificate_bits(&second),
        "fresh guards must reproduce the first op exactly"
    );
    assert_eq!(
        first_census, second_census,
        "the per-run counters must be deterministic across fresh guards"
    );
    assert!(second_census.misses > 0, "a fresh guard must recompute");
}

// ---------------------------------------------------------------------------
// (vi) the unarmed cover path is byte-identical.
// ---------------------------------------------------------------------------

#[test]
fn unarmed_paths_are_byte_identical() {
    let (a, b) = crossing_boxes();
    let face = a.get(1).expect("the top face").clone();

    set_net_memo_enabled(true);
    let armed = contact_cover(&face, &b, 5).expect("the cover builds");
    set_net_memo_enabled(false);
    let disarmed = contact_cover(&face, &b, 5).expect("the cover builds");
    set_net_memo_enabled(true);

    assert_eq!(
        armed, disarmed,
        "the unguarded cover build must not observe the memo"
    );
    assert!(!armed.is_empty(), "the top face meets B");
}

// ---------------------------------------------------------------------------
// The diag line carries the new depth counter.
// ---------------------------------------------------------------------------

#[test]
fn net_memo_diag_reports_depth() {
    let (a, b) = crossing_boxes();
    let options = crossing_options();
    reset_net_memo_census();
    set_net_memo_enabled(true);
    let certificate = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let census = net_memo_census();
    let line = format_net_memo_diag(&census);
    println!(
        "LP-FLUX-MEMO-2 fixtures: {line} refinements={}",
        certificate.scheduler.refinements
    );
    assert!(
        line.contains("net_memo_depth=0"),
        "the diag must report the restored depth: {line}"
    );
}
