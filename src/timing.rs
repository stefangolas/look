use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use serde::Serialize;

/// JSON-serializable summary of recorded pipeline stage timings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StageSummary {
    /// Sum of all recorded stage durations in milliseconds.
    pub total_ms: f64,
    /// Number of distinct stages recorded.
    pub stage_count: usize,
    /// Per-stage durations in milliseconds, ordered deterministically by stage name.
    pub stages_ms: BTreeMap<String, f64>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Timings {
    #[serde(flatten)]
    stages_ms: BTreeMap<String, f64>,
}

impl Timings {
    pub fn get(&self, stage: &str) -> Option<f64> {
        self.stages_ms.get(stage).copied()
    }

    /// Returns a read-only view of the recorded stage durations in deterministic key order.
    pub fn stages(&self) -> &BTreeMap<String, f64> {
        &self.stages_ms
    }

    /// Returns the sum of all recorded stage durations in milliseconds.
    pub fn total_ms(&self) -> f64 {
        self.stages_ms.values().copied().sum()
    }

    /// Builds a structured summary of all recorded stage timings.
    pub fn summary(&self) -> StageSummary {
        StageSummary {
            total_ms: self.total_ms(),
            stage_count: self.stages_ms.len(),
            stages_ms: self.stages_ms.clone(),
        }
    }

    /// Exports the stage summary as compact JSON.
    pub fn to_summary_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(&self.summary())
    }

    /// Exports the stage summary as pretty-printed JSON.
    pub fn to_summary_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&self.summary())
    }

    pub fn set_ms(&mut self, stage: impl Into<String>, milliseconds: f64) {
        self.stages_ms.insert(stage.into(), milliseconds);
    }

    pub fn record(&mut self, stage: impl Into<String>, elapsed: Duration) {
        self.stages_ms
            .insert(stage.into(), elapsed.as_secs_f64() * 1_000.0);
    }

    pub fn accumulate(&mut self, stage: impl Into<String>, elapsed: Duration) {
        let entry = self.stages_ms.entry(stage.into()).or_insert(0.0);
        *entry += elapsed.as_secs_f64() * 1_000.0;
    }

    pub fn measure<T>(&mut self, stage: impl Into<String>, operation: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let result = operation();
        self.record(stage, started.elapsed());
        result
    }

    pub fn merge(&mut self, other: &Timings) {
        self.stages_ms.extend(
            other
                .stages_ms
                .iter()
                .map(|(key, value)| (key.clone(), *value)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_json_exports_stages_count_and_total() {
        let mut timings = Timings::default();
        timings.set_ms("parse", 12.5);
        timings.set_ms("render", 7.25);

        let summary = timings.summary();
        assert_eq!(summary.stage_count, 2);
        assert_eq!(summary.total_ms, 19.75);
        assert_eq!(timings.stages().len(), 2);

        let json = timings
            .to_summary_json()
            .expect("summary serializes to JSON");
        let parsed: serde_json::Value =
            serde_json::from_str(&json).expect("summary JSON parses cleanly");
        assert_eq!(parsed["stage_count"], 2);
        assert_eq!(parsed["total_ms"], 19.75);
        assert_eq!(parsed["stages_ms"]["parse"], 12.5);
        assert_eq!(parsed["stages_ms"]["render"], 7.25);

        let flat = serde_json::to_value(&timings).expect("flat timings serialize");
        assert_eq!(flat["parse"], 12.5);
        assert_eq!(flat["render"], 7.25);
    }
}
