// Historical canonical_vertices incident: the first identity inserted for a
// DCEL vertex won, with no comparison against the new candidate.

use std::collections::BTreeMap;

pub type SlotKey = usize;

pub fn first_seen(rows: &[(SlotKey, u64)]) -> BTreeMap<SlotKey, u64> {
    let mut out = BTreeMap::new();
    for (slot, identity) in rows {
        out.entry(*slot).or_insert(*identity);
    }
    out
}
