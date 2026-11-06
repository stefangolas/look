#!/usr/bin/env python3
"""Run verifies one after another in a process that outlives the session.

2026-11-05: a verify started as a session background job died with the session,
and nothing restarted or reported it for five hours. This runner is detached,
so a dead session costs nothing: the queue finishes and its log says what
happened. It only runs verify.py; merging stays with the orchestrator.

    python loop/verify_queue.py --after-pid 21604 9:RENDER-1:e498d9e6 [slot:packet:base ...]

Each item is slot:packet-id:base. A verdict other than ACCEPTED does not stop
the queue: the items are independent, and the next is still worth having.
Log: loop/verify_queue.log. Each verify's output: loop/slots/N/verify_queue_<id>.log.
"""
import argparse
import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LOG = ROOT / "loop" / "verify_queue.log"
VERDICTS = {0: "ACCEPTED", 1: "REJECTED", 2: "BLOCKED"}


def log(message: str) -> None:
    with LOG.open("a", encoding="utf-8") as handle:
        handle.write(f"[{time.strftime('%m-%d %H:%M:%S')}] {message}\n")


def pid_alive(pid: int) -> bool:
    out = subprocess.run(
        ["tasklist", "/FI", f"PID eq {pid}", "/NH"], capture_output=True, text=True
    ).stdout
    return str(pid) in out


def parse_item(item: str) -> tuple[int, str, str]:
    parts = item.split(":")
    if len(parts) != 3 or not parts[0].isdigit() or not parts[1] or not parts[2]:
        raise SystemExit(f"bad item {item!r}: expected slot:packet:base")
    packet = ROOT / "loop" / "packets" / f"{parts[1]}.md"
    if not packet.is_file():
        raise SystemExit(f"no packet file {packet}")
    return int(parts[0]), parts[1], parts[2]


def run_queue(after_pid: int | None, items: list[tuple[int, str, str]]) -> int:
    if after_pid is not None:
        log(f"waiting for pid {after_pid}")
        while pid_alive(after_pid):
            time.sleep(30)
    for slot, packet, base in items:
        out = ROOT / "loop" / "slots" / str(slot) / f"verify_queue_{packet}.log"
        log(f"start {packet} slot {slot} base {base}")
        with out.open("w", encoding="utf-8") as handle:
            code = subprocess.run(
                [sys.executable, "loop/verify.py", "--slot", str(slot),
                 "--packet", f"loop/packets/{packet}.md", "--base", base],
                cwd=ROOT, stdout=handle, stderr=subprocess.STDOUT,
            ).returncode
        log(f"done {packet}: exit {code} {VERDICTS.get(code, 'UNKNOWN')}")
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
