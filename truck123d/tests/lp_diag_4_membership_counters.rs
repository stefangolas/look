//! LP-DIAG-4-MEMBERSHIP-EMIT-COUNTERS required suite — the membership and emit
//! stage counters.
//!
//! The packet is measurement only. It adds the DIAG-1-style stage boundaries
//! downstream of the pair census: `stage_membership_begin/end` around the
//! boolean-volume membership funnel entry (`certify_boolean_volume*`, once per
//! boolean node) and `stage_emit_begin/end` around the tessellation/mesh write
//! (`bd_stl`). The run-level counters (`membership_us_total`,
//! `membership_invocations`, `emit_us_total`, `membership_cells_certified`)
//! aggregate the per-invocation pairs. Everything is `LOOK_TRACE` stderr only;
//! the production path is byte-identical.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-DIAG-1 / LP-DIAG-3 precedent).

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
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
    MEMBERSHIP_EMIT_STAGE_ORDER, MembershipEmitCounters, StageTiming, format_stage_timing,
    membership_emit_counters, membership_emit_now_us, record_emit_stage, record_membership_stage,
    reset_membership_emit_counters,
};

// ---------------------------------------------------------------------------
// (a) A synthetic boolean run emits membership and emit stage pairs with
//     monotonic timestamps and folds them into the run-level counters.
// ---------------------------------------------------------------------------

#[test]
fn synthetic_boolean_run_emits_membership_and_emit_stage_pairs_monotonically() {
    reset_membership_emit_counters();

    // The membership funnel invocation (per boolean node) then the emit
    // invocation (the bd_stl mesh write), each stamped against the same run
    // clock so the emitted sequence is monotonic.
    let membership_begin = membership_emit_now_us();
    let membership_end = membership_emit_now_us();
    record_membership_stage(membership_end - membership_begin, 3);
    let emit_begin = membership_emit_now_us();
    let emit_end = membership_emit_now_us();
    record_emit_stage(emit_end - emit_begin);

    let stamps = [
        (MEMBERSHIP_EMIT_STAGE_ORDER[0], membership_begin),
        (MEMBERSHIP_EMIT_STAGE_ORDER[1], membership_end),
        (MEMBERSHIP_EMIT_STAGE_ORDER[2], emit_begin),
        (MEMBERSHIP_EMIT_STAGE_ORDER[3], emit_end),
    ];
    for (name, stamp) in stamps {
        let timing = StageTiming {
            name,
            begin_us: stamp,
            end_us: stamp,
        };
        let line = format_stage_timing(&timing);
        assert!(
            line.starts_with(name),
            "line `{line}` must start with `{name}`"
        );
        assert!(line.contains("begin_us="), "line `{line}` carries begin_us");
        assert!(line.contains("end_us="), "line `{line}` carries end_us");
        assert!(
            line.contains("elapsed_us="),
            "line `{line}` carries elapsed_us"
        );
    }
    for window in stamps.windows(2) {
        assert!(
            window[0].1 <= window[1].1,
            "stage stamps must be monotonic: {:?}",
            window
        );
    }

    let counters = membership_emit_counters();
    assert_eq!(counters.membership_invocations, 1);
    assert_eq!(counters.membership_cells_certified, 3);
    assert!(counters.membership_us_total <= membership_end);
    assert!(counters.emit_us_total <= emit_end);
}

// ---------------------------------------------------------------------------
// (b) The counters are LOOK_TRACE-gated: the off path touches nothing.
// ---------------------------------------------------------------------------

#[test]
fn look_trace_off_path_touches_no_counter() {
    // A fresh run starts at the zero aggregate.
    reset_membership_emit_counters();
    assert_eq!(
        membership_emit_counters(),
        MembershipEmitCounters::default()
    );

    // The source gates both stage sites on LOOK_TRACE: the membership wrapper
    // returns the impl directly with the trace off, and bd_stl only emits and
    // records when `emit_armed`.
    let source = include_str!("../src/bd_bridge.rs");
    assert!(source.contains("fn certify_boolean_volume_staged("));
    assert!(source.contains("if std::env::var_os(\"LOOK_TRACE\").is_none() {"));
    assert!(source.contains("let emit_armed = std::env::var_os(\"LOOK_TRACE\").is_some();"));
    for name in MEMBERSHIP_EMIT_STAGE_ORDER {
        assert!(source.contains(name), "the source must emit `{name}`");
    }
    assert!(source.contains("record_membership_stage("));
    assert!(source.contains("record_emit_stage("));
    assert!(source.contains("membership_emit_diag membership_us_total="));
}

// ---------------------------------------------------------------------------
// (c) Determinism x2: the aggregate and its rendering are byte-identical.
// ---------------------------------------------------------------------------

#[test]
fn run_level_counters_are_deterministic() {
    reset_membership_emit_counters();
    record_membership_stage(10, 2);
    record_emit_stage(5);
    let first = membership_emit_counters();

    reset_membership_emit_counters();
    record_membership_stage(10, 2);
    record_emit_stage(5);
    let second = membership_emit_counters();

    assert_eq!(first, second);
    assert_eq!(first.format(), second.format());
    assert_eq!(
        first.format(),
        "membership_emit_diag membership_us_total=10 membership_invocations=1 emit_us_total=5 membership_cells_certified=2"
    );
}
