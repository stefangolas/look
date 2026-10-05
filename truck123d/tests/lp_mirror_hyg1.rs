//! LP-MIRROR-HYG-1 required suite -- the mirror-hygiene packet.
//!
//! Part A (trap 13): the bd_facts end-of-run summaries (`emit_envelope_summary`,
//! the `loft_refuse_diag` aggregate, `emit_net_memo_summary` and the sibling
//! `emit_*` families) are extracted into one ordered helper
//! [`bd_bridge::emit_end_of_run_summaries`] and rendered on the door-level
//! refusal return paths too, so a run that REFUSES still carries its terminal
//! census lines.
//!
//! Part B: the `soundness`/`certified_root_cofactor_zero` doc wording is
//! restated by LP-CERT-FIXTURE-1 (strict Krawczyk inclusion plus the regularity
//! corollary proves `rank DF = 3` at the certified root; the marker is the
//! FLOAT point cofactor test collapsing, not a certificate contradiction), with
//! the marker VALUE string left byte-identical.
//!
//! Part C: the counter-mirror audit -- every counter in the swept census
//! structs is accounted rendered (a render token exists) or named as a
//! vocabulary gap. The two landed mirrors are `slab_rejected_other` and
//! `steps` on the `trace_projection` line.
//!
//! `bd_bridge` is a private module of `truck123d`, so the suite compiles the
//! module tree with `#[path]` (the LP-ENV-1 precedent). `LOOK_TRACE` mutation is
//! process-global, so every env-touching assertion lives in one test.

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
    boolean_volume_refusal_to_refusal, capture_end_of_run_summaries, emit_end_of_run_summaries,
    envelope_census, reset_envelope_census, reset_loft_refuse_census,
};

// ---------------------------------------------------------------------------
// (i)/(v)/(vi) The refusal path renders the summaries; trace off is a no-op;
// the rendering is deterministic.
// ---------------------------------------------------------------------------

#[test]
fn refusal_path_renders_the_end_of_run_summaries() {
    let bd_source = include_str!("../src/bd_bridge.rs");
    let summary_body = function_body(bd_source, "pub fn emit_end_of_run_summaries()");
    assert!(
        summary_body.contains("emit_envelope_summary()"),
        "the envelope summary is part of the end-of-run set"
    );

    // (v) LOOK_TRACE unset: the refusal path records nothing and emits nothing.
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    reset_envelope_census();
    reset_loft_refuse_census();
    let _ = boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::NonRegularPatch);
    assert_eq!(
        envelope_census().total,
        0,
        "no counter moves with the trace off"
    );
    assert!(
        capture_end_of_run_summaries().is_empty(),
        "the refusal path is a strict no-op with the trace off"
    );

    // (i) LOOK_TRACE on: a refusal records the envelope census and the refusal
    // path renders `envelope_diag` with the refusal-site attribution.
    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    reset_envelope_census();
    reset_loft_refuse_census();
    let _ = boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::NonRegularPatch);
    assert_eq!(
        envelope_census().total,
        1,
        "the refusal recorded exactly one envelope site"
    );
    let refusal_lines = capture_end_of_run_summaries();
    let envelope_line = refusal_lines
        .iter()
        .find(|line| line.starts_with("envelope_diag "))
        .unwrap_or_else(|| {
            panic!("the refusal path must render envelope_diag; got {refusal_lines:?}")
        });
    assert!(
        envelope_line.contains("total=1"),
        "the refusal-site attribution carries the count: {envelope_line}"
    );
    assert!(
        envelope_line.contains("NonCanonicalCarrier=1"),
        "the refusal case is named: {envelope_line}"
    );
    assert!(
        envelope_line.contains("sites=["),
        "the refusal site is named: {envelope_line}"
    );

    // (vi) determinism: an identical refusing run renders the identical lines.
    reset_envelope_census();
    reset_loft_refuse_census();
    let _ = boolean_volume_refusal_to_refusal(BooleanVolumeRefusal::NonRegularPatch);
    let again = capture_end_of_run_summaries();
    assert_eq!(
        refusal_lines, again,
        "the refusal-path rendering is deterministic"
    );

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}

// ---------------------------------------------------------------------------
// (ii) The summaries render in the same stable order on the refusal path as at
// end-of-run: both call sites share the one ordered helper.
// ---------------------------------------------------------------------------

#[test]
fn the_summaries_render_in_one_stable_order() {
    let bd_source = include_str!("../src/bd_bridge.rs");
    let body = function_body(bd_source, "pub fn emit_end_of_run_summaries()");
    let order = [
        "emit_membership_emit_summary",
        "emit_membership_escalation_summary",
        "emit_cover_work_summary",
        "emit_phase0_summary",
        "emit_local_eval_width_summary",
        "emit_region_witness_summary",
        "emit_arc_atlas_summary",
        "emit_flux_reduction_summary",
        "emit_net_memo_summary",
        "emit_cand_inherit_summary",
        "emit_envelope_summary",
        "emit_loft_refuse_summary",
    ];
    let mut cursor = 0usize;
    for name in order {
        let at = body[cursor..]
            .find(name)
            .unwrap_or_else(|| panic!("`{name}` missing from the end-of-run helper"));
        cursor += at + name.len();
    }

    // The normal end-of-run dump and both door-level refusal paths call the one
    // helper, so the refusal order cannot drift from the end-of-run order.
    assert!(
        bd_source.contains("emit_end_of_run_summaries();"),
        "the shared helper is called from the bridge doors"
    );
    for door in ["pub fn bd_facts", "pub fn bd_stl", "pub fn bd_glb"] {
        let door_body = function_body(bd_source, door);
        assert!(
            door_body.contains("emit_end_of_run_summaries();"),
            "`{door}` must render the shared end-of-run summaries"
        );
    }
}

// ---------------------------------------------------------------------------
// (iii) The soundness-marker wording is restated and the marker VALUE string
// is byte-identical (source-pinned; the behavior stays pinned by the landed
// `lp_slab_chain1::the_lying_certificate_escalates_certified_root_cofactor_zero`).
// ---------------------------------------------------------------------------

#[test]
fn soundness_marker_wording_is_restated_and_value_pinned() {
    let tube = include_str!("../src/atlas/tangent_tube.rs");

    // The marker value is byte-identical everywhere it is matched: the field is
    // public and the certified entry sets exactly this literal.
    assert!(
        tube.contains("pub soundness: Option<&'static str>"),
        "the soundness field is public"
    );
    assert!(
        tube.contains("outcome.soundness = Some(\"certified_root_cofactor_zero\");"),
        "the marker assignment must stay byte-identical"
    );
    assert!(
        tube.contains("`soundness = Some(\"certified_root_cofactor_zero\")`"),
        "the doc marker literal must stay byte-identical"
    );

    // The corrected prose (LP-CERT-FIXTURE-1): strict Krawczyk inclusion plus
    // the regularity corollary (Neumaier 1990; Rump 1983) proves `rank DF = 3`
    // at the certified root, so a `zero_norm` is the FLOAT point test
    // collapsing a genuinely nonzero minor -- not a certificate contradiction
    // and not a proven tangency.
    assert!(
        !tube.contains("contradicts the certificate's rank assertion"),
        "the wrong 'contradicts the certificate' wording must be gone"
    );
    assert!(
        !tube.contains("rank of the PINNED system, not `rank DF = 3`"),
        "the incorrect pinned-rank hedge must be gone"
    );
    assert!(
        tube.contains("Neumaier 1990; Rump 1983"),
        "the certificate's rank proof must cite the regularity corollary"
    );
    assert!(
        tube.contains("float test (four `det3`"),
        "the marker must be attributed to the float cofactor test"
    );
}

// ---------------------------------------------------------------------------
// (iv) The Part C audit table cites a render site for every counter in the
// swept census structs. The two landed mirrors are pinned here too.
// ---------------------------------------------------------------------------

#[test]
fn counter_mirror_audit_cites_a_render_site() {
    let bd = include_str!("../src/bd_bridge.rs");

    // One render token per swept struct family (the aggregate emitters).
    let rendered = [
        // MembershipEmitCounters
        "membership_us_total={}",
        "membership_invocations={}",
        "emit_us_total={}",
        "membership_cells_certified={}",
        // MembershipEscalationCensus
        "membership_escalation_rung1_used={}",
        "membership_escalation_rung2_used={}",
        "membership_escalation_rung3_used={}",
        "membership_escalation_exhausted={}",
        // CoverWorkBudgetCensus
        "cover_work_requested={}",
        "cover_work_granted={}",
        "cover_work_spent={}",
        "cover_work_budget_exhausted={}",
        // Phase0Census / projected-hull
        "cover_us={}",
        "classify_point_us={}",
        "projected_hull_builds={}",
        "hull_build_us={}",
        // LocalEvalWidthCensus
        "local_eval_width_samples={}",
        "local_eval_width_mean=",
        "local_eval_width_min=",
        "local_eval_width_max=",
        // RegionWitnessCensus
        "witness_calls_total={}",
        "regions={}",
        "propagated_labels={}",
        "per_cell_fallback_calls={}",
        // FluxReductionCensus
        "contact_cell_count={}",
        "integration_work_units={}",
        // NetMemoCensus
        "net_memo_hits={}",
        "net_memo_misses={}",
        "net_memo_entries={}",
        "net_memo_capped={}",
        "net_memo_depth={}",
        // CandInheritCensus
        "cand_live_root_total={}",
        "cand_scans_saved={}",
        "cand_consults_skipped_clear={}",
        // EnvelopeCensus
        "envelope_diag total={} cases=[{}] sites=[{}]",
        // LoftRefuseCensus
        "loft_refuse_diag total={total} reasons=[{reasons}] shapes=[{shapes}]",
        // PairTubeCensus -> PairProjectionCensus (the two landed mirrors)
        "slab_rejected_other={}",
        "steps={}",
    ];
    for token in rendered {
        assert!(
            bd.contains(token),
            "the audit table's render token `{token}` must appear in bd_bridge"
        );
    }

    // Named vocabulary gaps (recorded in RESULT.json, never silent):
    //   * MembershipEscalationCensus.records -- a bounded Vec<record> of the
    //     escalation cases; rendering it is a per-run record dump design
    //     decision, not a scalar mirror.
    //   * PairProjectionCensus.contraction_steps -- a per-pair-immediate line
    //     already exists (`format_contraction_diag`); the door aggregate is not
    //     rendered.
    // The scalar mirrors below are landed, so the remaining counters reach a
    // reader.
    assert!(
        bd.contains("pub slab_rejected_other: usize"),
        "the slab_rejected_other mirror is landed on the door struct"
    );
    assert!(
        bd.contains("pub steps: usize"),
        "the steps mirror is landed on the door struct"
    );
}

// ---------------------------------------------------------------------------
// Source helper: the body text of one function(signature prefix), up to the
// closing brace at column 0.
// ---------------------------------------------------------------------------

fn function_body<'a>(source: &'a str, signature: &str) -> &'a str {
    let start = source
        .find(signature)
        .unwrap_or_else(|| panic!("signature `{signature}` not found"));
    let rest = &source[start..];
    let end = rest.find("\n}").map(|i| i + 2).unwrap_or(rest.len());
    &rest[..end]
}
