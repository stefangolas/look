#!/usr/bin/env python3
"""Run verifies one after another in a process that outlives the session.

2026-11-05: a verify started as a session background job died with the session,
and nothing restarted or reported it for five hours. This runner is detached,
so a dead session costs nothing: the queue finishes and its log says what
happened. It only runs verify.py; merging stays with the orchestrator.

    python loop/verify_queue.py --after-pid 21604 9:RENDER-1:e498d9e6 [slot:packet:base ...]

Each item is slot:packet-id:base[:GATES], where GATES is verify's --only list.
Before each item the queue waits for verify's 15 GB disk floor, pruning only the
test scratch dirs clean_stale.sh already allows (untouched for 2 h). A verdict other than ACCEPTED does not stop
the queue: the items are independent, and the next is still worth having.
Log: loop/verify_queue.log. Each verify's output: loop/slots/N/verify_queue_<id>.log.
"""
import argparse
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LOG = ROOT / "loop" / "verify_queue.log"
# verify.py exits 1 for REJECTED, and so does a refused preflight or a traceback:
# the log carries the output's last line so a harness stop can't read as a verdict.
DISK_FLOOR_GB = 15
SCRATCH_PREFIXES = ("truck123d_", "ttc_harness_", "pb_parity")
SCRATCH_AGE_SECONDS = 2 * 3600
VERDICTS = {0: "ACCEPTED", 1: "REJECTED or harness stop", 2: "BLOCKED", 3: "PARTIAL (--only)"}


def log(message: str) -> None:
    with LOG.open("a", encoding="utf-8") as handle:
        handle.write(f"[{time.strftime('%m-%d %H:%M:%S')}] {message}\n")


def pid_alive(pid: int) -> bool:
    out = subprocess.run(
        ["tasklist", "/FI", f"PID eq {pid}", "/NH"], capture_output=True, text=True
    ).stdout
    return str(pid) in out


def prune_old_scratch() -> None:
    temp = os.environ.get("TEMP")
    if not temp:
        return
    cutoff = time.time() - SCRATCH_AGE_SECONDS
    for entry in os.scandir(temp):
        if entry.name.startswith(SCRATCH_PREFIXES) and entry.stat().st_mtime < cutoff:
            shutil.rmtree(entry.path, ignore_errors=True)


def wait_for_disk() -> None:
    announced = False
    while True:
        free_gb = shutil.disk_usage(ROOT).free / 1e9
        if free_gb >= DISK_FLOOR_GB:
            return
        if not announced:
            log(f"waiting for disk: {free_gb:.1f} GB free, floor {DISK_FLOOR_GB} GB")
            announced = True
        prune_old_scratch()
        time.sleep(120)


def parse_item(item: str) -> tuple[int, str, str, str | None]:
    parts = item.split(":")
    if len(parts) not in (3, 4) or not parts[0].isdigit() or not parts[1] or not parts[2]:
        raise SystemExit(f"bad item {item!r}: expected slot:packet:base[:GATES]")
    packet = ROOT / "loop" / "packets" / f"{parts[1]}.md"
    if not packet.is_file():
        raise SystemExit(f"no packet file {packet}")
    return int(parts[0]), parts[1], parts[2], parts[3] if len(parts) == 4 else None


def run_queue(after_pid: int | None, items: list[tuple[int, str, str, str | None]]) -> int:
    if after_pid is not None:
        log(f"waiting for pid {after_pid}")
        while pid_alive(after_pid):
            time.sleep(30)
    for slot, packet, base, gates in items:
        wait_for_disk()
        out = ROOT / "loop" / "slots" / str(slot) / f"verify_queue_{packet}.log"
        log(f"start {packet} slot {slot} base {base} gates {gates or 'all'}")
        only = ["--only", gates] if gates else []
        with out.open("w", encoding="utf-8") as handle:
            code = subprocess.run(
                [sys.executable, "loop/verify.py", "--slot", str(slot),
                 "--packet", f"loop/packets/{packet}.md", "--base", base, *only],
                cwd=ROOT, stdout=handle, stderr=subprocess.STDOUT,
            ).returncode
        tail = out.read_text(encoding="utf-8", errors="replace").strip().splitlines()[-1:]
        log(f"done {packet}: exit {code} {VERDICTS.get(code, 'UNKNOWN')}: {' '.join(tail)[:200]}")
    log("queue empty")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--after-pid", type=int)
    parser.add_argument("--foreground", action="store_true", help="run here, not detached")
    parser.add_argument("items", nargs="+")
    args = parser.parse_args()
    items = [parse_item(item) for item in args.items]
    if args.foreground:
        return run_queue(args.after_pid, items)
    command = [sys.executable, str(Path(__file__).resolve()), "--foreground"]
    if args.after_pid is not None:
        command += ["--after-pid", str(args.after_pid)]
    flags = 0
    if os.name == "nt":
        flags = subprocess.DETACHED_PROCESS | subprocess.CREATE_NEW_PROCESS_GROUP
    child = subprocess.Popen(
        command + args.items, cwd=ROOT, creationflags=flags, close_fds=True,
        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    print(f"queue detached as pid {child.pid}; log {LOG}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
