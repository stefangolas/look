//! LP-FLUX-MEMO-1 required suite -- the per-run restricted-net memo.
//!
//! The packet memoizes the exact `sub_net`/`sub_weight_net` restriction of a
//! patch over a parameter cell, keyed by `(patch, cell)` for the duration of
//! one `integrate_patches_global` call. The restriction is a pure absolute-knot
//! blossom, so a hit is bit-identical by construction; the only requirement is
//! that the memo never changes a decision and never leaks across runs.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the crate's module tree directly with `#[path]` (the
//! TOPO-ATLAS-A4 / LP-TANGENT-ROUTE-3 precedent).
//!
//! Coverage (PACKET.md done-when 2):
//! * (i) `memo_is_bit_identical_to_the_disabled_path` -- a synthetic pair's
//!   full `BooleanVolumeCertificate` (bracket lo/hi, value, width) and
//!   `SchedulerStats.refinements` are bit-identical with the memo installed vs
//!   the test-visible off switch.
//! * (ii) `shallow_prefix_repeats_are_hits` -- the shared shallow-prefix
//!   consultation pattern records `net_memo_hits > net_memo_misses`.
//! * (iii) `tiny_cap_is_bit_identical_and_counts_capped` -- a cap of one entry
//!   still certifies bit-identically with `net_memo_capped > 0`.
//! * (iv) `lifetime_restores_and_reads_fresh_nets` -- nested scopes restore the
//!   enclosing memo, and a second op with recycled storage reads fresh nets.
//! * (v) `unarmed_paths_are_byte_identical` -- the cover build outside the
//!   guarded scope is byte-identical with the memo armed or not (equal-or-grown
//!   iron rule).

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
    contact_cover, density_interval, format_net_memo_diag, net_memo_cap, net_memo_census,
    patch_from_nets, reset_net_memo_census, set_net_memo_cap, set_net_memo_enabled, with_net_memo,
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
// (i) bit-identity with and without the memo.
// ---------------------------------------------------------------------------

#[test]
fn memo_is_bit_identical_to_the_disabled_path() {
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
        "the memo must not change a single certificate field"
    );
    assert!(
        armed_census.hits + armed_census.misses > 0,
        "the armed run must consult the memo: {armed_census:?}"
    );
}

// ---------------------------------------------------------------------------
// (ii) hit rate on the shared shallow-prefix pattern.
// ---------------------------------------------------------------------------

#[test]
fn shallow_prefix_repeats_are_hits() {
    let patch = unit_patch();
    let cell = ParamCell {
        u_lo: 0.0,
        u_hi: 0.5,
        v_lo: 0.0,
        v_hi: 1.0,
    };

    reset_net_memo_census();
    set_net_memo_enabled(true);
    // The first restriction is a miss; every repeat of the same shallow cell is
    // a hit. This is exactly the consultation pattern the separation recursion
    // produces for the shared q-cell prefixes.
    with_net_memo(|| {
        for _ in 0..8 {
            let _ = density_interval(&patch, &cell);
        }
    });
    let census = net_memo_census();

    assert!(census.misses > 0, "the first restriction must miss");
    assert!(
        census.hits > census.misses,
        "the shared-prefix repeats must dominate: {census:?}"
    );
}

// ---------------------------------------------------------------------------
// (iii) capacity is sound: a tiny cap still answers bit-identically.
// ---------------------------------------------------------------------------

#[test]
fn tiny_cap_is_bit_identical_and_counts_capped() {
    let (a, b) = crossing_boxes();
    let options = crossing_options();
    let default_cap = net_memo_cap();

    reset_net_memo_census();
    set_net_memo_enabled(true);
    let baseline = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    reset_net_memo_census();

    set_net_memo_cap(1);
    let capped = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let census = net_memo_census();
    set_net_memo_cap(default_cap);

    assert_eq!(
        certificate_bits(&baseline),
        certificate_bits(&capped),
        "a full memo must fall through, never differ"
    );
    assert!(
        census.capped > 0,
        "a one-entry cap must record capped misses: {census:?}"
    );
}

// ---------------------------------------------------------------------------
// (iv) lifetime: nested scopes restore; a second op reads fresh nets.
// ---------------------------------------------------------------------------

#[test]
fn lifetime_restores_and_reads_fresh_nets() {
    let patch = unit_patch();
    let cell = ParamCell {
        u_lo: 0.0,
        u_hi: 0.5,
        v_lo: 0.0,
        v_hi: 1.0,
    };

    reset_net_memo_census();
    set_net_memo_enabled(true);
    with_net_memo(|| {
        let _ = density_interval(&patch, &cell);
        let outer = net_memo_census();
        assert!(outer.misses > 0, "the outer scope misses the first key");

        with_net_memo(|| {
            // The inner scope installs a FRESH memo: the same key is a miss
            // again, so no entry leaks inward.
            let _ = density_interval(&patch, &cell);
            let inner = net_memo_census();
            assert!(
                inner.misses > outer.misses,
                "the nested scope must start empty: outer {outer:?} inner {inner:?}"
            );
        });

        // The outer memo is restored and its entry is reusable.
        let _ = density_interval(&patch, &cell);
        let restored = net_memo_census();
        assert!(
            restored.hits > outer.hits,
            "the restored outer memo must answer from its entry: {restored:?}"
        );
    });

    // A second boolean op installs a fresh guard; recycled patch storage can
    // never read the first op's nets.
    let (a, b) = crossing_boxes();
    let options = crossing_options();
    reset_net_memo_census();
    let first = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let first_census = net_memo_census();
    reset_net_memo_census();
    let second = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let second_census = net_memo_census();
    assert_eq!(
        certificate_bits(&first),
        certificate_bits(&second),
        "a fresh guard must reproduce the first op exactly"
    );
    assert_eq!(
        first_census, second_census,
        "the per-run counters must be deterministic across fresh guards"
    );
    assert!(
        second_census.misses > 0,
        "a fresh guard must recompute, not read stale nets"
    );
}

// ---------------------------------------------------------------------------
// (v) the unarmed cover path is byte-identical.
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
// The fixture-level counter read (the booked corpus census is the door-level
// analogue; this renders the same `net_memo_diag` line on the fixture).
// ---------------------------------------------------------------------------

#[test]
fn net_memo_counters_are_reported() {
    let (a, b) = crossing_boxes();
    let options = crossing_options();
    reset_net_memo_census();
    set_net_memo_enabled(true);
    let certificate = certify_boolean_volume(&a, &b, &options).expect("the crossing boxes certify");
    let census = net_memo_census();
    println!(
        "LP-FLUX-MEMO-1 fixtures: {} refinements={}",
        format_net_memo_diag(&census),
        certificate.scheduler.refinements
    );
    assert!(
        census.misses > 0,
        "the crossing fixture must exercise the restricted-net memo"
    );
}
