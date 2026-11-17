#![deny(clippy::unwrap_used)]

//! The identity table: the single authority for "same point" in one
//! evaluation (docs/IDENTITY_AUTHORITY_PROPOSITION.md, D3 and P1).
//!
//! Built ONCE per cover evaluation from the trace's seeds, and passed by
//! reference to every stage that names points: the traced cover
//! (`trace_face_arcs`), the certified fallback, and the diagnostic entry
//! points. No other code may decide that two seed references are one point.
//! The union rules live in `float_cover::seed_identities_with` and are
//! called only from [`IdentityTable::build`].
//!
//! ```text
//! @rep(entity=Seed, form=identity_table, role=authoritative)
//! ```

use std::collections::BTreeMap;

use super::float_cover::{distinct_arc_ends, seed_identities_with, SeedConformity};
use super::float_trace::{SeedId, TraceOutcome};
use super::nary::LeafSolid;

/// One evaluation's partition of seed references into point classes.
#[derive(Debug, Clone, Default)]
pub(super) struct IdentityTable {
    /// @rep(entity=Seed, form=identity, role=authoritative)
    /// Class identifier of every seed (D3 `id`).
    pub(super) ids: BTreeMap<SeedId, u64>,
    /// @rep(entity=Seed, form=position, role=derived, from=Seed.identity)
    /// The class's one model position, for every member (D3 `pos`).
    pub(super) models: BTreeMap<SeedId, [f64; 3]>,
    /// The representative seed index of every seed's class.
    pub(super) rep_of: BTreeMap<SeedId, usize>,
    /// Members (seed indices) of each class, keyed by representative.
    pub(super) members: BTreeMap<usize, Vec<usize>>,
}

impl IdentityTable {
    /// Builds the table for one trace. Every caller of the cover builds it
    /// once and passes the same table to every consumer.
    pub(super) fn build(
        trace: &TraceOutcome,
        leaves: &[LeafSolid],
        tau_in: f64,
        stats: &mut SeedConformity,
    ) -> Self {
        let (ids, models, rep_of, members) = seed_identities_with(
            &trace.seeds,
            tau_in,
            stats,
            Some(leaves),
            &distinct_arc_ends(&trace.seeds, &trace.arcs),
        );
        IdentityTable {
            ids,
            models,
            rep_of,
            members,
        }
    }
}
