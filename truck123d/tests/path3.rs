//! PATHFIX-1 Stage 3 contracts: the trace ledger.
//!
//! The ledger is a pure accounting of `TraceReport`. These contracts fix the
//! identity and prove that a missing start breaks it.

#![deny(clippy::unwrap_used)]

use truck_shapeops::boolean::float_trace::TraceReport;
use truck_shapeops::boolean::trace_ledger::TraceLedger;

fn report_with_one_dropped_start() -> TraceReport {
    TraceReport {
        starts: 4,
        starts_dropped_consumed: 0,
        starts_dropped_close: 1,
        starts_dropped_no_surface: 0,
        marched_closed: 1,
        marched_matched: 1,
        marched_unmatched: 0,
        marched_singular: 1,
        marched_other_stop: 0,
        seeds: 3,
        ..TraceReport::default()
    }
}

/// `starts = dropped + marched` on a run whose start set loses one start to
/// the coverage dedup.
#[test]
fn the_ledger_identity_holds_on_one_dropped_start() {
    let report = report_with_one_dropped_start();
    let ledger = TraceLedger::from_report(&report);
    assert!(ledger.identity_holds());
    assert_eq!(ledger.dropped(), 1);
    assert_eq!(ledger.marched(), 3);
    assert!(ledger.summary_line().contains("closes=true"));
}

/// A ledger that forgets an offered start does not close: the identity is a
/// measurement, not a tautology.
#[test]
fn the_ledger_identity_rejects_an_unaccounted_start() {
    let mut report = report_with_one_dropped_start();
    report.starts += 1;
    let ledger = TraceLedger::from_report(&report);
    assert!(!ledger.identity_holds());
    assert!(ledger.summary_line().contains("closes=false"));
}
