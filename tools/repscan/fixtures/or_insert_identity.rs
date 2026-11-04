// Historical canonical_vertices incident: the first identity inserted for a
// DCEL vertex won, with no comparison against the new candidate.

use std::collections::BTreeMap;

pub fn canonical_vertices(rows: &[(usize, u64)]) -> BTreeMap<usize, u64> {
    let mut out = BTreeMap::new();
    for (vertex, identity) in rows {
        out.entry(*vertex).or_insert(*identity);
    }
    out
}
