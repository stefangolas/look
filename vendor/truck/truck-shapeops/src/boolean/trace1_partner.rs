#![deny(clippy::unwrap_used)]

//! TRACE-1 partner helpers: the trace 1-cell partner contract, factored out of
//! `nary.rs` and `nclassify.rs` so both over-cap files can shrink beneath their
//! G9 base lengths without changing behaviour.
//!
//! Nothing here decides geometry by coordinate. `trace_flip` selects the bit a
//! trace 1-cell flips from the producer's named partner (falling back to
//! `1 - owner` only on a two-leaf row); `merge_partners` reconciles the two uses
//! of one undirected cell; `partnerless_trace_cells` itemizes the trace edges
//! that would otherwise be guessed. The two cell-audit helpers are moved
//! verbatim from `nary.rs`.

use super::nclassify::{EdgeKind, GraphEdge};

/// The trace 1-cells with no named partner: `(count, first cell)`, deduplicated
/// over the two adjacency rows that carry each undirected cell.
pub(crate) fn partnerless_trace_cells(adjacency: &[Vec<GraphEdge>]) -> (usize, Option<(u64, u64)>) {
    let mut seen: std::collections::BTreeSet<(u64, u64)> = std::collections::BTreeSet::new();
    let mut first = None;
    let mut count = 0usize;
    for edges in adjacency {
        for &(_, kind, cell, partner) in edges {
            if kind != EdgeKind::Trace || partner.is_some() {
                continue;
            }
            let key = if cell.0 < cell.1 {
                cell
            } else {
                (cell.1, cell.0)
            };
            if seen.insert(key) {
                count += 1;
                first.get_or_insert(key);
            }
        }
    }
    (count, first)
}

/// The typed refusal for a wider row whose trace graph has partner-less edges:
/// the offending fragment and the byte-identical detail `nary_classify` emits.
pub(crate) fn partnerless_trace_refusal(adjacency: &[Vec<GraphEdge>]) -> Option<(usize, String)> {
    let (partnerless, first) = partnerless_trace_cells(adjacency);
    if partnerless == 0 {
        return None;
    }
    let first = first.unwrap_or((0, 0));
    let fragment = adjacency
        .iter()
        .position(|edges| {
            edges
                .iter()
                .any(|&(_, kind, cell, _)| kind == EdgeKind::Trace && cell == first)
        })
        .unwrap_or(0);
    Some((
        fragment,
        format!(
            "T3 propagation for n>2 needs the partner leaf on trace 1-cells: partnerless_edges={partnerless} first_cell=({}, {})",
            first.0, first.1
        ),
    ))
}

/// Appends one undirected 1-cell to both endpoints' adjacency rows. The two
/// rows name each other and carry the same kind, cell and partner.
pub(crate) fn push_bidirectional(
    adjacency: &mut [Vec<GraphEdge>],
    left: usize,
    right: usize,
    kind: EdgeKind,
    cell: (u64, u64),
    partner: Option<usize>,
) {
    if let Some(slot) = adjacency.get_mut(left) {
        slot.push((right, kind, cell, partner));
    }
    if let Some(slot) = adjacency.get_mut(right) {
        slot.push((left, kind, cell, partner));
    }
}

/// Reconciles the two uses' partners of one undirected 1-cell. Two agreeing
/// `Some` values keep that leaf; a single `Some` is kept; disagreement or
/// absence stays `None` and is therefore refused on a wider row.
pub(crate) fn merge_partners(left: Option<usize>, right: Option<usize>) -> Option<usize> {
    match (left, right) {
        (Some(a), Some(b)) if a == b => Some(a),
        (Some(_), Some(_)) => None,
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

/// The bit a trace 1-cell flips. `Some(partner)` names the producing pair's
/// other leaf; a partner-less two-leaf edge keeps the historical `1 - owner`;
/// a partner-less wider edge flips nothing (the caller has already refused).
pub(crate) fn trace_flip(
    kind: EdgeKind,
    partner: Option<usize>,
    owner: usize,
    leaf_count: usize,
) -> Option<usize> {
    if kind != EdgeKind::Trace {
        return None;
    }
    match partner {
        Some(partner) => Some(partner),
        None if leaf_count == 2 => Some(1 - owner),
        None => None,
    }
}

/// The number of directed loop 1-cells in a loop list.
pub(crate) fn loop_edge_count(loops: &[Vec<usize>]) -> usize {
    loops.iter().map(Vec::len).sum()
}

/// The shared cell well-formedness audit (R3's fragment geometry and R2's
/// regular-leaf cell geometry): finite coordinates, at least one loop of at
/// least three in-range vertices, and a pairwise-distinct id list aligned with
/// the vertex list.
pub(crate) fn well_formed_cell(vertices: &[[f64; 3]], loops: &[Vec<usize>], ids: &[u64]) -> bool {
    if vertices.is_empty() || loops.is_empty() || ids.len() != vertices.len() {
        return false;
    }
    if !vertices
        .iter()
        .all(|vertex| vertex.iter().all(|c| c.is_finite()))
    {
        return false;
    }
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    if sorted.len() != ids.len() {
        return false;
    }
    loops
        .iter()
        .all(|loop_| loop_.len() >= 3 && loop_.iter().all(|&i| i < vertices.len()))
}

#[cfg(test)]
mod tests {
    use super::merge_partners;

    #[test]
    fn merge_partners_keeps_agreeing_some() {
        assert_eq!(merge_partners(Some(2), Some(2)), Some(2));
    }

    #[test]
    fn merge_partners_keeps_a_single_some_on_either_side() {
        assert_eq!(merge_partners(Some(2), None), Some(2));
        assert_eq!(merge_partners(None, Some(3)), Some(3));
    }

    #[test]
    fn merge_partners_refuses_disagreeing_some() {
        assert_eq!(merge_partners(Some(2), Some(3)), None);
    }

    #[test]
    fn merge_partners_keeps_both_none() {
        assert_eq!(merge_partners(None, None), None);
    }
}
