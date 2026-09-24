import io
import json

rows = [
    {
        "id": "TOPO-T3-D", "status": "READY", "contract": ["TOPO-T3-D"], "class": "design",
        "crates": ["truck123d"], "needs": [], "depends_on": ["TOPO-T3-P2-G1"],
        "writes": ["truck123d/src/atlas/characteristic.rs", "truck123d/tests/lp_topo_t3_d.rs", "docs/RECURSIVE_TOPOLOGY_SPEC.md"],
        "packet": "loop/packets/TOPO-T3-D.md",
        "note": "BOOKED-READY 2026-09-24 (dependency-gated on TOPO-T3-P2-G1): directional d for the fold leaf - the B1 rescue, generalized. T3 is stated for general d (soundness holds for every d, spec 0.2); this packet attempts the fold-leaf H-Krawczyk first in the best coordinate, then in the float Dtau.tau*-direction (the tangent-turning direction), capped at 2 attempts, falling back to typed R with the direction record (the record doubles as the B2 detector). d.tau composes from the landed M_k enclosures (Lemma 0.1(1)); no new evaluation machinery. Falsifying acceptance: R-leaf counts must not grow; newly closed leaves recorded per pair."},
    {
        "id": "TOPO-GATE-BUDGETS", "status": "READY", "contract": ["TOPO-GATE-BUDGETS"], "class": "design",
        "crates": ["truck123d"], "needs": [], "depends_on": ["TOPO-T3-P2-G1", "TOPO-E4-FLOATARM"],
        "writes": ["truck123d/src/atlas/characteristic.rs", "truck123d/src/bd_bridge.rs", "truck123d/tests/lp_topo_gate_budgets.rs", "docs/RECURSIVE_TOPOLOGY_SPEC.md"],
        "packet": "loop/packets/TOPO-GATE-BUDGETS.md",
        "note": "BOOKED-READY 2026-09-24 (dependency-gated): adaptive per-pair gate budgets from the computed certificate radius - Outcome C's enabler. Per-pair r* computed from the landed PairNet control net (L_0/L_1/J-hat/L_tau per spec E3/E3'); depth/node ceilings derived by the Theorem-4'/S3 shrink arithmetic, hard absolutes (depth<=60, nodes<=2^18); the enclosing SCT_SEED_SUBDIV_MAX_DEPTH=6 ceiling raised to match. THE R-ROUTING AMENDMENT: Tangential faces route to R only for width <= h_T - wider Tangential leaves SUBDIVIDE (aligns the landed routing with the spec GATE pseudocode; the divergence the depth-3 refusals exposed). Walls repriced honestly: certification at depth may cost more than the depth-3 refusals; Theorem-C leaf count is the prediction, not a gate."},
    {
        "id": "TOPO-E4-ENTRY", "status": "READY", "contract": ["TOPO-E4-ENTRY"], "class": "mechanical",
        "crates": ["truck123d"], "needs": [], "depends_on": ["TOPO-T3-P2-G1"],
        "writes": ["truck123d/src/atlas/characteristic.rs", "truck123d/src/bd_bridge.rs", "truck123d/tests/lp_topo_e4_entry.rs", "docs/RECURSIVE_TOPOLOGY_SPEC.md"],
        "packet": "loop/packets/TOPO-E4-ENTRY.md",
        "note": "BOOKED-READY 2026-09-24 (dependency-gated): wire the e4 proposal arm into the R-leaf dovetail entry (interior_critical_seeds with K-tagged reordered directions) - the named integration gap from the E4-FLOATARM falsifying comparison (proposals revived on bypass class 89/119 only; R-leaf pairs show proposals=0). Same constants, same acceptance thresholds, C1 direction order untouched, Krawczyk acceptance untouched. Falsifier: R-leaf pairs must show nonzero proposals in both runs, else FAILED_FITNESS recorded honestly (proposals-without-closure = the certified-radius question, recorded)."},
]

for r in rows:
    obj = {k: r[k] for k in ("id", "status", "contract", "class", "crates", "needs", "depends_on", "writes", "packet", "note")}
    json.dump(obj, io.open('loop/PACKETS.jsonl', 'a', encoding='utf-8'), separators=(',', ':'))
    io.open('loop/PACKETS.jsonl', 'a', encoding='utf-8').write('\n')

known = {}
for line in io.open('loop/PACKETS.jsonl', encoding='utf-8'):
    if line.strip():
        o = json.loads(line)
        known[o['id']] = o['status']
for rid in ('TOPO-T3-D', 'TOPO-GATE-BUDGETS', 'TOPO-E4-ENTRY'):
    print(rid, '->', known.get(rid))
