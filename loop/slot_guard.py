"""Slot ownership primitives: is this slot's worker actually gone?

The 2026-09-14 CT-102 incident: a worker blocked on a wedged cargoq stops
emitting events, slot_status reads STALLED, dispatch_ready classified the
packet a dead dispatch (no RESULT.json), reset the slot and re-dispatched
it elsewhere -- two live workers on one packet. Every destructive slot
operation (reset, re-fork, reap, kill) must consult this module first; the
guard lives in the operation itself so callers cannot bypass it.

Two independent liveness signals, either of which owns the slot:

1. The worker pid (slots/<N>/worker.pid) is alive. PID-recycling caveat:
   a recycled pid reads as alive and refuses a reset -- the safe direction;
   an operator investigates rather than the machine destroying work.
2. A fresh cargoq-wait lease (slots/<N>/cargoq-wait.json) written by the
   cargoq client shim around every cargo invocation, queued or DIRECT.
   A worker inside a cargo call looks event-stale but is very much alive.

Stdlib only (house rule for loop/*.py). All helpers take the slot root as
a path so tests can exercise them on synthetic slots.
"""
import ctypes
import ctypes.wintypes as wintypes
import json
import os
import sys
import time
from pathlib import Path

PROCESS_QUERY_LIMITED_INFORMATION = 0x1000

# A lease older than this is a crashed client's litter, not a live wait.
# Bound: CARGOQ_TIMEOUT (2400 s) plus margin for the client's HTTP overhead.
LEASE_MAX_AGE_S = 50 * 60


def worker_pid(slot_root):
    """The slot's recorded worker pid, or None."""
    pid_file = Path(slot_root) / "worker.pid"
    try:
        text = pid_file.read_text(encoding="ascii").strip()
        return int(text) if text else None
    except (OSError, ValueError):
        return None


def pid_alive(pid):
    """True if a process with this pid is RUNNING (OpenProcess + 
    GetExitCodeProcess, retried once -- the session-54 hardening against
    transient probe failures under load).

    2026-10-16 fix: OpenProcess succeeding is NOT liveness. A terminated
    process whose object is still referenced (spawn job object, conhost,
    an inherited handle) keeps answering OpenProcess indefinitely, so a
    finished worker read as alive forever and its slot was undispatchable
    (paid: RZ-30's slot stayed fenced ~4h after the worker exited).
    STILL_ACTIVE (259) is the only reliable running signal."""
    if not pid:
        return False
    handle = ctypes.windll.kernel32.OpenProcess(
        PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not handle:
        time.sleep(0.05)
        handle = ctypes.windll.kernel32.OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
        if not handle:
            return False
    exit_code = ctypes.wintypes.DWORD()
    ok = ctypes.windll.kernel32.GetExitCodeProcess(handle,
                                                   ctypes.byref(exit_code))
    ctypes.windll.kernel32.CloseHandle(handle)
    if not ok:
        # Cannot determine the exit code: treat as alive (conservative --
        # the guard's failure direction is "refuse", never "reset a
        # live worker").
        return True
    return exit_code.value == 259  # STILL_ACTIVE


def lease_path(slot_root):
    return Path(slot_root) / "cargoq-wait.json"


def write_lease(slot_root, args):
    """Record that the caller is inside a cargo invocation. Atomic
    (temp + replace) so a concurrent reader never sees a partial file."""
    slot_root = Path(slot_root)
    data = {"pid": os.getpid(), "since": time.time(),
            "args": [str(a) for a in args],
            "cwd": os.getcwd()}
    tmp = slot_root / "cargoq-wait.json.tmp"
    tmp.write_text(json.dumps(data), encoding="utf-8")
    os.replace(tmp, lease_path(slot_root))


def clear_lease(slot_root):
    try:
        lease_path(slot_root).unlink()
    except OSError:
        pass


def lease_fresh(slot_root, max_age_s=LEASE_MAX_AGE_S):
    """True if the slot holds a cargoq-wait lease young enough to mean a
    live wait (an old lease is a crashed client's litter)."""
    p = lease_path(slot_root)
    try:
        age = time.time() - p.stat().st_mtime
    except OSError:
        return False
    return 0 <= age <= max_age_s


def slot_owned(slot_root, max_lease_age_s=LEASE_MAX_AGE_S):
    """True while this slot's attempt still owns the slot: a live worker
    pid OR an active cargo invocation. When True, no destructive slot
    operation may run."""
    if pid_alive(worker_pid(slot_root)):
        return True
    return lease_fresh(slot_root, max_lease_age_s)


def refuse_if_worker_alive(slot_root, action):
    """The guard every destructive slot operation calls FIRST.

    Raises SystemExit when the slot is owned (live worker pid or fresh
    cargoq wait), so a stale-events misread can never reset, re-fork or
    reap a slot whose worker is still alive. There is deliberately no
    bypass flag: kill the worker explicitly, watch the pid die, then
    reset."""
    slot_root = Path(slot_root)
    pid = worker_pid(slot_root)
    if pid and pid_alive(pid):
        raise SystemExit(
            f"refusing to {action} slot '{slot_root.name}': worker pid "
            f"{pid} is ALIVE. Stale events do not mean a dead worker -- it "
            f"may be blocked on cargoq (see cargoq-wait.json). Kill the "
            f"worker deliberately, confirm the pid is gone, then retry.")
    if lease_fresh(slot_root, max_age_s=LEASE_MAX_AGE_S):
        raise SystemExit(
            f"refusing to {action} slot '{slot_root.name}': a fresh "
            f"cargoq-wait lease exists -- the worker is inside a cargo "
            f"invocation (queued or DIRECT). Wait for it to return.")
    return True
