"""Realize a batch of trees in one process, one JSON line per case.

usage: python worker.py EXTDIR CASES.jsonl OUT.jsonl [SKIP_IDS...]

Each input line is {"id": str, "tree": {...}}. Each output line is
{"id", "ok", "volume" | "refusal", "seconds"}, flushed per case, so a
parent that kills a hung worker knows exactly which case hung.
"""
import json
import os
import sys
import time

ext, cases_path, out_path = sys.argv[1], sys.argv[2], sys.argv[3]
skip = set(sys.argv[4:])
sys.path.insert(0, ext)
import truck123d as t  # noqa: E402

done = set()
try:
    with open(out_path, encoding="utf-8") as f:
        done = {json.loads(line)["id"] for line in f if line.strip()}
except FileNotFoundError:
    pass

with open(cases_path, encoding="utf-8") as cases, open(out_path, "a", encoding="utf-8") as out:
    for line in cases:
        case = json.loads(line)
        if case["id"] in done or case["id"] in skip:
            continue
        out.write(json.dumps({"id": case["id"], "started": True}) + "\n")
        out.flush()
        diag = os.environ.get("LOOK_DIAG")
        d0 = os.path.getsize(diag) if diag and os.path.exists(diag) else 0
        t0 = time.time()
        try:
            facts = json.loads(t.bd_realize_facts(json.dumps(case["tree"])))
            record = {"id": case["id"], "ok": True, "volume": facts.get("volume")}
            for key in (
                "area",
                "faces",
                "edges",
                "shells",
                "components",
                "euler_characteristic",
                "normalized_euler_characteristic",
                "open_edges",
                "nonmanifold_edges",
                "pinch_vertices",
                "irregular_vertex_links",
            ):
                if key in facts:
                    record[key] = facts[key]
        except Exception as exc:  # a typed refusal crosses as an exception
            record = {"id": case["id"], "ok": False, "refusal": str(exc)[:600]}
        record["seconds"] = round(time.time() - t0, 3)
        if diag:
            record["diag"] = [d0, os.path.getsize(diag) if os.path.exists(diag) else d0]
        out.write(json.dumps(record) + "\n")
        out.flush()
