//! LP-PAR-ENV-1 Part B required suite -- the envelope attribution census.
//!
//! Every `Refusal::UnsupportedEnvelope` construction site routes through the
//! `envelope_refuse!` macro, which records a LOOK_TRACE-gated `envelope_refuse`
//! line and folds the case into a thread-local `EnvelopeCensus`. The census is
//! rendered on the `envelope_diag` line at the bd_facts end-of-run dump. With
//! `LOOK_TRACE` unset nothing is counted and no line is emitted.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-TOPO-PAR-1
//! precedent). Env mutation is process-global, so all env-touching assertions
//! live in one test.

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

use bd_bridge::membership::BooleanVolumeRefusal;
use bd_bridge::{
    boolean_volume_refusal_to_refusal, envelope_case_key, envelope_census, format_envelope_diag,
    reset_envelope_census,
};

// ---------------------------------------------------------------------------
// (ii)/(iii) The census is trace-gated, counts per case/site, and is
// deterministic when the refusals fire.
// ---------------------------------------------------------------------------

#[test]
fn envelope_census_is_trace_gated_and_renders_per_case_counts() {
    // (iii) LOOK_TRACE unset: zero overhead, zero lines, zero counters.
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    reset_envelope_census();
    let _ = boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::RationalWeights);
    let _ = boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::NonRegularPatch);
    let off = envelope_census();
    assert_eq!(off.total, 0, "no counter moves with the trace off");
    assert!(off.per_case.is_empty());
    assert!(off.sites.is_empty());

    // (i)/(ii) LOOK_TRACE on: the production envelope sites fire and the
    // census names the cases with real site tokens.
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    reset_envelope_census();
    let mapped_a = boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::RationalWeights);
    let mapped_b = boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::NonRegularPatch);
    assert!(
        matches!(
            mapped_a,
            truck_base::evidence::Refusal::UnsupportedEnvelope(_)
        ),
        "the marshalling still returns the typed envelope refusal"
    );
    assert!(
        matches!(
            mapped_b,
            truck_base::evidence::Refusal::UnsupportedEnvelope(_)
        ),
        "the marshalling still returns the typed envelope refusal"
    );
    let on = envelope_census();
    assert_eq!(on.total, 2, "both refusals are counted");
    assert_eq!(
        on.per_case.get(&envelope_case_key(
            truck_base::evidence::EnvelopeCase::NonPositiveNurbsWeight
        )),
        Some(&1)
    );
    assert_eq!(
        on.per_case.get(&envelope_case_key(
            truck_base::evidence::EnvelopeCase::NonCanonicalCarrier
        )),
        Some(&1)
    );
    assert_eq!(on.sites.len(), 2, "two distinct construction sites fired");
    let line = format_envelope_diag(&on);
    assert!(line.starts_with("envelope_diag "), "got {line}");
    assert!(line.contains("total=2"), "got {line}");
    assert!(line.contains("NonPositiveNurbsWeight=1"), "got {line}");
    assert!(line.contains("NonCanonicalCarrier=1"), "got {line}");
    assert!(line.contains("sites=["), "got {line}");

    // (iv) determinism: an identical run renders the identical census line.
    reset_envelope_census();
    let _ = boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::RationalWeights);
    let _ = boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::NonRegularPatch);
    let again = envelope_census();
    assert_eq!(
        format_envelope_diag(&on),
        format_envelope_diag(&again),
        "the envelope_diag rendering is deterministic"
    );

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}

// ---------------------------------------------------------------------------
// The production sites are instrumented and the dump renders the census.
// ---------------------------------------------------------------------------

#[test]
fn envelope_sites_and_dump_are_wired() {
    let source = include_str!("../src/bd_bridge.rs");
    for present in [
        "macro_rules! envelope_refuse",
        "record_envelope_refusal(concat!(file!(), \":\", line!()), *case, $detail)",
        "pub struct EnvelopeCensus",
        "pub fn emit_envelope_summary(",
        "envelope_diag total={} cases=[{}] sites=[{}]",
        "emit_envelope_summary();",
    ] {
        assert!(
            source.contains(present),
            "the LP-PAR-ENV-1 Part B wiring `{present}` must appear in bd_bridge"
        );
    }
    // Every construction form the packet enumerates now routes through the
    // instrumented macro (the one remaining literal is the match pattern).
    assert!(source.contains("envelope_refuse!"));
    assert!(source.contains("Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier)"));
    assert!(
        source.contains("Refusal::UnsupportedEnvelope(EnvelopeCase::ContactReductionDeferred)")
    );
    assert!(source.contains("Refusal::UnsupportedEnvelope(EnvelopeCase::NonPositiveNurbsWeight)"));
}
