import json
from datetime import datetime, timezone

LEDGER = "loop/LEDGER.jsonl"
REG = "loop/PACKETS.jsonl"

row = {
    "id": "RZ-66",
    "verdict": "ACCEPTED",
    "commit": "a259b6cb",
    "merge": "pending",
    "attempts": 1,
    "checks": "Worker: fmt/check green; shapeops lib 162 passed (1 filtered step_import); contact suite 19/19 with failing-then-passing proof (base: 17/2 - the two new pins fail on HEAD^ face_bbox; fix: 19/0); differential mono 2x; analytic row witness 0xa05207be412bc275 bit-identical. Orchestrator merged-HEAD: qcheck -p truck-shapeops --all-targets exit 0; contact tests 19/19; the_recorded_mono_pair 2/2 (trace-crossed=176, cover tier unchanged).",
    "note": "face_bbox now returns a certified enclosure of the face's carrier image: the RationalNet control-net hull (each bound widened next_down/next_up) UNIONED with the exact corner hull - all-Line faces stay bit-identical, net-less non-line faces keep the defensive corner hull with a recorded undecidable-enclosure note. Design note (sound): union, not substitution - a net-only hull REMOVED one pre-existing pair, breaking the pair-set-grows differential; the union keeps the screen monotone. Differential run MANDATORY and done: mono pair set 188->192 (+4 unresolved broadphase pairs, 0 removed, no class changes; undecidable endpoints 136->152 = the 4 new pairs' ends); analytic box row bit-identical. F3 hypothesis 1 (broadphase exclusion certificates) SATISFIED - the TT-2 coverage audit's citation is unblocked. Consequence: every pre-RZ-66 census count was pair-set-relative to the audited hole; the census matrix re-runs at this HEAD. Scope: exactly nary.rs + contact.rs.",
    "ts": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S+00:00"),
}

def read_jsonl(p):
    with open(p, "r", encoding="utf-8-sig") as f:
        return [json.loads(l) for l in f if l.strip()]

# ledger
ledger = read_jsonl(LEDGER)
if not any(r.get("id") == "RZ-66" for r in ledger):
    with open(LEDGER, "a", encoding="utf-8") as f:
        f.write(json.dumps(row, ensure_ascii=False) + "\n")

# registry
rows = read_jsonl(REG)
hit = [r for r in rows if r.get("id") == "RZ-66"]
assert len(hit) == 1, f"expected 1 RZ-66 row, got {len(hit)}"
assert hit[0]["status"] == "READY", f"RZ-66 status {hit[0]['status']}"
hit[0]["status"] = "DONE"
hit[0]["note"] = hit[0]["note"] + f" | DONE {row['ts']}: adjudicated ACCEPTED attempt 1; merge + loop/results/RZ-66.json + LEDGER."
with open(REG, "w", encoding="utf-8", newline="\n") as f:
    for r in rows:
        f.write(json.dumps(r, ensure_ascii=False) + "\n")

# fresh-read verification
ledger2 = read_jsonl(LEDGER)
rz = [r for r in ledger2 if r.get("id") == "RZ-66"]
assert rz and rz[0]["verdict"] == "ACCEPTED"
reg2 = read_jsonl(REG)
assert [r for r in reg2 if r.get("id") == "RZ-66"][0]["status"] == "DONE"
print(f"OK ledger rows={len(ledger2)} registry rows={len(reg2)} RZ-66=DONE (fresh read)")
