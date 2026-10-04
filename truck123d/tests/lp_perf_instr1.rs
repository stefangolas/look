//! LP-PERF-INSTR-1 required suite -- the perf-lever measurement instruments.
//!
//! Three instruments land in `bd_bridge`:
//!
//! 1. the net-memo miss classification (`miss_stored` / `miss_repeat_capped` /
//!    `miss_first_capped`) with a fixed-size direct-mapped shadow table that
//!    detects repeat consults the entry cap wasted;
//! 2. the projected-hull timers (`hull_build_us` / `hull_exclusion_us`) at the
//!    hull-build and exclusion sites;
//! 3. the LOCAL-1 restricted-route enclosure-width histogram plus min/mean/max.
//!
//! All three are instrumentation only: no verdict, bracket or schedule reads a
//! new counter, every existing counter is bit-identical, and the new diag lines
//! are no-ops with `LOOK_TRACE` unset.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the TOPO-WITNESS-W2 /
//! LP-FLUX-MEMO-1 precedent).
//!
//! Coverage (PACKET.md done-when 2):
//! * (i) `miss_classes_classify_on_constructed_consults` -- stored /
//!   first-capped / repeat-capped on a forced cap.
//! * (ii) `shadow_table_is_deterministic_and_bounded` -- same sequence, same
//!   counter and set count; the table never exceeds its slot bound.
//! * (iii) `hull_timers_accumulate_iff_exclusions` -- timer > 0 iff exclusions.
//! * (iv) `width_histogram_buckets_sum_to_samples` -- buckets sum == samples.
//! * (v) `cap_knob_parses_and_defaults` -- the env parse plus the unset default.
//! * (vi) `new_diags_are_no_ops_without_trace` -- the LOOK_TRACE no-op pattern.
//! * (vii) `instruments_are_deterministic` -- repeated runs agree bit for bit.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::approx_constant,
    dead_code,
    unused_imports
)]

#[path = "../src/atlas/mod.rs"]
mod atlas;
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
    MembershipVerdict, NET_MEMO_DEFAULT_CAP, NET_MEMO_SHADOW_SLOTS, ParamCell, Patch,
    classify_point, emit_local_eval_width_summary, format_local_eval_width_diag,
    format_net_memo_diag, format_projected_hull_diag, local_eval_width_census, net_memo_cap,
    net_memo_census, net_memo_shadow_set_count, parse_net_memo_cap_override, patch_from_nets,
    phase0_census, reset_cover_work_budget, reset_local_eval_width_census, reset_net_memo_census,
    reset_net_memo_env_cap, reset_phase0_census, reset_work_budget, restricted_patch_derivative_u,
    restricted_patch_range, set_net_memo_cap, set_net_memo_enabled, with_net_memo,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// The bilinear unit-weight patch `P(u, v) = (u, v, u v)`.
fn unit_patch() -> Patch {
    let data = vec![
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
    ];
    patch_from_nets(2, 2, data, vec![1.0; 4], 1.0).expect("an admitted bilinear patch")
}

/// `P(u,v) = (u, v, 0.5 - (u-0.5)^2 - (v-0.5)^2)`: a curved unit-weight patch
/// whose restricted enclosure widths are strictly positive.
fn bump_patch() -> Patch {
    let a = [0.25_f64, -0.25, 0.25];
    let mut data = vec![[0.0_f64; 3]; 9];
    for i in 0..3 {
        for j in 0..3 {
            data[i * 3 + j] = [i as f64 / 2.0, j as f64 / 2.0, 0.5 - a[i] - a[j]];
        }
    }
    patch_from_nets(3, 3, data, vec![1.0; 9], 1.0).expect("an admitted bump patch")
}

fn cell(u0: f64, u1: f64, v0: f64, v1: f64) -> ParamCell {
    ParamCell {
        u_lo: u0,
        u_hi: u1,
        v_lo: v0,
        v_hi: v1,
    }
}

/// A bilinear unit-weight plane `x == x0` over the `y x z` rectangle.
fn x_plane_row(x0: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[x0, y0, z0], [x0, y1, z0]],
            vec![[x0, y0, z1], [x0, y1, z1]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

/// A bilinear unit-weight plane `z == z0` over the `x x y` rectangle.
fn z_plane_row(z0: f64, x0: f64, x1: f64, y0: f64, y1: f64) -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[x0, y0, z0], [x1, y0, z0]],
            vec![[x0, y1, z0], [x1, y1, z0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

const DIR_X: [f64; 3] = [1.0, 0.0, 0.0];
const SEED: u64 = 0x0000_4D4F_4E4F_3601;

// ---------------------------------------------------------------------------
// (i) The three miss classes classify correctly on a constructed sequence.
// ---------------------------------------------------------------------------

#[test]
fn miss_classes_classify_on_constructed_consults() {
    let patch = unit_patch();
    let first = cell(0.0, 0.5, 0.0, 1.0);
    let second = cell(0.5, 1.0, 0.0, 1.0);

    reset_net_memo_census();
    set_net_memo_enabled(true);
    let default_cap = net_memo_cap();
    set_net_memo_cap(1);
    with_net_memo(|| {
        // First touch of `first`: the entry is created (no waste).
        let _ = bd_bridge::membership::density_interval(&patch, &first);
        // A distinct cell meets the full cap: first-touch capped, then the
        // repeated consults of the same key are repeat-capped.
        let _ = bd_bridge::membership::density_interval(&patch, &second);
        let _ = bd_bridge::membership::density_interval(&patch, &second);
    });
    set_net_memo_cap(default_cap);

    let census = net_memo_census();
    assert!(
        census.miss_stored >= 1,
        "the created entry must classify as stored: {census:?}"
    );
    assert!(
        census.miss_first_capped >= 1,
        "the first capped touch must classify as first-capped: {census:?}"
    );
    assert!(
        census.miss_repeat_capped >= 1,
        "the repeated capped touch must classify as repeat-capped: {census:?}"
    );
    assert_eq!(
        census.miss_stored + census.miss_repeat_capped + census.miss_first_capped,
        census.misses,
        "every miss must be classified exactly once: {census:?}"
    );
}

// ---------------------------------------------------------------------------
// (ii) The shadow table is deterministic and bounded.
// ---------------------------------------------------------------------------

#[test]
fn shadow_table_is_deterministic_and_bounded() {
    let run = || {
        reset_net_memo_census();
        let patch = unit_patch();
        let first = cell(0.0, 0.5, 0.0, 1.0);
        let second = cell(0.5, 1.0, 0.0, 1.0);
        let default_cap = net_memo_cap();
        set_net_memo_cap(1);
        with_net_memo(|| {
            let _ = bd_bridge::membership::density_interval(&patch, &first);
            let _ = bd_bridge::membership::density_interval(&patch, &second);
            let _ = bd_bridge::membership::density_interval(&patch, &second);
        });
        set_net_memo_cap(default_cap);
        (net_memo_census(), net_memo_shadow_set_count())
    };

    let (first_census, first_count) = run();
    let (second_census, second_count) = run();
    assert_eq!(
        first_census, second_census,
        "the memo census must be deterministic across fresh runs"
    );
    assert_eq!(
        first_count, second_count,
        "the shadow set count must be deterministic across fresh runs"
    );
    assert!(first_count >= 1, "the capped keys must set a slot");
    assert!(
        first_count <= NET_MEMO_SHADOW_SLOTS as u64,
        "the shadow table is bounded by its fixed slot count"
    );
}

// ---------------------------------------------------------------------------
// (iii) The hull timers accumulate iff exclusions accumulate.
// ---------------------------------------------------------------------------

#[test]
fn hull_timers_accumulate_iff_exclusions() {
    // A patch the 3D scan would visit is discharged by the projected hull, so
    // the exclusion timer must be nonzero; `e` and `c` miss the ray.
    let rows = vec![
        x_plane_row(5.0, 0.0, 1.0, 0.0, 1.0),
        z_plane_row(0.0, 0.0, 1.0, 10.0, 11.0),
        x_plane_row(6.0, 10.0, 11.0, 0.0, 1.0),
    ];
    reset_cover_work_budget();
    reset_phase0_census();
    let _ = classify_point([0.5, 0.5, 0.5], DIR_X, &rows, SEED);
    let with_exclusions = phase0_census();
    assert!(
        with_exclusions.projected_hull_exclusions > 0,
        "the fixture must discharge patches: {with_exclusions:?}"
    );
    assert!(
        with_exclusions.hull_build_ns > 0,
        "the hull build timer must accumulate on a build"
    );
    assert!(
        with_exclusions.hull_exclusion_ns > 0,
        "the exclusion timer must accumulate with exclusions"
    );
    let diag = format_projected_hull_diag(&with_exclusions);
    assert!(diag.contains("hull_build_us="));
    assert!(diag.contains("hull_exclusion_us="));

    // The retained case: both patches survive, so the exclusion counter and
    // the exclusion timer stay exactly zero.
    let rows = vec![
        z_plane_row(0.0, 0.0, 1.0, 0.0, 1.0),
        z_plane_row(10.0, 0.0, 1.0, 0.0, 1.0),
    ];
    reset_cover_work_budget();
    reset_phase0_census();
    let _ = classify_point([0.5, 0.5, 5.0], [0.0, 0.0, 1.0], &rows, SEED);
    let without_exclusions = phase0_census();
    assert_eq!(
        without_exclusions.projected_hull_exclusions, 0,
        "no patch may be discharged here"
    );
    assert_eq!(
        without_exclusions.hull_exclusion_ns, 0,
        "the exclusion timer must be zero when nothing is excluded"
    );
}

// ---------------------------------------------------------------------------
// (iv) The width histogram buckets sum to the recorded sample count.
// ---------------------------------------------------------------------------

#[test]
fn width_histogram_buckets_sum_to_samples() {
    let patch = bump_patch();
    let u = bd_bridge::membership::Iv { lo: 0.3, hi: 0.7 };
    let v = bd_bridge::membership::Iv { lo: 0.2, hi: 0.8 };

    reset_local_eval_width_census();
    let _ = restricted_patch_range(&patch, u, v);
    let _ = restricted_patch_derivative_u(&patch, u, v);
    let census = local_eval_width_census();

    assert!(census.samples > 0, "the evaluations must record widths");
    let total: u64 = census.buckets.iter().sum();
    assert_eq!(
        total, census.samples,
        "every recorded width must land in exactly one bucket: {census:?}"
    );
    assert!(census.min.is_finite() && census.min >= 0.0);
    assert!(census.max >= census.min);
    let line = format_local_eval_width_diag(&census);
    assert!(line.starts_with("local_eval_width_diag"));
    assert!(line.contains("local_eval_width_samples="));
    assert!(line.contains("local_eval_width_mean="));
}

// ---------------------------------------------------------------------------
// (v) The cap knob: the env parse and the unset default.
// ---------------------------------------------------------------------------

#[test]
fn cap_knob_parses_and_defaults() {
    assert_eq!(parse_net_memo_cap_override(Some("7")), Some(7));
    assert_eq!(parse_net_memo_cap_override(Some(" 42 ")), Some(42));
    assert_eq!(parse_net_memo_cap_override(Some("0")), Some(0));
    assert_eq!(parse_net_memo_cap_override(Some("not-a-number")), None);
    assert_eq!(parse_net_memo_cap_override(None), None);

    // With the override unset (the test environment does not set it) the cap
    // is the landed default, bit-identical.
    reset_net_memo_env_cap();
    if std::env::var_os("LOOK_NET_MEMO_CAP").is_none() {
        let default_cap = net_memo_cap();
        assert_eq!(default_cap, NET_MEMO_DEFAULT_CAP);
        let saved = net_memo_cap();
        set_net_memo_cap(3);
        assert_eq!(net_memo_cap(), 3, "an explicit set still narrows the cap");
        set_net_memo_cap(saved);
    }
}

// ---------------------------------------------------------------------------
// (vi) The new diag emits are no-ops with the trace off.
// ---------------------------------------------------------------------------

#[test]
fn new_diags_are_no_ops_without_trace() {
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("pub fn emit_local_eval_width_summary()"),
        "the width diag must have a test-visible no-op emit"
    );
    assert!(
        source.contains("local_eval_width_diag local_eval_width_samples="),
        "the width diag line must be rendered"
    );
    assert_eq!(
        bd_bridge::membership::LOCAL_EVAL_WIDTH_BUCKETS,
        64,
        "the histogram spans the packet's 64 buckets"
    );

    // The landed `emit_net_memo_summary` pattern: the emit returns immediately
    // when the trace env is unset, so calling it must not panic and allocates
    // nothing beyond the guarded format.
    emit_local_eval_width_summary();
    bd_bridge::membership::emit_net_memo_summary();
}

// ---------------------------------------------------------------------------
// (vii) The instruments are deterministic across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn instruments_are_deterministic() {
    let patch = bump_patch();
    let u = bd_bridge::membership::Iv { lo: 0.25, hi: 0.75 };
    let v = bd_bridge::membership::Iv { lo: 0.0, hi: 1.0 };
    let width_run = || {
        reset_local_eval_width_census();
        let _ = restricted_patch_range(&patch, u, v);
        let _ = restricted_patch_derivative_u(&patch, u, v);
        local_eval_width_census()
    };
    assert_eq!(width_run(), width_run(), "the width census must repeat");

    let memo_run = || {
        reset_net_memo_census();
        let patch = unit_patch();
        let first = cell(0.0, 0.5, 0.0, 1.0);
        let second = cell(0.5, 1.0, 0.0, 1.0);
        let default_cap = net_memo_cap();
        set_net_memo_cap(2);
        with_net_memo(|| {
            let _ = bd_bridge::membership::density_interval(&patch, &first);
            let _ = bd_bridge::membership::density_interval(&patch, &second);
            let _ = bd_bridge::membership::density_interval(&patch, &second);
        });
        set_net_memo_cap(default_cap);
        net_memo_census()
    };
    assert_eq!(memo_run(), memo_run(), "the memo census must repeat");
}

// ---------------------------------------------------------------------------
// The fixture-level diag read (the booked corpus census is the door analogue).
// ---------------------------------------------------------------------------

#[test]
fn fixture_diags_render() {
    let census = net_memo_census();
    println!("{}", format_net_memo_diag(&census));
    println!(
        "{}",
        format_local_eval_width_diag(&local_eval_width_census())
    );
    assert!(format_net_memo_diag(&census).contains("net_memo_miss_stored="));
}
