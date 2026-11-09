#![deny(clippy::unwrap_used)]

//! PATHFIX-1 Stage 3: the per-run trace ledger.
//!
//! Every start the trace offers is either dropped for a named reason or
//! marched to a typed stop. The identity below must hold; a mismatch is a
//! measurement failure, never a tolerated remainder.

use super::float_trace::TraceReport;

/// The accounting of one `trace_operands` run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TraceLedger {
    /// Starts offered to the marcher (boundary and interior).
    pub starts: usize,
    /// Starts dropped because their seed was already consumed.
    pub dropped_consumed: usize,
    /// Starts dropped as already covered by an emitted arc.
    pub dropped_close: usize,
    /// Starts dropped because a pair's face data was absent.
    pub dropped_no_surface: usize,
    /// Marches that closed on themselves.
    pub marched_closed: usize,
    /// Marches whose exit matched an edge–face seed.
    pub marched_matched: usize,
    /// Marches whose exit did not match a seed.
    pub marched_unmatched: usize,
    /// Marches that stopped singular.
    pub marched_singular: usize,
    /// Marches that stopped for any other reason.
    pub marched_other_stop: usize,
}

impl TraceLedger {
    /// Reads the ledger from one run's report.
    pub fn from_report(report: &TraceReport) -> Self {
        Self {
            starts: report.starts,
            dropped_consumed: report.starts_dropped_consumed,
            dropped_close: report.starts_dropped_close,
            dropped_no_surface: report.starts_dropped_no_surface,
            marched_closed: report.marched_closed,
            marched_matched: report.marched_matched,
            marched_unmatched: report.marched_unmatched,
            marched_singular: report.marched_singular,
            marched_other_stop: report.marched_other_stop,
        }
    }

    /// Starts that were dropped, by every reason.
    pub fn dropped(&self) -> usize {
        self.dropped_consumed
            .saturating_add(self.dropped_close)
            .saturating_add(self.dropped_no_surface)
    }

    /// Starts that reached the marcher, by every typed stop.
    pub fn marched(&self) -> usize {
        self.marched_closed
            .saturating_add(self.marched_matched)
            .saturating_add(self.marched_unmatched)
            .saturating_add(self.marched_singular)
            .saturating_add(self.marched_other_stop)
    }

    /// `starts = dropped + marched`.
    pub fn identity_holds(&self) -> bool {
        self.starts == self.dropped().saturating_add(self.marched())
    }

    /// The deterministic one-line record.
    pub fn summary_line(&self) -> String {
        format!(
            "TRACE-LEDGER starts={} dropped(consumed={} close={} no_surface={}) marched(closed={} matched={} unmatched={} singular={} other={}) closes={}",
            self.starts,
            self.dropped_consumed,
            self.dropped_close,
            self.dropped_no_surface,
            self.marched_closed,
            self.marched_matched,
            self.marched_unmatched,
            self.marched_singular,
            self.marched_other_stop,
            self.identity_holds(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> TraceReport {
        TraceReport {
            starts: 5,
            starts_dropped_consumed: 1,
            starts_dropped_close: 1,
            starts_dropped_no_surface: 0,
            marched_closed: 1,
            marched_matched: 1,
            marched_unmatched: 0,
            marched_singular: 1,
            marched_other_stop: 0,
            ..TraceReport::default()
        }
    }

    #[test]
    fn the_identity_closes_on_a_run_with_one_dropped_start() {
        let ledger = TraceLedger::from_report(&report());
        assert!(ledger.identity_holds(), "{}", ledger.summary_line());
        assert_eq!(ledger.dropped(), 2);
        assert_eq!(ledger.marched(), 3);
    }

    #[test]
    fn a_missing_start_breaks_the_identity() {
        let mut report = report();
        report.starts = 6;
        let ledger = TraceLedger::from_report(&report);
        assert!(!ledger.identity_holds());
    }
}
