"""Corpus sweep: one instrumented run per manifest row, producing the corpus-wide gate map.

Serial door runs (the driver enforces), 300s ceiling each, run-1 only -
map-grade, not census-grade. Refusals are recorded with their codes;
walls and verdicts land in the summary. Rows already walked this era
(monocoque, engine_cover) are skipped - their census-8 files are the
record.

Spawn-death guard (LP-ORACLE-COMPOSITES-1). A battery spawned during a
disk/RAM crunch dies at spawn with an empty log and a nonzero exit and no
result file (STATE.md session-60 known issue 8). The sweep now: (a) preflights
the free disk floor before every row, (b) removes the driver's per-row pyd/STL
staging after every row so the %TEMP% tree cannot accumulate, and (c) retries a
fast/empty-return driver once after cleaning its staging. The 8 hypercar rows
that recorded `? (0s)` at the tail were this class, not pipeline verdicts.

Usage::

    python loop/scripts/corpus_sweep.py                 # every manifest row
    python loop/scripts/corpus_sweep.py --rows a/b,c/d  # named rows only
"""
import json
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
MANIFEST = REPO / "corpus" / "ttc" / "MANIFEST.json"
OUT = REPO / "loop" / "results"
SKIP = {"f1/monocoque", "f1/engine_cover"}

# The driver's documented exit codes; anything else on a fast/empty return is a
# spawn death (not a verdict) and is retried once.
DRIVER_CODES = {0, 2, 3, 4, 5, 6}
MIN_FREE_DISK_GB = 2.0
STAGE_ROOT = Path(tempfile.gettempdir()) / "opencode"

m = json.loads(MANIFEST.read_text(encoding="utf-8-sig"))
rows = m if isinstance(m, list) else m.get("rows", m)
ids = [r.get("id") or r for r in rows] if isinstance(rows, list) else list(rows)

selected = None
if "--rows" in sys.argv:
    index = sys.argv.index("--rows")
    if index + 1 < len(sys.argv):
        selected = {v for v in sys.argv[index + 1].split(",") if v}


def free_disk_gb():
    try:
        return shutil.disk_usage(str(REPO)).free / (1024.0 ** 3)
    except OSError:
        return float("inf")


def clean_stage(slug):
    shutil.rmtree(STAGE_ROOT / f"pyd-census-{slug}", ignore_errors=True)


def run_driver(rid, slug, out):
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
    return rc, time.time() - t0


def read_verdict(out):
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
    return verdict, refusal


summary = []
for rid in ids:
    if selected is not None and rid not in selected:
        continue
    if rid in SKIP:
        continue
    slug = rid.replace("/", "__")
    out = OUT / f"SWEEP-8-{slug}.json"
    if out.exists():
        print(f"skip (exists): {rid}", flush=True)
        continue

    free = free_disk_gb()
    if free < MIN_FREE_DISK_GB:
        summary.append({"row": rid, "verdict": "spawn_preflight",
                        "refusal": f"free_disk_gb={free:.2f}",
                        "driver_wall_s": 0.0, "rc": None})
        print(f"{rid}: spawn_preflight free_disk_gb={free:.2f} (< {MIN_FREE_DISK_GB})",
              flush=True)
        (OUT / "SWEEP-8-SUMMARY.json").write_text(
            json.dumps(summary, indent=1), encoding="utf-8")
        continue

    rc, wall = run_driver(rid, slug, out)
    clean_stage(slug)
    verdict, refusal = read_verdict(out)
    # A spawn death returns a code the driver never books and leaves no result:
    # clean the staging and retry once (STATE.md known issue 8).
    if verdict == "?" and rc not in DRIVER_CODES and wall < 5.0 and not out.exists():
        print(f"{rid}: spawn death (rc={rc} {wall:.1f}s), retrying once", flush=True)
        clean_stage(slug)
        time.sleep(2.0)
        rc, wall = run_driver(rid, slug, out)
        clean_stage(slug)
        verdict, refusal = read_verdict(out)

    summary.append({"row": rid, "verdict": verdict, "refusal": refusal,
                    "driver_wall_s": round(wall, 1), "rc": rc})
    print(f"{rid}: {verdict} {refusal} ({wall:.0f}s)", flush=True)
    (OUT / "SWEEP-8-SUMMARY.json").write_text(
        json.dumps(summary, indent=1), encoding="utf-8")

print("SWEEP COMPLETE", flush=True)
