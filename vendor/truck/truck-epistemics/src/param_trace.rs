//! The T3.1 ParamTrace locus payload (BC-SHIM-1C).
//!
//! Definitions are copied from `docs/BC_THEORY_NOTES_T1_T9.md` section T3.1.
//! The payload carries no geometry dependencies: joint nodes are typed
//! placeholders the geometry crates fill, and every other field is an id,
//! an opaque reference or an evidence string.
#![deny(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};

/// The pair a trace belongs to (two operand carrier ids).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PairKey {
    /// The first carrier of the pair.
    pub a: u64,
    /// The second carrier of the pair.
    pub b: u64,
}

/// One joint node of a trace: the aligned parameters `(u, v, s, t)`, one pair
/// per source face. The geometry crates fill it; the crate names no geometry.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct JointNode {
    /// The `u` parameter.
    pub u: f64,
    /// The `v` parameter.
    pub v: f64,
    /// The `s` parameter.
    pub s: f64,
    /// The `t` parameter.
    pub t: f64,
}

/// The enclosure of one joint node's parameters. `node` indexes into
/// `ParamTrace::joint_nodes`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NodeEnclosure {
    /// The index of the enclosed joint node.
    pub node: u32,
    /// The `u` interval `[min, max]`.
    pub u: (f64, f64),
    /// The `v` interval `[min, max]`.
    pub v: (f64, f64),
    /// The `s` interval `[min, max]`.
    pub s: (f64, f64),
    /// The `t` interval `[min, max]`.
    pub t: (f64, f64),
}

/// A lifted chart transition between two chart ids (S4 chart transitions).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiftedChartTransition {
    /// The chart transitioned from.
    pub from_chart: u64,
    /// The chart transitioned to.
    pub to_chart: u64,
    /// The supported transition evidence.
    pub evidence: String,
}

/// An inline trace span between two joint-node indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineSpan {
    /// The index of the first joint node.
    pub start_node: u32,
    /// The index of the last joint node.
    pub end_node: u32,
}

/// A span either carried inline or named by reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpanOrSpanReference {
    /// The span's endpoints carried directly.
    Inline(InlineSpan),
    /// A reference to a stored span.
    Reference(u64),
}

/// An endpoint event id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EventId(pub u64);

/// Closure evidence for a set of span references.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosureEvidence {
    /// The span references the closure covers.
    pub span_refs: Vec<u64>,
    /// Whether the covered spans close.
    pub closed: bool,
    /// The evidence detail.
    pub detail: String,
}

/// A reference into the S6 coverage frontier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageReference {
    /// The covered region id.
    pub region_id: u64,
    /// The terminal certificate, when the region is terminal.
    pub certificate_ref: Option<u64>,
}

/// An obligation the trace leaves unresolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnresolvedObligation {
    /// The obligation.
    pub obligation: String,
    /// The locus it attaches to, when known.
    pub locus: Option<u64>,
}

/// The T3.1 ParamTrace locus payload.
///
/// Field order and names follow the T-notes; no geometry type is named. An
/// empty `unresolved_obligations` means the trace is complete only when its
/// claimed cover is itself verified (T3.1), which is the caller's obligation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParamTrace {
    /// The realized geometry identity the trace belongs to.
    pub realization_id: u64,
    /// The carrier pair the trace belongs to.
    pub pair_key: PairKey,
    /// The branch identity within the pair.
    pub branch_id: u64,
    /// The joint nodes, each carrying aligned `(u, v, s, t)`.
    pub joint_nodes: Vec<JointNode>,
    /// The parameter enclosures of the joint nodes (indexed by node).
    pub node_enclosures: Vec<NodeEnclosure>,
    /// The lifted chart transitions along the trace.
    pub lifted_chart_transitions: Vec<LiftedChartTransition>,
    /// The spans, inline or by reference.
    pub spans_or_span_references: Vec<SpanOrSpanReference>,
    /// The ids of the endpoint events.
    pub endpoint_event_ids: Vec<EventId>,
    /// The closure evidence of the trace.
    pub closure_evidence: Vec<ClosureEvidence>,
    /// References into the S6 coverage frontier.
    pub coverage_references: Vec<CoverageReference>,
    /// The obligations left unresolved.
    pub unresolved_obligations: Vec<UnresolvedObligation>,
}
