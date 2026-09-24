import io
import json

rows = [
    {
        "id": "TOPO-S1-DODGE",
        "verdict": "ACCEPTED",
        "commit": "04353ed6",
        "merge": "MERGED (pre-E4 parent of abcd6552)",
        "attempts": 2,
        "fault": "NONE",
        "note": "The dense dovetailed dodge + G3 totality, ACCEPTED with the fitness claim FAILED HONESTLY (the packet's own verdict). Delivered: the 16-candidate dense middle-half dodge sequence with dovetailed 4x-growing face-solve budgets (cap 8x per-pair face budget, typed dodge-budget refusal), G3 totality records on every leaf with consumer provenance, and the nodes=0-with-contact-leaf totality violation counter. New suite lp_topo_s1_dodge 5/5 (dense-sequence-beats-3-candidate fixture, budget-growth non-blocking, typed budget refusal, totality records, the bypass assertion); scoped landed suites green; independently re-verified at the slot wt and at merged HEAD. FINDINGS (the falsifying comparison, TOPO-S1-DODGE-ACCEPT.json): (1) the four hard pairs 105/108/144/147 did NOT leave the 69-126 s class - on them dodge_candidates==dodge_rounds==20 (the sequence ran to cap; no candidate ever returned a certifiable plane), falsifying the dodge-failure hypothesis: the Tangential face outcomes are genuine fold structure, not candidate-list poverty; (2) the G3 nodes=0 totality violation fires on ALL 141 refused pairs - the gate-bypass class is nearly universal, not just 89/119. Both findings route to TOPO-T3-P2-G1 (fold certificates) and the e4-arm R-leaf entry gap respectively. The first dispatch's worker wedged (provider stall, watchdog restart 1/3, ~2h lost); attempt 0002 completed.",
        "ts": "2026-09-24T18:40:00+00:00",
    },
    {
        "id": "TOPO-E4-FLOATARM",
        "verdict": "ACCEPTED",
        "commit": "e3c6ee30",
        "merge": "abcd6552",
        "attempts": 1,
        "fault": "PARTIAL-FITNESS",
        "note": "The E2(4) cleared control net + E4 derivative float arm, ACCEPTED AS DELIVERED with outcome FAILED_FITNESS (the packet's own honest verdict). Delivered: PairNet/build_pair_net (g_ijkl = w w'(P-Q), lazy per pair), E4 difference derivatives, typed refusals pole_in_domain + non_bicubic_pair, the e4_residual/e4_gradient production answer + e4_propose float Newton in the seed-direction dovetail (Krawczyk acceptance path untouched, choose-then-verify), the E4-vs-quotient-rule oracle, and census fields e4_newton_proposals/converged/proposal_basin. New suite lp_topo_e4_float 90 green; landed counters byte-identical (certified path untouched); independently re-verified at the slot wt and at merged HEAD. FITNESS: FAILED on 105/147 (and 108/144) - proposals revived ONLY on the gate-bypass class 89/119 (16620/14960, 100% converged, basin >=1e-2) vs the 0/33480 baseline; the R-leaf pairs' interior_critical_seeds entry never reaches the e4 arm (integration gap - BOOKED as follow-up with T3). Aggregate 38880/38880. Combined with S1's dodge finding, the residual on the 4 R-leaf pairs is now isolated to Krawczyk certification of genuine fold structure at current radii/entry paths - exactly TOPO-T3-P2-G1's territory; the certified radius ladder remains the standing open experiment. Row still refuses E_UNSUPPORTED_ENVELOPE at admission (separate layer, unchanged).",
        "ts": "2026-09-24T18:41:00+00:00",
    },
]

with io.open('loop/LEDGER.jsonl', 'a', encoding='utf-8', newline='') as f:
    for r in rows:
        f.write(json.dumps(r) + '\n')

# registry flips
path = 'loop/PACKETS.jsonl'
lines = io.open(path, encoding='utf-8').read().splitlines()
for i, line in enumerate(lines):
    if not line.strip():
        continue
    try:
        obj = json.loads(line)
    except Exception:
        continue
    if obj.get('id') == 'TOPO-S1-DODGE' and obj.get('status') != 'DONE':
        obj['status'] = 'DONE'
        obj['note'] += ' | LANDED 2026-09-24 (merge pre-E4 parent of abcd6552): fitness FAILED honestly (dodge hypothesis falsified - 20/20 candidates, R leaves persist; totality violations on all 141 refused pairs). Findings route to T3-P2-G1.'
        lines[i] = json.dumps(obj)
    if obj.get('id') == 'TOPO-E4-FLOATARM' and obj.get('status') != 'DONE':
        obj['status'] = 'DONE'
        obj['note'] += ' | LANDED 2026-09-24 (abcd6552): FAILED_FITNESS honestly recorded - proposals revived on 89/119 only; R-leaf entry gap booked with T3-P2-G1.'
        lines[i] = json.dumps(obj)
with io.open(path, 'w', encoding='utf-8', newline='') as f:
    f.write('\n'.join(lines) + '\n')

for line in io.open(path, encoding='utf-8'):
    if line.strip():
        o = json.loads(line)
        if o.get('id') in ('TOPO-S1-DODGE', 'TOPO-E4-FLOATARM'):
            print(o['id'], o['status'])
print('ledger rows:', len(rows))
