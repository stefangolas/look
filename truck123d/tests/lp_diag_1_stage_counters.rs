//! LP-DIAG-1-STAGE-COUNTERS required suite — the per-stage wall-clock census
//! trace.
//!
//! The packet is measurement only: the pair census emits `stage_*` begin/end
//! trace lines with monotonic microsecond stamps, every `seed_diag` line
//! (certified or refused) carries `elapsed_us`, the final `trace_projection`
//! line folds in `seed_us` / `projection_us` / `stitch_us` plus the
//! certified-vs-refused seed split and the runtime prune-consult count, and the
//! landed 20.4 counters render byte-identically.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-ADM-2P / 2N2 / 2N3 precedent).

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
    pub use crate::atlas_tangent_tube::characteristic;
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
    STAGE_ORDER, SeedDiag, StageTiming, TimedSeedDiag, format_seed_codes, format_seed_diag,
    format_seed_diag_with_elapsed, format_stage_timing, seed_refusal_histogram,
};

// ---------------------------------------------------------------------------
// (a) A synthetic census emits every stage begin/end line, monotonically.
// ---------------------------------------------------------------------------

#[test]
fn synthetic_census_emits_every_stage_boundary_monotonically() {
    let mut timings: Vec<StageTiming> = Vec::new();
    let mut clock = 0u64;
    for name in STAGE_ORDER {
        let begin_us = clock;
        clock += 7;
        timings.push(StageTiming {
            name,
            begin_us,
            end_us: clock,
        });
    }

    let lines: Vec<String> = timings.iter().map(format_stage_timing).collect();
    assert_eq!(
        lines.len(),
        STAGE_ORDER.len(),
        "every canonical stage emits"
    );
    for (line, name) in lines.iter().zip(STAGE_ORDER.iter()) {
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
    for window in timings.windows(2) {
        assert!(
            window[0].end_us <= window[1].begin_us,
            "stage stamps must be monotonic: {:?}",
            window
        );
    }

    // A stage that does not run is an equal-stamp boundary with elapsed 0.
    let idle = StageTiming {
        name: "stage_projection_begin",
        begin_us: 41,
        end_us: 41,
    };
    assert_eq!(idle.elapsed_us(), 0);
    assert!(format_stage_timing(&idle).contains("elapsed_us=0"));
}

// ---------------------------------------------------------------------------
// (b) One certified and one refused seed pair each render `elapsed_us`.
// ---------------------------------------------------------------------------

#[test]
fn certified_and_refused_seed_pairs_carry_elapsed() {
    let certified = TimedSeedDiag {
        diag: SeedDiag {
            candidate: 3,
            code: "certified",
            directions: 0,
            proposals: 0,
            accepts: 0,
        },
        elapsed_us: 1234,
    };
    let refused = TimedSeedDiag {
        diag: SeedDiag {
            candidate: 7,
            code: "pair_rank_floor_failed",
            directions: 3,
            proposals: 0,
            accepts: 0,
        },
        elapsed_us: 4321,
    };

    let certified_line = format_seed_diag_with_elapsed(&certified);
    let refused_line = format_seed_diag_with_elapsed(&refused);
    assert!(certified_line.starts_with("seed_diag candidate=3 code=certified "));
    assert!(certified_line.ends_with("elapsed_us=1234"));
    assert!(refused_line.starts_with("seed_diag candidate=7 code=pair_rank_floor_failed "));
    assert!(refused_line.ends_with("elapsed_us=4321"));

    // Both diag lines are distinct and both carry the certified/refused code.
    assert_ne!(certified_line, refused_line);
    assert!(certified_line.contains("code=certified"));
    assert!(refused_line.contains("code=pair_rank_floor_failed"));
}

// ---------------------------------------------------------------------------
// (c) The aggregate fields land on the `trace_projection` line.
// ---------------------------------------------------------------------------

#[test]
fn aggregate_fields_land_on_the_trace_projection_line() {
    let source = include_str!("../src/bd_bridge.rs");
    let line = source
        .lines()
        .find(|line| line.contains("trace_projection candidate_pairs="))
        .expect("the trace_projection format string must be present");
    for field in [
        "tube_us={}",
        "seed_us={}",
        "projection_us={}",
        "stitch_us={}",
        "seed_certified_pairs={}",
        "seed_refused_pairs={}",
        "seed_elapsed_us_certified_total={}",
        "seed_elapsed_us_refused_total={}",
        "seed_prune_consults={}",
    ] {
        assert!(
            line.contains(field),
            "trace_projection must carry `{field}`"
        );
    }
    // The census emits every canonical stage boundary and the timed diag
    // renderer, and it counts both certified and refused seed diags.
    for name in STAGE_ORDER {
        assert!(source.contains(name), "the census must emit `{name}`");
    }
    assert!(source.contains("format_seed_diag_with_elapsed"));
    assert!(source.contains("code: \"certified\""));
    assert!(source.contains("seed_prune_consults"));
}

// ---------------------------------------------------------------------------
// (d) The landed seed counters render byte-identically (no behavior change).
// ---------------------------------------------------------------------------

#[test]
fn landed_seed_counters_render_byte_identically() {
    let diag = SeedDiag {
        candidate: 7,
        code: "pair_rank_floor_failed",
        directions: 3,
        proposals: 0,
        accepts: 0,
    };
    assert_eq!(
        format_seed_diag(&diag),
        "seed_diag candidate=7 code=pair_rank_floor_failed directions=3 proposals=0 accepts=0"
    );
    assert_eq!(
        format_seed_diag_with_elapsed(&TimedSeedDiag {
            diag,
            elapsed_us: 0,
        }),
        "seed_diag candidate=7 code=pair_rank_floor_failed directions=3 proposals=0 accepts=0 elapsed_us=0"
    );

    let histogram = seed_refusal_histogram(&["pair_rank_floor_failed", "boundary_nontransverse"]);
    assert_eq!(
        format_seed_codes(&histogram),
        "boundary_nontransverse=1,pair_rank_floor_failed=1"
    );
}
