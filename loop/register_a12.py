import io
import json

row = {
    "id": "TOPO-A12-ROLLE", "status": "READY", "contract": ["TOPO-A12-ROLLE"], "class": "design",
    "crates": ["truck123d"], "needs": [], "depends_on": ["TOPO-T3-P2-G1"],
    "writes": ["truck123d/src/atlas/characteristic.rs", "truck123d/tests/lp_topo_a12_rolle.rs", "docs/RECURSIVE_TOPOLOGY_ADDENDUM_A12.md"],
    "packet": "loop/packets/TOPO-A12-ROLLE.md",
    "note": "BOOKED-READY 2026-09-24 (dependency-gated on TOPO-T3-P2-G1; theory docs/RECURSIVE_TOPOLOGY_ADDENDUM_A12.md, owner-authored, adopted after orchestrator verification): the Rolle ladder fold certificate - for g_m = L_tau^m g (polynomial composition, m capped 3-4), 2k certified transversal crossings + g_m enclosure excluding 0 certify exactly k arcs, no closed components (A12.1); termination at radius r_m around any finite-order critical point (A12.2, the Lemma 9 analogue). SUPERSEDES the deflation sketch for degenerate folds (avoids the singular-root-stability gap entirely - never certifies p*); subsumes T3's arc-count role at m=1 without Krawczyk (T3 remains the locating fallback); handles B1 at m=2 in the same direction (no direction change needed) and B2 at higher m (the ladder detects the class); the g-equivalent-0 non-isolated class fails correctly and falls through to T3-D's direction change, then subdivide. Composition order: A12 ladder -> T3-D -> subdivide. Falsifier: R-leaf counts must not grow vs the T3 acceptance; newly closed leaves recorded per pair."
}
json.dump(row, io.open('loop/PACKETS.jsonl', 'a', encoding='utf-8'), separators=(',', ':'))
io.open('loop/PACKETS.jsonl', 'a', encoding='utf-8').write('\n')

known = {}
for line in io.open('loop/PACKETS.jsonl', encoding='utf-8'):
    if line.strip():
        o = json.loads(line)
        known[o['id']] = o['status']
print('TOPO-A12-ROLLE ->', known.get('TOPO-A12-ROLLE'))
