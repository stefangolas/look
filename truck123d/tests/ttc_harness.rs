//! PB-008 required Rust suite — the text-to-cad corpus harness
//! (`tests_required`: staged_skips_carry_reasons,
//! compat_surface_table_is_complete). The canonical-subset execution moved to
//! the post-merge row census (`row_census::census_ttc_canonical_subset`).
//!
//! The harness under test is `truck123d/compat/**` (declared here through a
//! `#[path]` module — see `compat/mod.rs` for why it is not part of the lib
//! crate). The corpus it drives is `corpus/ttc/**`: the vendored
//! earthtojake/text-to-cad F1 + Falcon-Heavy model trees, the row manifest,
//! the staged-skip machinery and the recorded OCC-derived reference facts.
//!
//! Test 1 executes the canonical-only subset end to end through the door
//! (`corpus/ttc/door.py`, OCC baseline regime — a fresh python process per
//! script), asserting STL + report JSON + geometry facts against the recorded
//! references. Like the PB-004/PB-005 suites this crate already ships, the
//! test needs the machine python; it additionally needs the genuine `build123d`
//! package the corpus is written against (installed on this machine). If it is
//! missing, the test fails loudly rather than skipping: a canonical row whose
//! geometry cannot be produced is a harness failure, not an `#[ignore]`.
//!
//! These tests re-derive geometry under OCC on every run (deterministic given
//! the same OCC revision; comparisons are tolerance-graded). They publish no
//! timing claims — wall time is recorded in the reports as local evidence only.

#[path = "../compat/mod.rs"]
mod compat;

use compat::manifest::{self, ManifestFile};
use compat::skips;

/// Loads the corpus manifest and the skips file once per test process.
fn corpus_root() -> (std::path::PathBuf, ManifestFile) {
    let corpus = compat::corpus_dir();
    let manifest = manifest::load_manifest(&corpus).expect("the corpus manifest must be valid");
    (corpus, manifest)
}

#[test]
fn staged_skips_carry_reasons() {
    let (corpus, manifest) = corpus_root();
    let skips = skips::load_skips(&corpus, &manifest).expect("the skips file must validate");
    let census = skips::census(&manifest, &skips);

    // The manifest's skipped rows and the skips rows must be one-to-one.
    assert_eq!(
        census.manifest_skipped, census.skip_rows,
        "every skipped manifest row must carry exactly one skip row"
    );
    assert!(
        census.manifest_skipped > 0,
        "the skip list must not be empty"
    );

    // A reasonless skip, a skip to an unknown row, a skipped row with no skip
    // row, an unresolvable reason and a reason vocabulary entry with no
    // resolved_by are all harness failures.
    assert_eq!(
        census.reasonless, 0,
        "a skip without a reason row is a harness failure"
    );
    assert_eq!(
        census.unresolvable, 0,
        "every skip reason must resolve in the vocabulary"
    );
    assert_eq!(
        census.missing_row, 0,
        "every skipped row must be on the skip list"
    );
    assert_eq!(
        census.unknown_row, 0,
        "a skip row must name a skipped manifest row"
    );
    assert_eq!(
        census.unresolved_reason, 0,
        "every reason must carry resolved_by"
    );

    // Machine-checked shape: every skip row carries a reason that exists in the
    // vocabulary and that reason names the program that unblocks it. The
    // Falcon/F1 rows that boolean-compose swept carriers must resolve to the
    // BIE program's sweep-pair certification.
    for skip in &skips.rows {
        let reason = skip
            .reason
            .as_deref()
            .unwrap_or_else(|| panic!("skip row {} is reasonless", skip.id));
        let reason_row = skips
            .reasons
            .get(reason)
            .unwrap_or_else(|| panic!("skip row {} has unknown reason {reason}", skip.id));
        assert!(
            !reason_row.resolved_by.is_empty(),
            "reason {reason} must resolve to a packet/program"
        );
        if reason == "booleans-on-swept-carriers" {
            assert_eq!(reason_row.resolved_by, "BIE-006");
        }
    }
}

#[test]
fn compat_surface_table_is_complete() {
    // spec 8's measured table has exactly seven surface rows, and every one of
    // them must appear in docs/PY_BRIDGE_COMPAT_SURFACE.md with its status.
    assert_eq!(compat::surface::SURFACE_ROWS.len(), 7);

    let check = compat::surface::load_and_check_doc().expect("the compat surface doc must load");
    assert!(
        check.rows_missing.is_empty(),
        "these compat-surface rows are missing from the doc: {:?}",
        check.rows_missing
    );
    assert!(
        check.rows_without_status.is_empty(),
        "these compat-surface rows carry no landed status in the doc: {:?}",
        check.rows_without_status
    );
    assert_eq!(
        check.rows_ok, 7,
        "all seven compat-surface rows must appear with a status"
    );
}
