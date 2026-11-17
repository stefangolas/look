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

    /// K5 (proposition §9 R2): the largest class diameter (max pairwise
    /// distance between members' own model points), and the number of
    /// classes wider than `tau`.
    pub(super) fn diameter_census(&self, trace: &TraceOutcome, tau: f64) -> (f64, usize) {
        let mut worst = 0.0f64;
        let mut over = 0usize;
        for members in self.members.values() {
            let mut diameter = 0.0f64;
            for (i, &a) in members.iter().enumerate() {
                for &b in &members[i + 1..] {
                    let (Some(pa), Some(pb)) = (trace.seeds.get(a), trace.seeds.get(b)) else {
                        continue;
                    };
                    let d = ((pa.model[0] - pb.model[0]).powi(2)
                        + (pa.model[1] - pb.model[1]).powi(2)
                        + (pa.model[2] - pb.model[2]).powi(2))
                    .sqrt();
                    diameter = diameter.max(d);
                }
            }
            worst = worst.max(diameter);
            if diameter > tau {
                over += 1;
            }
        }
        (worst, over)
    }
}

/// One arc on one face, as the invariant checker sees it.
pub(super) struct ArcView<'a> {
    pub(super) face: (usize, u32),
    /// The producing trace arc (both face copies share it), if traced.
    pub(super) origin: Option<usize>,
    pub(super) ids: &'a [u64],
    pub(super) points: &'a [[f64; 2]],
}

/// Runtime invariants K1-K3 over the cover's arcs after one pass
/// (proposition §6, §9 R8). Decides nothing; returns the counts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct InvariantCounts {
    /// K1: seed-range ids that are not a class of the table.
    pub(super) foreign_seed_ids: usize,
    /// K1 (informational): ids minted outside the table, by kind; P1 will
    /// absorb these (arc-interior, triple, local, fallback, other).
    pub(super) minted: [usize; 5],
    /// K2: (face, id) pairs placed at more than one uv.
    pub(super) two_places: usize,
    /// K3: traced arcs whose face copies carry different id sequences.
    pub(super) copy_mismatch: usize,
}

pub(super) fn check_invariants<'a>(
    table: &IdentityTable,
    arcs: impl Iterator<Item = ArcView<'a>>,
    examples: bool,
) -> InvariantCounts {
    use super::nassemble::{LOCAL_ID_BASE, SHARED_ARC_BASE, SHARED_ID_BASE};
    let classes: std::collections::BTreeSet<u64> = table.ids.values().copied().collect();
    let mut counts = InvariantCounts::default();
    let mut places: BTreeMap<((usize, u32), u64), [f64; 2]> = BTreeMap::new();
    let mut two_places: std::collections::BTreeSet<((usize, u32), u64)> =
        std::collections::BTreeSet::new();
    let mut copies: BTreeMap<usize, Vec<((usize, u32), Vec<u64>)>> = BTreeMap::new();
    let mut seen_minted: std::collections::BTreeSet<u64> = std::collections::BTreeSet::new();
    for arc in arcs {
        for (id, uv) in arc.ids.iter().zip(arc.points.iter()) {
            let id = *id;
            if (SHARED_ID_BASE..SHARED_ARC_BASE).contains(&id) {
                if !classes.contains(&id) {
                    counts.foreign_seed_ids += 1;
                }
            } else if seen_minted.insert(id) {
                let kind = match id >> 60 {
                    0x5 => 0,
                    0x6 => 1,
                    0x2 if id >= LOCAL_ID_BASE => 2,
                    0x7 => 3,
                    _ => 4,
                };
                counts.minted[kind] += 1;
            }
            match places.get(&(arc.face, id)) {
                None => {
                    places.insert((arc.face, id), *uv);
                }
                Some(existing) => {
                    if ((existing[0] - uv[0]).abs() > 1.0e-12
                        || (existing[1] - uv[1]).abs() > 1.0e-12)
                        && two_places.insert((arc.face, id))
                        && examples
                    {
                        eprintln!(
                            "INVARIANT_K2 face={:?} id={id:#x} at={existing:?} and={uv:?} origin={:?}",
                            arc.face, arc.origin
                        );
                    }
                }
            }
        }
        if let Some(origin) = arc.origin {
            copies
                .entry(origin)
                .or_default()
                .push((arc.face, arc.ids.to_vec()));
        }
    }
    counts.two_places = two_places.len();
    // K3: copies of one traced arc live on its two faces. Pieces of one arc
    // on the SAME face (an edge chord cut at corners) are not copies; per
    // face the pieces are joined as a set of consecutive id pairs, and the
    // two faces' sets must agree.
    for (origin, list) in &copies {
        let mut per_face: BTreeMap<(usize, u32), std::collections::BTreeSet<(u64, u64)>> =
            BTreeMap::new();
        for (face, ids) in list {
            let set = per_face.entry(*face).or_default();
            for pair in ids.windows(2) {
                set.insert((pair[0].min(pair[1]), pair[0].max(pair[1])));
            }
        }
        if per_face.len() < 2 {
            continue;
        }
        let mut sets = per_face.values();
        let Some(first) = sets.next() else {
            continue;
        };
        if sets.any(|set| set != first) {
            counts.copy_mismatch += 1;
            if examples {
                eprintln!(
                    "INVARIANT_K3 origin={origin} faces={:?}",
                    per_face
                        .iter()
                        .map(|(face, set)| (
                            *face,
                            set.iter()
                                .map(|(a, b)| format!("{a:#x}-{b:#x}"))
                                .collect::<Vec<_>>()
                        ))
                        .collect::<Vec<_>>()
                );
            }
        }
    }
    counts
}
