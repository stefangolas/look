"""Post-BC-076 wired census: the real funnel over mono (section-4) then all 40 rows.

BC-076 (merge 6729ed1e) routed the tree-walk through the C2 policy entry;
this sweep measures every row's verdict through the REAL funnel (no
dry-trace): constructed / typed-located refusal, per row. Mono first as
the BC-090 section-4 run (ceiling 900, 2 runs, determinism bar), then the
remaining rows at 120s ceiling, 1 run each. Resumable; new prefix
SWEEP-WIRED (the SWEEP-BC artifacts at e7d3edb0 remain archived as the
pre-wiring baseline).
"""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(r"C:\Users\stefa\look")
CARGOQ = str(REPO / "loop" / "cargoq")
DRIVER = REPO / "loop" / "scripts" / "census_row_driver.py"
OUTDIR = REPO / "loop" / "results"


def main():
    with open(REPO / "corpus" / "ttc" / "MANIFEST.json", encoding="utf-8") as fh:
        manifest = json.load(fh)["rows"]
    row_ids = [r["id"] for r in manifest
               if r["id"].startswith("f1/") or r["id"].startswith("hypercar/")]
    print(f"wired census: {len(row_ids)} rows, real funnel (no dry-trace), "
          f"mono section-4 first", flush=True)

    env = dict(os.environ)
    env["PATH"] = CARGOQ + os.pathsep + env.get("PATH", "")

    built = False
    t0 = time.time()

    def run_row(row_id, out, cid, ceiling, runs, skip_build):
        args = [sys.executable, str(DRIVER), "--row", row_id, "--out", str(out),
                "--id", cid, "--ceiling", str(ceiling), "--runs", str(runs)]
        if skip_build:
            args.append("--skip-build")
        return subprocess.run(args, cwd=str(REPO), env=env).returncode

    # 1. The monocoque section-4 run: real funnel, 900s, 2 runs.
    out = OUTDIR / "BC-090-RUN2.json"
    if not out.exists():
        print("[section-4] f1/monocoque (with pyd build, ceiling 900, runs 2) ...", flush=True)
        rc = run_row("f1/monocoque", out, "BC-090-RUN2", 900, 2, False)
        print(f"  section-4 rc={rc} -> {out.name}", flush=True)
        built = True

    # 2. Every row through the real funnel at 120s.
    done, failed = 0, 0
    for i, row_id in enumerate(row_ids, 1):
        tag = row_id.replace("/", "__")
        out = OUTDIR / f"SWEEP-WIRED-{tag}.json"
        if out.exists() and out.stat().st_size > 200:
            done += 1
            continue
        rc = run_row(row_id, out, f"SWEEP-WIRED-{tag}", 120, 1, built)
        if rc == 0 and out.exists():
            done += 1
        else:
            failed += 1
        print(f"[{i}/{len(row_ids)}] {row_id}: rc={rc} (elapsed {int(time.time()-t0)}s)", flush=True)

    print(f"WIRED CENSUS COMPLETE: section-4 + {done} rows done, {failed} failed, "
          f"wall {int(time.time()-t0)}s", flush=True)


if __name__ == "__main__":
    main()
