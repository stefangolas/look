#!/usr/bin/env python3
"""REWORK-7 item 5: re-run the 13 FLOW-1 rows on the current code.

Writes loop/geomap/pathfix1/rows_rework7.csv, one row at a time, and prints the
change against rows.csv. It does not commit and does not touch rows.csv.

    python loop/geomap/pathfix1/rework7_rows.py \
        --flow1-exe target/quick/deps/flow1_cells-*.exe \
        --sweep-exe target/quick/deps/sweep_row-*.exe
"""
import argparse
import time
from pathlib import Path

import stage5_rows as s

HERE = Path(__file__).resolve().parent


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--flow1-exe", required=True)
    parser.add_argument("--sweep-exe", required=True)
    parser.add_argument("--timeout", type=float, default=5400.0)
    args = parser.parse_args()

    out_path = HERE / "rows_rework7.csv"
    done_rows = s.read_rows(out_path)
    done = {row["row"] for row in done_rows}
    baseline = {row["row"]: row for row in s.read_rows(HERE / "rows.csv")}
    population = s.sweep_rows.all_rows(True)
    by_name = {row["row"]: row for row in population}

    if not out_path.is_file():
        s.write_rows(out_path, [])

    for name in sorted(s.FLOW1):
        if name in done:
            continue
        started = time.time()
        flow1 = s.run_flow1(args.flow1_exe, name, args.timeout)
        sweep = s.run_sweep(args.sweep_exe, by_name[name], args.timeout)
        record = s.row_of(name, flow1, sweep)
        done_rows.append(record)
        s.write_rows(out_path, done_rows)
        old = baseline.get(name, {})
        changed = {
            key: (old.get(key), record.get(key))
            for key in ("stage", "faces", "triangles", "volume", "refusal_class", "unpaired_cells")
            if old.get(key) != record.get(key)
        }
        print(
            f"{name}: {record} ({time.time() - started:.1f}s) changed={changed}",
            flush=True,
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
