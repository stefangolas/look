#!/usr/bin/env python3
"""OCC wall time for the monocoque cut alone: skin - cavity, the same operands
the kernel's mono fixtures record, so it compares with `realize_tree` on the cut.

Plain build123d/OCC; no kernel or pyd is imported. Each run is a fresh process
(`--one`), so nothing is cached between runs. Run on an otherwise idle machine.

    python loop/scripts/occ_cut_timing.py --runs 3 --out loop/results/OCC-CUT-f1__monocoque.json
"""
import argparse
import json
import platform
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "corpus" / "ttc" / "trees" / "f1" / "src"
REFERENCE_VOLUME = 608_993_432.697_363_3  # loop/references/f1_monocoque_cut.json facts.cut.volume


def one() -> None:
    sys.path.insert(0, str(SRC))
    t0 = time.perf_counter()
    import build123d  # noqa: F401
    from lib.mono_tub import build_tub_operands

    t1 = time.perf_counter()
    skin, cavity = build_tub_operands()
    t2 = time.perf_counter()
    cut = skin - cavity
    t3 = time.perf_counter()
    print(json.dumps({
        "import_s": t1 - t0,
        "operands_s": t2 - t1,
        "cut_s": t3 - t2,
        "volume": cut.volume,
        "faces": len(cut.faces()),
    }))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--one", action="store_true")
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--out")
    args = ap.parse_args()
    if args.one:
        one()
        return 0
    runs = []
    for _ in range(args.runs):
        proc = subprocess.run(
            [sys.executable, __file__, "--one"], capture_output=True, text=True, cwd=str(SRC)
        )
        if proc.returncode != 0:
            print(proc.stderr[-2000:], file=sys.stderr)
            return 1
        runs.append(json.loads(proc.stdout.strip().splitlines()[-1]))
        print(runs[-1], flush=True)
    result = {
        "schema": "occ-cut-timing/1",
        "row": "f1/monocoque (skin - cavity only)",
        "machine": platform.processor(),
        "runs": runs,
        "volume_vs_reference_rel": (runs[0]["volume"] - REFERENCE_VOLUME) / REFERENCE_VOLUME,
    }
    if args.out:
        Path(args.out).write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
