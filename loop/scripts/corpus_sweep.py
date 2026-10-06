"""Corpus sweep: one instrumented run per manifest row, producing the corpus-wide gate map.

Serial door runs (the driver enforces), 300s ceiling each, run-1 only -
map-grade, not census-grade. Refusals are recorded with their codes;
walls and verdicts land in the summary. Rows already walked this era
(monocoque, engine_cover) are skipped - their census-8 files are the
record.
"""
import json
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
MANIFEST = REPO / "corpus" / "ttc" / "MANIFEST.json"
OUT = REPO / "loop" / "results"
SKIP = {"f1/monocoque", "f1/engine_cover"}

m = json.loads(MANIFEST.read_text(encoding="utf-8-sig"))
rows = m if isinstance(m, list) else m.get("rows", m)
ids = [r.get("id") or r for r in rows] if isinstance(rows, list) else list(rows)

summary = []
for rid in ids:
    if rid in SKIP:
        continue
    slug = rid.replace("/", "__")
    out = OUT / f"SWEEP-8-{slug}.json"
    if out.exists():
        print(f"skip (exists): {rid}", flush=True)
        continue
    t0 = time.time()
    try:
        proc = subprocess.run(
            [sys.executable, str(REPO / "loop" / "scripts" / "census_row_driver.py"),
             "--row", rid, "--out", str(out), "--id", f"SWEEP-8-{slug}",
             "--ceiling", "300", "--runs", "1", "--skip-build"],
            capture_output=True, text=True, timeout=1200,
        )
        rc = proc.returncode
    except subprocess.TimeoutExpired:
        rc = "outer_timeout"
    wall = time.time() - t0
    verdict = "?"
    refusal = ""
    if out.exists():
        try:
            d = json.loads(out.read_text(encoding="utf-8-sig"))
            verdict = d.get("verdict", "?")
            s = json.dumps(d)
            if "deviation_uncertified" in s:
                refusal = "deviation_uncertified"
            elif "E_UNSUPPORTED_ENVELOPE" in s:
                refusal = "E_UNSUPPORTED_ENVELOPE"
            for key in ("door_refusal_message", "facts_detail"):
                if not refusal and d.get(key):
                    refusal = str(d[key])[:60]
        except Exception as e:
            verdict = f"parse_error:{e}"
    summary.append({"row": rid, "verdict": verdict, "refusal": refusal,
                    "driver_wall_s": round(wall, 1), "rc": rc})
    print(f"{rid}: {verdict} {refusal} ({wall:.0f}s)", flush=True)
    (REPO / "loop" / "results" / "SWEEP-8-SUMMARY.json").write_text(
        json.dumps(summary, indent=1), encoding="utf-8")

print("SWEEP COMPLETE", flush=True)
