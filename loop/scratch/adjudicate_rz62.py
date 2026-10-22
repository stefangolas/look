import json, sys
from datetime import datetime, timezone

LEDGER = "loop/LEDGER.jsonl"
REG = "loop/PACKETS.jsonl"

row = {
    "id": "RZ-62",
    "verdict": "ACCEPTED",
    "commit": "f42f48fa",
    "merge": "pending",
    "attempts": 1,
    "checks": "Worker: fmt/check green; shapeops lib 149 passed (1 filtered step_import); truck123d lib 182 passed; G11 determinism (two nary_contact runs carry identical chains); retained boxes 10538 == RZ-56 chart count. Orchestrator merged-HEAD: fmt --all --check exit 0; qcheck -p truck-shapeops --all-targets exit 0; trace_census unit tests 5/5; the_recorded_mono_pair tests 2/2 reproducing the RESULT verbatim (crossed_faces=176, endpoint_class interior:1012 boundary-adjacent:276 undecidable:136, maximal_chains=644 retained_boxes=10538, simple_arc fraction 0.056818).",
    "note": "TT-1 lands: certify_intersection retains its accepted Krawczyk 4D boxes as a CertifiedTraceChain (per-link (u,v,s,t) enclosure + uniqueness witness + guard-box adjacency); PairOutcome::Certified carries the chain; the census classifies chain ends from per-face footprint projections. DONE-WHEN MET: every certified chain end classified (1288/1288: 1012 interior, 276 boundary-adjacent, 0 certified-undecidable); the simple-arc question ANSWERED on the real mono pair at 10/176 = 0.0568 (10 simple-arc candidate faces of 176); the 136 residual undecidables are unresolved-broadphase-pair ends, itemized by reason. Outcome table: primary row 'chains end interior / branch frequently' HIT -> the general-arrangement case dominates; Stage A1 ordering confirmed per the build-spec matrix. Honesty note (recorded): the chain is the accepted-box sequence, not an exhaustive Bernstein atlas - acceptance unchanged. Scope: 5 files, exactly the write_allow set; no golden/claim changes.",
    "ts": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S+00:00"),
}

# --- ledger append ---
with open(LEDGER, "r", encoding="utf-8-sig") as f:
    before = [json.loads(l) for l in f if l.strip()]
already_ledger = any(r.get("id") == "RZ-62" for r in before)
if not already_ledger:
    with open(LEDGER, "a", encoding="utf-8") as f:
        f.write(json.dumps(row, ensure_ascii=False) + "\n")

# --- registry update ---
with open(REG, "r", encoding="utf-8-sig") as f:
    rows = [json.loads(l) for l in f if l.strip()]
n_before = len(rows)
hit = [r for r in rows if r.get("id") == "RZ-62"]
assert len(hit) == 1, f"expected exactly 1 RZ-62 row, got {len(hit)}"
if hit[0]["status"] == "READY":
    hit[0]["status"] = "DONE"
    hit[0]["note"] = hit[0]["note"] + f" | DONE {row['ts']}: adjudicated ACCEPTED attempt 1; merge + loop/results/RZ-62.json + LEDGER."
    with open(REG, "w", encoding="utf-8", newline="\n") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")

# --- fresh-read verification (the registry-revert trap) ---
with open(LEDGER, "r", encoding="utf-8-sig") as f:
    after_ledger = [json.loads(l) for l in f if l.strip()]
with open(REG, "r", encoding="utf-8-sig") as f:
    after_reg = [json.loads(l) for l in f if l.strip()]
assert any(r.get("id") == "RZ-62" and r.get("verdict") == "ACCEPTED" for r in after_ledger)
assert len(after_reg) == n_before
rz62 = [r for r in after_reg if r.get("id") == "RZ-62"]
assert rz62[0]["status"] == "DONE", "fresh read: RZ-62 not DONE"
done_count = sum(1 for r in after_reg if r["status"] == "DONE")
print(f"OK ledger rows={len(after_ledger)} registry rows={len(after_reg)} RZ-62=DONE (fresh read) done_total={done_count}")
