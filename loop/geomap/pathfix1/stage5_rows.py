#!/usr/bin/env python3
"""PATHFIX-1 Stage 5 measurement: the 13 FLOW-1 rows, then SWEEP tier 1.

One fresh process per row. Each result is appended to rows.csv as soon as it
finishes and committed, so a stopped session loses nothing. Row controls go
first. Run with the quick-profile test executables:

    python loop/geomap/pathfix1/stage5_rows.py \
        --flow1-exe target/quick/deps/flow1_cells-*.exe \
        --sweep-exe target/quick/deps/sweep_row-*.exe
"""
import argparse
import csv
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(ROOT / "loop" / "scripts"))
import sweep_rows  # noqa: E402

FIELDS = ["row", "stage", "faces", "triangles", "volume", "refusal_class", "unpaired_cells"]
FLOW1 = {
    "f1/grown/blister_skin",
    "f1/grown/rim_bead_skin",
    "f1/grown/headrest_shoulder_skin",
    "f1/ladder/01_blister",
    "f1/ladder/02_rim_bead",
    "f1/ladder/07_wb_upper_aft",
    "f1/ladder/09_wb_lower_fwd",
    "f1/ladder/15_hoop",
    "f1/engine_cover_core",
    "f1/engine_cover_sheets",
    "f1/track_rod_left",
    "f1/mono_downstream/wb_upper_aft",
    "f1/loft_cut_pair",
}
CONTROLS = [
    {
        "row": "control:f1/ladder/00_cut",
        "stage": "control_pass",
        "faces": "3570",
        "triangles": "18038",
        "volume": "607077601.6857116",
        "refusal_class": "none",
        "unpaired_cells": "",
    },
    {
        "row": "control:f1/ladder/01_blister",
        "stage": "control_pass",
        "faces": "3646",
        "triangles": "24458",
        "volume": "613140002.7755208",
        "refusal_class": "none",
        "unpaired_cells": "",
    },
]


def safe(row: str) -> str:
    return row.replace("/", "__")


def read_rows(path: Path) -> list[dict]:
    if not path.is_file():
        return []
    with path.open(encoding="utf-8", newline="") as handle:
        return list(csv.DictReader(handle))


def write_rows(path: Path, rows: list[dict]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=FIELDS)
        writer.writeheader()
        writer.writerows(rows)


def commit(path: Path, row: str) -> None:
    subprocess.run(["git", "add", str(path)], cwd=ROOT, capture_output=True)
    subprocess.run(
        ["git", "commit", "-m", f"PATHFIX-1 Stage 5 measurement: {row}"],
        cwd=ROOT,
        capture_output=True,
    )


def run_flow1(exe: str, row: str, timeout: float) -> dict | None:
    out = HERE / "stage5" / "flow1" / safe(row)
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ)
    env.update(FLOW1_OUT=str(out), FLOW1_ONLY=row, RUST_BACKTRACE="0")
    started = time.time()
    try:
        proc = subprocess.run(
            [exe, "--ignored", "--exact", "flow1_measure", "--nocapture", "--test-threads=1"],
            cwd=ROOT / "truck123d",
            env=env,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        return {"stage": "timed_out", "unpaired": "", "excluded": "", "wall": round(time.time() - started, 1)}
    summary_path = out / "summary.json"
    if not summary_path.is_file():
        tail = (proc.stderr or proc.stdout or "").strip().splitlines()[-1:]
        return {"stage": "crashed", "unpaired": "", "excluded": "", "wall": round(time.time() - started, 1), "detail": tail}
    summary = json.loads(summary_path.read_text(encoding="utf-8"))
    entry = (summary.get("rows") or {}).get(row) or {}
    return {
        "stage": entry.get("stage", "unknown"),
        "unpaired": entry.get("unpaired", ""),
        "excluded": entry.get("excluded", ""),
        "wall": round(time.time() - started, 1),
    }


def run_sweep(exe: str, row: dict, timeout: float) -> dict:
    spec_dir = HERE / "stage5" / "specs"
    out_dir = HERE / "stage5" / "sweep"
    tmp_dir = HERE / "stage5" / "tmp"
    for directory in (spec_dir, out_dir, tmp_dir):
        directory.mkdir(parents=True, exist_ok=True)
    spec_path = spec_dir / f"{safe(row['row'])}.json"
    out_path = out_dir / f"{safe(row['row'])}.json"
    private = tmp_dir / safe(row["row"])
    shutil.rmtree(private, ignore_errors=True)
    private.mkdir(parents=True, exist_ok=True)
    spec_path.write_text(json.dumps(row), encoding="utf-8")
    env = dict(os.environ)
    env.update(
        SWEEP_ROW_SPEC=str(spec_path),
        SWEEP_OUT=str(out_path),
        TEMP=str(private),
        TMP=str(private),
        RUST_BACKTRACE="0",
    )
    started = time.time()
    try:
        subprocess.run(
            [exe, "--ignored", "--exact", "sweep_one_row", "--nocapture"],
            cwd=ROOT / "truck123d",
            env=env,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        return {"outcome": "timed_out", "timeout_s": timeout, "process_wall_s": round(time.time() - started, 1)}
    finally:
        shutil.rmtree(private, ignore_errors=True)
    if out_path.is_file():
        record = json.loads(out_path.read_text(encoding="utf-8"))
    else:
        record = {"outcome": "crashed", "process_wall_s": round(time.time() - started, 1)}
    record["process_wall_s"] = round(time.time() - started, 1)
    return record


def row_of(name: str, flow1: dict | None, sweep: dict) -> dict:
    outcome = sweep.get("outcome", "unknown")
    stage = "unknown"
    refusal = ""
    faces = triangles = volume = ""
    if outcome == "constructed":
        stage = "passed_R4"
        result = sweep.get("result") or {}
        faces = result.get("faces", "")
        triangles = result.get("triangles", "")
        volume = result.get("faceted_volume", "")
        refusal = "constructed"
    elif outcome == "refused":
        refusal_obj = sweep.get("refusal") or {}
        stage = refusal_obj.get("stage", "refused")
        refusal = refusal_obj.get("kind", "refused")
    elif outcome in ("timed_out", "crashed"):
        stage = outcome
        refusal = outcome
    if flow1:
        stage = flow1.get("stage", stage)
    unpaired = flow1.get("unpaired", "") if flow1 else ""
    return {
        "row": name,
        "stage": stage,
        "faces": faces,
        "triangles": triangles,
        "volume": volume,
        "refusal_class": refusal,
        "unpaired_cells": unpaired,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--flow1-exe", required=True)
    parser.add_argument("--sweep-exe", required=True)
    parser.add_argument("--flow1-timeout", type=float, default=5400.0)
    parser.add_argument("--tier1-timeout", type=float, default=120.0)
    args = parser.parse_args()

    rows_path = HERE / "rows.csv"
    existing = read_rows(rows_path)
    if not existing:
        write_rows(rows_path, CONTROLS)
        existing = list(CONTROLS)
        subprocess.run(["git", "add", str(rows_path)], cwd=ROOT, capture_output=True)
        subprocess.run(
            ["git", "commit", "-m", "PATHFIX-1 Stage 5 measurement: row controls"],
            cwd=ROOT,
            capture_output=True,
        )
    done = {row["row"] for row in existing}
    population = sweep_rows.all_rows(True)
    by_name = {row["row"]: row for row in population}

    for name in sorted(FLOW1):
        if name in done:
            continue
        flow1 = run_flow1(args.flow1_exe, name, args.flow1_timeout)
        sweep = run_sweep(args.sweep_exe, by_name[name], args.flow1_timeout)
        record = row_of(name, flow1, sweep)
        existing.append(record)
        done.add(name)
        write_rows(rows_path, existing)
        commit(rows_path, name)
        print(f"{name}: {record} ({time.strftime('%H:%M:%S')})", flush=True)

    for name, spec in by_name.items():
        if name in done:
            continue
        sweep = run_sweep(args.sweep_exe, spec, args.tier1_timeout)
        record = row_of(name, None, sweep)
        existing.append(record)
        done.add(name)
        write_rows(rows_path, existing)
        if len(existing) % 3 == 0:
            commit(rows_path, name)
        print(f"{name}: {record} ({time.strftime('%H:%M:%S')})", flush=True)

    write_rows(rows_path, existing)
    commit(rows_path, "tier 1 complete")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
