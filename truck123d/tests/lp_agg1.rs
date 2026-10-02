//! LP-AGG-1 required suite — per-funnel-call summary lines.
//!
//! The packet adds one `funnel_diag` `LOOK_TRACE` line per funnel call (one
//! invocation of the per-funnel-call census entry `pair_projection_census`),
//! rolling up the landed row-level [`PairProjectionCensus`] counters at the
//! per-call grain. The line is append-only telemetry: no counter is recounted
//! and no verdict changes.
//!
//! The suite pins:
//!
//! * (i) a multi-op build emits one `funnel_diag` per call with ordinals
//!   `0..N-1`;
//! * (ii) the per-op sums equal the aggregate for every rendered field (the
//!   arithmetic-identity provenance check);
//! * (iii) the emission is LOOK_TRACE-gated, so an unarmed run is
//!   byte-identical;
//! * (iv) the roll-up is deterministic.
//!
//! `bd_bridge` is a private module of the `truck123d` library and
//! `pair_projection_census` carries the `#[cfg(not(test))]` atlas-leaf
//! dependency, so the suite (the LP-E5-PAIR-CENSUS-PAR / LP-DIAG-1 precedent)
//! drives the exact non-gated seam the production funnel call routes through
//! (`next_funnel_call_ordinal` + `format_funnel_diag` + `emit_funnel_diag`) and
//! pins the production wiring by source inspection.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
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

use std::collections::BTreeMap;

use bd_bridge::membership::{
    PairProjectionCensus, emit_funnel_diag, format_funnel_diag, next_funnel_call_ordinal,
    reset_funnel_call_ordinal,
};

// ---------------------------------------------------------------------------
// Fixtures: one synthetic funnel-call census with index-derived values so the
// arithmetic identity is exercised on distinct per-op numbers.
// ---------------------------------------------------------------------------

fn synthetic_census(op: usize) -> PairProjectionCensus {
    let mut seed_codes: BTreeMap<&'static str, usize> = BTreeMap::new();
    seed_codes.insert("boundary_nontransverse", 1 + op);
    if op > 0 {
        seed_codes.insert("seed_direction_unresolved", op);
    }
    PairProjectionCensus {
        rank_floor_minimum: f64::INFINITY,
        r_selected_over_r_minus: f64::INFINITY,
        candidate_pairs: 1 + op,
        hull_gate_exits: 2 + op,
        seed_certified_pairs: 3 + op,
        seed_no_curve_pairs: 4 + op,
        seed_refused_pairs: 5 + op,
        seed_micros: 100 + op as u64,
        projection_refused: 6 + op,
        seed_certified_curve_free_pairs: 7 + op,
        seed_codes,
        ..PairProjectionCensus::default()
    }
}

// ---------------------------------------------------------------------------
// Parsing: every rendered field is read back off the line so the suite checks
// the renderer and the counters, not a second copy of the format string.
// ---------------------------------------------------------------------------

fn token<'a>(line: &'a str, key: &str) -> &'a str {
    let prefix = format!("{key}=");
    for part in line.split(' ') {
        if let Some(value) = part.strip_prefix(prefix.as_str()) {
            return value;
        }
    }
    panic!("line `{line}` must carry `{key}=`");
}

fn number(line: &str, key: &str) -> u64 {
    match token(line, key).parse::<u64>() {
        Ok(value) => value,
        Err(_) => panic!("`{key}` must be an integer in `{line}`"),
    }
}

fn histogram(line: &str) -> BTreeMap<String, u64> {
    let mut codes = BTreeMap::new();
    let body = token(line, "refusal_codes");
    if body.is_empty() {
        return codes;
    }
    for entry in body.split(',') {
        let mut pair = entry.split('=');
        let code = pair.next().expect("histogram entry has a code");
        let count = pair.next().expect("histogram entry has a count");
        codes.insert(code.to_string(), count.parse::<u64>().expect("count"));
    }
    codes
}

fn op_of(line: &str) -> u64 {
    number(line, "op")
}

// ---------------------------------------------------------------------------
// (i) One funnel_diag per call, ordinals 0..N-1.
// ---------------------------------------------------------------------------

#[test]
fn one_funnel_diag_per_call_with_ordinals_0_to_n() {
    reset_funnel_call_ordinal();
    let ops = 5usize;
    let mut lines: Vec<String> = Vec::with_capacity(ops);
    for op in 0..ops {
        let census = synthetic_census(op);
        lines.push(emit_funnel_diag(&census));
    }

    assert_eq!(lines.len(), ops, "one funnel_diag line per funnel call");
    for (op, line) in lines.iter().enumerate() {
        assert!(
            line.starts_with(&format!("funnel_diag op={op} ")),
            "call {op} must render ordinal {op}: `{line}`"
        );
    }
    let ordinals: Vec<u64> = lines.iter().map(|line| op_of(line)).collect();
    assert_eq!(
        ordinals,
        (0..ops as u64).collect::<Vec<_>>(),
        "the funnel-call ordinal must be monotone 0..N-1"
    );

    // A reset restarts the run (the ordinal is per-run state, per the packet).
    reset_funnel_call_ordinal();
    assert_eq!(
        next_funnel_call_ordinal(),
        0,
        "a reset restarts the ordinal"
    );
}

// ---------------------------------------------------------------------------
// (ii) Per-op sums equal the aggregate for every rendered field.
// ---------------------------------------------------------------------------

#[test]
fn per_op_sums_equal_the_door_aggregate() {
    reset_funnel_call_ordinal();
    let ops = 6usize;
    let censuses: Vec<PairProjectionCensus> = (0..ops).map(synthetic_census).collect();
    let lines: Vec<String> = censuses.iter().map(emit_funnel_diag).collect();

    // The per-op sums, read back off the rendered lines.
    let mut summed_candidates = 0u64;
    let mut summed_hull = 0u64;
    let mut summed_certified = 0u64;
    let mut summed_certified_empty = 0u64;
    let mut summed_refused = 0u64;
    let mut summed_seed_us = 0u64;
    let mut summed_projection_refused = 0u64;
    let mut summed_curve_free = 0u64;
    let mut summed_codes: BTreeMap<String, u64> = BTreeMap::new();
    for line in &lines {
        summed_candidates += number(line, "candidates");
        summed_hull += number(line, "hull_excluded");
        summed_certified += number(line, "seed_certified");
        summed_certified_empty += number(line, "seed_certified_empty");
        summed_refused += number(line, "seed_refused");
        summed_seed_us += number(line, "seed_us");
        summed_projection_refused += number(line, "projection_refused");
        summed_curve_free += number(line, "certified_curve_free");
        for (code, count) in histogram(line) {
            *summed_codes.entry(code).or_insert(0) += count;
        }
    }

    // The door aggregate: the field-wise sum of the per-op counters.
    let mut agg_codes: BTreeMap<String, u64> = BTreeMap::new();
    let mut agg = [0u64; 8];
    for census in &censuses {
        agg[0] += census.candidate_pairs as u64;
        agg[1] += census.hull_gate_exits as u64;
        agg[2] += census.seed_certified_pairs as u64;
        agg[3] += census.seed_no_curve_pairs as u64;
        agg[4] += census.seed_refused_pairs as u64;
        agg[5] += census.seed_micros;
        agg[6] += census.projection_refused as u64;
        agg[7] += census.seed_certified_curve_free_pairs as u64;
        for (code, count) in &census.seed_codes {
            *agg_codes.entry((*code).to_string()).or_insert(0) += *count as u64;
        }
    }

    assert_eq!(summed_candidates, agg[0], "candidates identity");
    assert_eq!(summed_hull, agg[1], "hull_excluded identity");
    assert_eq!(summed_certified, agg[2], "seed_certified identity");
    assert_eq!(summed_certified_empty, agg[3], "empty identity");
    assert_eq!(summed_refused, agg[4], "seed_refused identity");
    assert_eq!(summed_seed_us, agg[5], "seed_us identity");
    assert_eq!(summed_projection_refused, agg[6], "projection identity");
    assert_eq!(summed_curve_free, agg[7], "curve_free identity");
    assert_eq!(summed_codes, agg_codes, "refusal_codes identity");
}

// ---------------------------------------------------------------------------
// (iii) The emission is LOOK_TRACE-gated and the key order is the packet's.
// ---------------------------------------------------------------------------

#[test]
fn funnel_diag_renders_the_exact_key_order() {
    let census = PairProjectionCensus {
        candidate_pairs: 12,
        hull_gate_exits: 3,
        seed_certified_pairs: 4,
        seed_no_curve_pairs: 1,
        seed_refused_pairs: 2,
        seed_micros: 99,
        projection_refused: 5,
        seed_certified_curve_free_pairs: 1,
        seed_codes: [("boundary_nontransverse", 2)].into_iter().collect(),
        ..PairProjectionCensus::default()
    };
    assert_eq!(
        format_funnel_diag(0, &census),
        "funnel_diag op=0 candidates=12 hull_excluded=3 seed_certified=4 seed_certified_empty=1 seed_refused=2 refusal_codes=boundary_nontransverse=2 seed_us=99 projection_refused=5 certified_curve_free=1"
    );
}

#[test]
fn funnel_emission_is_trace_guarded() {
    let source = include_str!("../src/bd_bridge.rs");

    // The exact packet line: keys and order.
    let expected = "funnel_diag op={ordinal} candidates={} hull_excluded={} \
        seed_certified={} seed_certified_empty={} seed_refused={} \
        refusal_codes={} seed_us={} projection_refused={} \
        certified_curve_free={}";
    assert!(
        source.contains(expected),
        "the packet's keys/order must be present"
    );

    // The seam emits through the landed LOOK_TRACE-gated trace helper.
    assert!(
        source.contains("let line = format_funnel_diag(ordinal, census);"),
        "the seam renders the roll-up line"
    );
    assert!(
        source.contains("super::look_trace(&line);"),
        "the seam emits only through look_trace"
    );
    assert!(
        source.contains("if std::env::var_os(\"LOOK_TRACE\").is_some() {"),
        "the trace helper is LOOK_TRACE-gated, so the unarmed run emits nothing"
    );

    // The production funnel call routes through the seam at its end (and on
    // the defensive parse-failure return), so one line is emitted per call.
    assert!(source.contains("pub fn pair_projection_census(a: &[VolumeRow], b: &[VolumeRow])"));
    assert!(source.contains("let _ = emit_funnel_diag(&census);"));
    assert!(source.contains("let _ = emit_funnel_diag(&empty);"));

    // The ordinal is the packet's monotone per-run counter.
    assert!(source.contains("pub fn next_funnel_call_ordinal() -> u64"));
    assert!(source.contains("static FUNNEL_CALL_ORDINAL: Cell<u64>"));

    // The production call site stays inside the LOOK_TRACE block, so with the
    // trace unset the funnel census (and its roll-up) never runs.
    assert!(
        source.contains("let census = pair_projection_census(a, b);"),
        "the funnel call site is present"
    );
}

// ---------------------------------------------------------------------------
// (iv) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn funnel_diag_is_deterministic() {
    let build = || {
        reset_funnel_call_ordinal();
        (0..4)
            .map(|op| emit_funnel_diag(&synthetic_census(op)))
            .collect::<Vec<String>>()
    };
    let first = build();
    let second = build();
    assert_eq!(first, second, "the roll-up sequence is deterministic");
    assert_eq!(
        first.iter().map(|line| op_of(line)).collect::<Vec<_>>(),
        vec![0, 1, 2, 3],
        "each run restarts the ordinal at zero"
    );

    // The formatter itself is a pure function of (ordinal, census).
    let census = synthetic_census(2);
    assert_eq!(
        format_funnel_diag(9, &census),
        format_funnel_diag(9, &census)
    );
}
