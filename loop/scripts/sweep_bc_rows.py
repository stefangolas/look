"""Sweep BC-BC010-style dry-trace censuses over all f1 + hypercar rows.

Owner directive 2026-10-09: 120 s ceiling per row, 1 run per row, dry-trace
(LOOK_DRY_TRACE) so every row yields an op/stage inventory, not a refusal
boundary. The release pyd is built ONCE (first row, no --skip-build); every
later row reuses it via --skip-build. All cargo goes through the cargoq shim
(PATH prepended here - bypass discipline). Resumable: rows with an existing
non-trivial --out file are skipped.
"""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
CARGOQ = REPO / "loop" / "cargoq"
DRIVER = REPO / "loop" / "scripts" / "census_row_driver.py"
OUTDIR = REPO / "loop" / "results"
CEILING = "120"
PREFIX = "SWEEP-BC"

def main():
    with open(REPO / "corpus" / "ttc" / "MANIFEST.json", encoding="utf-8") as fh:
        manifest = json.load(fh)["rows"]
    row_ids = [r["id"] for r in manifest
               if r["id"].startswith("f1/") or r["id"].startswith("hypercar/")]
    print(f"sweep: {len(row_ids)} rows (f1 + hypercar), ceiling {CEILING}s, dry-trace", flush=True)

    env = dict(os.environ)
    env["PATH"] = str(CARGOQ) + os.pathsep + env.get("PATH", "")

    built = False
    done, failed = [], []
    t0 = time.time()
    for i, row_id in enumerate(row_ids, 1):
        tag = row_id.replace("/", "__")
        out = OUTDIR / f"{PREFIX}-{tag}.json"
        if out.exists() and out.stat().st_size > 200:
            print(f"[{i}/{len(row_ids)}] {row_id}: already swept, skipping", flush=True)
            done.append(row_id)
            continue
        args = [sys.executable, str(DRIVER),
                "--row", row_id, "--out", str(out),
                "--id", f"{PREFIX}-{tag}",
                "--ceiling", CEILING, "--runs", "1", "--dry-trace"]
        if built:
            args.append("--skip-build")
        print(f"[{i}/{len(row_ids)}] {row_id} {'(with pyd build)' if not built else ''} ...", flush=True)
        rc = subprocess.run(args, cwd=str(REPO), env=env).returncode
        if rc == 0 and out.exists():
            done.append(row_id)
        else:
            failed.append((row_id, rc))
        built = True
        print(f"  elapsed {int(time.time()-t0)}s, done={len(done)} failed={len(failed)}", flush=True)

    print(f"SWEEP COMPLETE: {len(done)} ok, {len(failed)} failed, wall {int(time.time()-t0)}s", flush=True)
    for row_id, rc in failed:
        print(f"  FAILED {row_id} rc={rc}", flush=True)

if __name__ == "__main__":
    main()
