//! Structured decision log (diagnostic only; decides nothing).
//!
//! `LOOK_DIAG=<path>` writes one JSON object per line to `<path>`: every
//! identity / incidence decision that records itself, every provenance note,
//! and every refusal cell, each with the same fields:
//!
//! ```text
//! {"seq":12,"stage":"identity","rule":"seed_vertex","outcome":"kept_apart",
//!  "ids":["0x40000000000003a6","0x760000090000002e"],
//!  "names":["seed 0x3a6","vertex L9:0x2e"],
//!  "gap":1.685e-3,"allow":3.1e-3,"allow_name":"band","scale":3073.6,
//!  "point":[...],"face":[4,7],"edge":[9,46,47],"text":"..."}
//! ```
//!
//! `gap` is the distance the decision compared and `allow` the bound it was
//! compared against; `scale` (1 + max |coordinate|) lets a reader bin gaps
//! per unit of scale. `loop/scripts/session/diag.py` queries a log: one id's
//! history across stages, the refusal cells with their ids' histories, and
//! the gap histogram per rule and outcome. Setting `LOOK_DIAG` also turns on
//! the in-memory provenance record (`provenance::on`).

use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static SINK: OnceLock<Option<Mutex<std::fs::File>>> = OnceLock::new();
static SEQ: AtomicU64 = AtomicU64::new(0);

fn sink() -> Option<&'static Mutex<std::fs::File>> {
    SINK.get_or_init(|| {
        let path = std::env::var_os("LOOK_DIAG")?;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()
            .map(Mutex::new)
    })
    .as_ref()
}

/// Whether the decision log is being written.
pub(crate) fn on() -> bool {
    sink().is_some()
}

/// One record under construction. Every setter is a no-op when the log is
/// off, so call sites need no guard beyond what building their arguments
/// costs.
pub(crate) struct Record {
    on: bool,
    stage: &'static str,
    rule: &'static str,
    outcome: &'static str,
    ids: Vec<u64>,
    gap: Option<f64>,
    allow: Option<(&'static str, f64)>,
    point: Option<[f64; 3]>,
    face: Option<(usize, u32)>,
    edge: Option<(usize, usize, usize)>,
    text: Option<String>,
    ms: Option<f64>,
}

/// A timed record: the wall time since `started`, in milliseconds (`ms`).
/// For phases and per-edge / per-face work, not for single decisions (the
/// clock would cost more than they do). `diag.py time` totals them.
pub(crate) fn timed(
    stage: &'static str,
    rule: &'static str,
    started: std::time::Instant,
) -> Record {
    let mut record = record(stage, rule);
    record.ms = Some(started.elapsed().as_secs_f64() * 1e3);
    record
}

/// Starts a record of `rule` in `stage`.
pub(crate) fn record(stage: &'static str, rule: &'static str) -> Record {
    Record {
        on: on() || super::provenance::on(),
        stage,
        rule,
        outcome: "",
        ids: Vec::new(),
        gap: None,
        allow: None,
        point: None,
        face: None,
        edge: None,
        text: None,
        ms: None,
    }
}

impl Record {
    pub(crate) fn outcome(mut self, outcome: &'static str) -> Self {
        self.outcome = outcome;
        self
    }
    pub(crate) fn id(mut self, id: u64) -> Self {
        if self.on {
            self.ids.push(id);
        }
        self
    }
    pub(crate) fn ids(mut self, ids: &[u64]) -> Self {
        if self.on {
            self.ids.extend_from_slice(ids);
        }
        self
    }
    /// The distance the decision compared, and the bound it compared against.
    pub(crate) fn gap(mut self, gap: f64, allow_name: &'static str, allow: f64) -> Self {
        self.gap = Some(gap);
        self.allow = Some((allow_name, allow));
        self
    }
    pub(crate) fn point(mut self, point: [f64; 3]) -> Self {
        self.point = Some(point);
        self
    }
    pub(crate) fn face(mut self, face: (usize, u32)) -> Self {
        self.face = Some(face);
        self
    }
    /// A duration measured elsewhere (e.g. on a worker thread), in ms.
    pub(crate) fn ms(mut self, ms: f64) -> Self {
        self.ms = Some(ms);
        self
    }
    pub(crate) fn edge(mut self, leaf: usize, lo: usize, hi: usize) -> Self {
        self.edge = Some((leaf, lo, hi));
        self
    }
    /// Free text, built only when the log is on.
    pub(crate) fn text(mut self, text: impl FnOnce() -> String) -> Self {
        if self.on {
            self.text = Some(text());
        }
        self
    }

    /// Writes the record (when the log is on).
    pub(crate) fn emit(self) {
        if !self.on {
            return;
        }
        if super::provenance::on() {
            if let Some(&first) = self.ids.first() {
                super::provenance::remember(first, self.summary());
            }
        }
        let Some(sink) = sink() else {
            return;
        };
        let mut line = String::with_capacity(256);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let _ = write!(
            line,
            "{{\"seq\":{seq},\"stage\":{},\"rule\":{}",
            quote(self.stage),
            quote(self.rule)
        );
        if !self.outcome.is_empty() {
            let _ = write!(line, ",\"outcome\":{}", quote(self.outcome));
        }
        if !self.ids.is_empty() {
            let ids: Vec<String> = self.ids.iter().map(|id| format!("\"{id:#x}\"")).collect();
            let names: Vec<String> = self
                .ids
                .iter()
                .map(|id| quote(&super::provenance::name(*id)))
                .collect();
            let _ = write!(
                line,
                ",\"ids\":[{}],\"names\":[{}]",
                ids.join(","),
                names.join(",")
            );
        }
        if let Some(gap) = self.gap {
            let _ = write!(line, ",\"gap\":{}", number(gap));
        }
        if let Some((name, allow)) = self.allow {
            let _ = write!(
                line,
                ",\"allow\":{},\"allow_name\":{}",
                number(allow),
                quote(name)
            );
        }
        if let Some(p) = self.point {
            let scale = 1.0 + p.iter().fold(0.0f64, |m, x| m.max(x.abs()));
            let _ = write!(
                line,
                ",\"point\":[{},{},{}],\"scale\":{}",
                number(p[0]),
                number(p[1]),
                number(p[2]),
                number(scale)
            );
        }
        if let Some((leaf, face)) = self.face {
            let _ = write!(line, ",\"face\":[{leaf},{face}]");
        }
        if let Some((leaf, lo, hi)) = self.edge {
            let _ = write!(line, ",\"edge\":[{leaf},{lo},{hi}]");
        }
        if let Some(ms) = self.ms {
            let _ = write!(line, ",\"ms\":{}", number(ms));
        }
        if let Some(text) = &self.text {
            let _ = write!(line, ",\"text\":{}", quote(text));
        }
        line.push_str("}\n");
        if let Ok(mut file) = sink.lock() {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

impl Record {
    /// The one-line form kept in the in-memory provenance record.
    fn summary(&self) -> String {
        let mut out = format!("{}.{}", self.stage, self.rule);
        if !self.outcome.is_empty() {
            let _ = write!(out, " {}", self.outcome);
        }
        for id in self.ids.iter().skip(1) {
            let _ = write!(out, " [{}]", super::provenance::name(*id));
        }
        if let Some((leaf, lo, hi)) = self.edge {
            let _ = write!(out, " edge {leaf}:{lo}-{hi}");
        }
        if let Some((leaf, face)) = self.face {
            let _ = write!(out, " face {leaf}:{face}");
        }
        if let (Some(gap), Some((name, allow))) = (self.gap, self.allow) {
            let _ = write!(out, " gap {gap:.3e} vs {name} {allow:.1e}");
        }
        if let Some(text) = &self.text {
            let _ = write!(out, ": {text}");
        }
        out
    }
}

fn number(x: f64) -> String {
    if x.is_finite() {
        format!("{x:e}")
    } else {
        "null".to_string()
    }
}

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_escapes_json_specials() {
        assert_eq!(quote("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        assert_eq!(number(f64::NAN), "null");
        assert_eq!(number(1.5e-3), "1.5e-3");
    }
}
