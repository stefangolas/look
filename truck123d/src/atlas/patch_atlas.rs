#![deny(clippy::unwrap_used)]
//! LP-W4-CERT-ATLAS — the per-pair certificate atlas: unary patch facts
//! computed once at the highest subdivision node where they fire and inherited
//! by every child.
//!
//! A7 near-free rows of the SSI theorem spec (audit 2026-09-20): the control
//! hull, normal cone, weight range and derivative bounds are UNARY facts of one
//! patch over one parameter box. The seed stage rebuilds them per leaf (and, in
//! the branch-and-bound, per subdivision node) even though they are enclosures
//! of continuous functions: the enclosure over a superset is always a valid
//! enclosure over every subset. This module turns that monotonicity into reuse.
//!
//! # The node-keyed cache
//!
//! [`PatchAtlas`] is a per-PAIR cache keyed by the exact subdivision node (the
//! four pair parameters `[u, v, s, t]` as outward-rounded intervals). A query
//! for a node is served in one of three ways:
//!
//! * an exact-node entry is replayed (bitwise identical inputs, bitwise
//!   identical fact — the strongest form of reuse);
//! * a DECISIVE ancestor entry is inherited. The facts are
//!   shrinking-monotone: if an ancestor's enclosure already certifies the
//!   consumer's predicate (a one-signed hull, a strictly positive weight range,
//!   a zero-excluding normal cross), then every descendant's tighter enclosure
//!   certifies it with the same outcome, so the certificate is valid on the
//!   whole subtree and is never recomputed below;
//! * otherwise the fact is computed at the node, stored, and its decisiveness
//!   recorded. An INDECISIVE ancestor is never inherited (a tighter child could
//!   certify where the parent could not), so the atlas can never turn a
//!   decisive leaf into an indecisive one or the reverse.
//!
//! Because a decisive ancestor's certificate is exactly the descendant's own
//! verdict, the reuse is verdict-preserving: cache-on and cache-off agree on
//! every gate. The counters ([`AtlasCounters`]) record `hits`, `misses` and the
//! subset of hits served by inheritance.
//!
//! # Purity and scope
//!
//! A fact is a pure function of `(kind, node, pair)`: it reads no per-leaf
//! context. The atlas is installed for exactly one candidate pair (different
//! pairs have different patches and never share it) and dropped when that
//! scope leaves. The module is additive and inert outside the installed scope:
//! with no active atlas the query path is the direct computation.

/// A closed interval `[lo, hi]`, `lo <= hi`.
pub type Interval = [f64; 2];

/// A subdivision node in the four pair parameters `(u, v, s, t)`.
pub type Node = [Interval; 4];

/// The four unary patch facts the atlas caches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactKind {
    /// The control/contact hull enclosure over the node.
    Hull,
    /// The pair normal-cone cross enclosure over the node (the T2 half-space
    /// fact).
    NormalCone,
    /// The two patch weight ranges `(w_p, w_q)` over the node.
    WeightRange,
    /// The derivative (characteristic Jacobian) bounds over the node.
    DerivativeBounds,
}

/// One cached fact: its component intervals in the consumer's canonical order.
pub type Fact = Vec<Interval>;

/// The atlas observability counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AtlasCounters {
    /// Queries served from the cache.
    pub hits: usize,
    /// Queries that computed and stored a fact.
    pub misses: usize,
    /// The subset of hits served by inheriting a decisive ancestor.
    pub inherits: usize,
}

#[derive(Debug, Clone)]
struct Entry {
    kind: FactKind,
    node: Node,
    fact: Fact,
    decisive: bool,
}

/// The per-pair, node-keyed certificate atlas.
#[derive(Debug, Clone, Default)]
pub struct PatchAtlas {
    entries: Vec<Entry>,
    enabled: bool,
    counters: AtlasCounters,
}

impl PatchAtlas {
    /// A fresh per-pair atlas. A disabled atlas is a pure passthrough (the
    /// cache-off reference path), so verdicts can be compared with and without
    /// reuse.
    pub fn new(enabled: bool) -> Self {
        PatchAtlas {
            entries: Vec::new(),
            enabled,
            counters: AtlasCounters::default(),
        }
    }

    /// Whether reuse is enabled.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The hit/miss/inherit counters.
    pub fn counters(&self) -> AtlasCounters {
        self.counters
    }

    /// The number of cached facts.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the cache is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Queries the fact of `kind` at `node`, computing it with `compute` when
    /// no exact node or decisive ancestor is cached. `decisive` decides whether
    /// the computed fact may be inherited by descendants.
    pub fn query(
        &mut self,
        kind: FactKind,
        node: &Node,
        compute: impl FnOnce() -> Fact,
        decisive: impl Fn(&[Interval]) -> bool,
    ) -> Fact {
        if !self.enabled {
            return compute();
        }
        if let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.kind == kind && same_node(&entry.node, node))
        {
            self.counters.hits += 1;
            return entry.fact.clone();
        }
        if let Some(entry) = self
            .entries
            .iter()
            .find(|entry| entry.kind == kind && entry.decisive && contains_node(&entry.node, node))
        {
            self.counters.hits += 1;
            self.counters.inherits += 1;
            return entry.fact.clone();
        }
        let fact = compute();
        let decisive = decisive(&fact);
        self.entries.push(Entry {
            kind,
            node: *node,
            fact: fact.clone(),
            decisive,
        });
        self.counters.misses += 1;
        fact
    }
}

/// Bitwise node equality (the exact-replay key).
pub fn same_node(a: &Node, b: &Node) -> bool {
    (0..4).all(|axis| {
        a[axis][0].to_bits() == b[axis][0].to_bits() && a[axis][1].to_bits() == b[axis][1].to_bits()
    })
}

/// Whether the node `outer` contains the node `inner` coordinatewise.
pub fn contains_node(outer: &Node, inner: &Node) -> bool {
    (0..4).all(|axis| outer[axis][0] <= inner[axis][0] && inner[axis][1] <= outer[axis][1])
}

/// Whether the fact `outer` encloses the fact `inner` componentwise.
pub fn contains_fact(outer: &Fact, inner: &Fact) -> bool {
    outer.len() == inner.len()
        && outer
            .iter()
            .zip(inner.iter())
            .all(|(outer, inner)| outer[0] <= inner[0] && inner[1] <= outer[1])
}
