#!/usr/bin/env python3
"""Say whether this machine is quiet enough for a recorded timing.

Prints one JSON line. Record it beside every timing, before and after the run,
so a contaminated number marks itself (2026-11-05: V6HOIST-1's timing was spoiled
by a concurrent build and nothing said so at the time).

    python loop/scripts/busy_check.py           # exit 0 quiet, 1 busy, 2 unknown
"""
import csv
import json
import subprocess
import sys

BUILD_PROCESSES = {"rustc.exe", "cargo.exe", "cargo-nextest.exe", "link.exe", "ld.lld.exe"}
BUSY_CPU_PERCENT = 15.0  # H-3: judgment, recorded with the result so it can be re-read


def build_processes() -> dict[str, int]:
    out = subprocess.run(
        ["tasklist", "/FO", "CSV", "/NH"], capture_output=True, text=True
    ).stdout
    counts: dict[str, int] = {}
    for row in csv.reader(out.splitlines()):
        if row and row[0].lower() in BUILD_PROCESSES:
            counts[row[0].lower()] = counts.get(row[0].lower(), 0) + 1
    return counts


def cpu_percent() -> float | None:
    out = subprocess.run(
        ["typeperf", r"\Processor(_Total)\% Processor Time", "-sc", "5", "-si", "1"],
        capture_output=True, text=True,
    ).stdout
    values = []
    for row in csv.reader(out.splitlines()):
        if len(row) == 2:
            try:
                values.append(float(row[1]))
            except ValueError:
                pass
    return sum(values) / len(values) if values else None


def main() -> int:
    builds = build_processes()
    cpu = cpu_percent()
    quiet = not builds and cpu is not None and cpu < BUSY_CPU_PERCENT
    print(json.dumps({
        "quiet": quiet, "cpu_percent": cpu, "build_processes": builds,
        "busy_cpu_percent": BUSY_CPU_PERCENT,
    }))
    if cpu is None:
        return 2
    return 0 if quiet else 1


if __name__ == "__main__":
    sys.exit(main())
