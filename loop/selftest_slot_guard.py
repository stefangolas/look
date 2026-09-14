"""Regression tests for the 2026-09-14 slot-ownership fixes.

The incident: a worker blocked on a wedged cargoq stops emitting events;
slot_status read STALLED; dispatch_ready classified the packet a dead
dispatch, reset the slot (run_packet --reset-only had no liveness guard)
and re-dispatched the packet elsewhere -- two live workers on CT-102, one
orphaned. These tests pin the ownership guarantees:

  1. A live worker with stale events cannot be reset (guard refuses).
  2. A worker inside a cargo invocation (cargoq-wait lease) cannot be
     reset, is reported WAITING_CARGO, and is never killed by
     --kill-stalled.
  3. Two dispatch attempts for one packet yield exactly one owner: the
     second claim_packet loses while the claim is live.

Usage: python loop/selftest_slot_guard.py
Stdlib only (house rule). Uses slot 98 (created and removed); fails
loudly if that slot already exists.
"""
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
SLOT = ROOT / "loop" / "slots" / "98"

FAILURES = []


def check(name, cond, detail=""):
    print(f"  {'PASS' if cond else 'FAIL'}  {name}" + (f" ({detail})" if detail and not cond else ""))
    if not cond:
        FAILURES.append(name)


def make_slot():
    if SLOT.exists():
        sys.exit(f"selftest_slot_guard: slot 98 already exists; refusing to touch it")
    (SLOT / "wt").mkdir(parents=True)
    (SLOT / "events.jsonl").write_text("{}", encoding="utf-8")
    (SLOT / "attempt.json").write_text(json.dumps(
        {"attempt_id": "SELFTEST-GUARD/0001", "packet_id": "SELFTEST-GUARD",
         "attempt_no": 1, "base_sha": "x", "slot": 98,
         "branch": "packet/SELFTEST-GUARD"}), encoding="utf-8")
    (SLOT / "worker.packet").write_text("SELFTEST-GUARD.md", encoding="ascii")
    # A dirty worktree file so --reset-only has something to archive.
    (SLOT / "wt" / "uncommitted_work.rs").write_text("fn main() {}\n",
                                                     encoding="utf-8")


def reap(p):
    """Kill, wait, and close CPython's process handle NOW. The handle is
    normally held until the Popen object is garbage-collected, and while
    it is open the killed pid keeps reading as alive (zombie object)."""
    p.kill()
    p.wait()
    try:
        p._handle.Close()
    except AttributeError:
        pass


def proven_dead_worker_pid():
    """Spawn, terminate, and return a pid that slot_guard provably reads
    as dead."""
    import slot_guard
    for _ in range(10):
        p = subprocess.Popen(
            [sys.executable, "-c", "pass"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        pid = p.pid
        reap(p)
        for _ in range(50):
            if not slot_guard.pid_alive(pid):
                return pid
            time.sleep(0.1)
    sys.exit("selftest_slot_guard: could not obtain a provably dead pid")


def write_worker_pid(pid):
    (SLOT / "worker.pid").write_text(str(pid), encoding="ascii")


def write_lease():
    payload = {"pid": os.getpid(), "since": time.time(),
               "args": ["test"], "cwd": str(SLOT)}
    (SLOT / "cargoq-wait.json").write_text(json.dumps(payload),
                                           encoding="utf-8")


def reset_only():
    return subprocess.run(
        [sys.executable, str(HERE / "run_packet.py"),
         "--slot", "98", "--reset-only",
         "--packet", str(ROOT / "loop" / "packets" /
                         "CT-000-ATLAS-CONTRACT-SHIM.md")],
        capture_output=True, text=True, timeout=120, cwd=str(ROOT))


def slot_status_lines():
    out = subprocess.run(
        [sys.executable, str(HERE / "slot_status.py")],
        capture_output=True, text=True, timeout=120, cwd=str(ROOT))
    return [ln for ln in out.stdout.splitlines()
            if ln.startswith("slot 98")]


def main():
    import dispatch_ready
    import slot_guard

    live = None
    live2 = None
    live = subprocess.Popen(
        [sys.executable, "-c", "import time; time.sleep(180)"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        make_slot()

        # --- Test 1: live worker + stale events cannot be reset ----------
        write_worker_pid(live.pid)
        print("test 1: live worker with stale events cannot be reset")
        r = reset_only()
        check("run_packet --reset-only refused (nonzero exit)",
              r.returncode != 0, f"exit={r.returncode}")
        check("refusal names the alive worker",
              "ALIVE" in (r.stderr + r.stdout))
        check("worktree NOT archived away",
              (SLOT / "wt" / "uncommitted_work.rs").is_file())

        # --- Test 2: cargoq wait cannot be reset, reads WAITING_CARGO ----
        print("test 2: worker waiting on cargoq cannot be reset")
        write_lease()
        lines = slot_status_lines()
        check("slot_status reports WAITING_CARGO",
              bool(lines) and "WAITING_CARGO" in lines[0],
              lines[0] if lines else "no output")
        r = reset_only()
        check("reset refused while lease fresh",
              r.returncode != 0 and "cargoq-wait" in (r.stderr + r.stdout))
        # And --kill-stalled must not kill a WAITING_CARGO slot: the state
        # never reads STALLED while the lease is fresh, so the kill branch
        # cannot fire.
        out = subprocess.run(
            [sys.executable, str(HERE / "slot_status.py"), "--kill-stalled"],
            capture_output=True, text=True, timeout=120, cwd=str(ROOT))
        check("--kill-stalled did not kill the waiting worker",
              live.poll() is None)
        # A fresh lease refuses the reset EVEN with the pid dead: the
        # worker may have died leaving an orphaned cargo running. Only an
        # EXPIRED lease is litter. (reap() closes CPython's process handle;
        # held open it keeps the killed pid reading as alive.)
        reap(live)
        time.sleep(0.3)
        r = reset_only()
        check("reset still refused while lease fresh (pid dead)",
              r.returncode != 0 and "cargoq-wait" in (r.stderr + r.stdout))
        old = time.time() - slot_guard.LEASE_MAX_AGE_S - 10
        os.utime(SLOT / "cargoq-wait.json", (old, old))
        # The pid probe must agree the worker is gone before this case is
        # meaningful (Windows pid recycling otherwise reads ALIVE -- the
        # guard's documented conservative false-positive).
        write_worker_pid(proven_dead_worker_pid())
        r = reset_only()
        check("reset allowed once pid dead and lease expired "
              "(stale lease = litter)",
              r.returncode == 0, (r.stderr or "")[-200:])
        # Restore a live pid + fresh lease for the claim test below.
        live2 = subprocess.Popen(
            [sys.executable, "-c", "import time; time.sleep(180)"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        write_worker_pid(live2.pid)
        write_lease()

        # --- Test 3: one packet, one owner --------------------------------
        print("test 3: two dispatch attempts for one packet -> one owner")
        dispatch_ready.release_claim("SELFTEST-GUARD")
        ok1, ex1 = dispatch_ready.claim_packet("SELFTEST-GUARD", slot=98)
        check("first claim wins", ok1 and ex1 is None)
        ok2, ex2 = dispatch_ready.claim_packet("SELFTEST-GUARD", slot=98)
        check("second claim loses while owner live",
              not ok2 and ex2 is not None)
        # A claim whose pid is dead AND whose slot holds nothing is stale
        # and may be taken over.
        reap(live2)
        (SLOT / "cargoq-wait.json").unlink()
        write_worker_pid(proven_dead_worker_pid())
        time.sleep(0.3)
        ok3, _ = dispatch_ready.claim_packet("SELFTEST-GUARD", slot=98)
        check("stale claim taken over (pid dead, no lease)",
              ok3, "takeover refused")
        dispatch_ready.release_claim("SELFTEST-GUARD")
        check("release clears the claim",
              dispatch_ready.read_claim("SELFTEST-GUARD") is None)
    finally:
        for p in (live, live2):
            try:
                if p is not None and p.poll() is None:
                    p.kill()
                    p.wait()
            except Exception:  # noqa: BLE001 - cleanup only
                pass
        shutil.rmtree(SLOT, ignore_errors=True)
        dispatch_ready.release_claim("SELFTEST-GUARD")

    print()
    if FAILURES:
        print(f"slot-guard selftest: FAIL ({len(FAILURES)}): "
              + ", ".join(FAILURES))
        return 1
    print("slot-guard selftest: PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
