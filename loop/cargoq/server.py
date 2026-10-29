"""cargoq server: owns ALL cargo invocations for the KV2 swarm.

One heavy job at a time (FIFO), per-job timeout, output buffered and
returned with the exit code. Agents block on the HTTP call exactly as
they would block on cargo itself; peak RAM = agents + ONE cargo spike.

- POST /run  body {"args": [...], "cwd": str-optional, "timeout": sec-optional}
              -> {"exit": int, "stdout": str, "stderr": str}
- GET /ping  -> {"ok": true, "queued": n, "running": bool}
- GET /stats -> the log of finished jobs (tail)

Fallback contract: if the server is down, the client shim runs cargo
DIRECTLY (degraded to the old spike-overlap behavior, never wedged).
"""
import json
import os
import subprocess
import sys
import threading
import time
from collections import deque
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(os.environ.get("CARGOQ_PORT", "8231"))
DEFAULT_TIMEOUT = int(os.environ.get("CARGOQ_TIMEOUT", "2400"))
# RAM admission floor: a queued job is HELD (not started) while free
# physical RAM is below this. The queue already serializes spikes; without
# this gate it serializes them onto a machine that cannot afford the first
# one -- the 0xc0000409 rustc-death class that killed workers all
# afternoon on 2026-09-14 (free RAM 2-3 GB while 3+ worker hosts were
# resident). Raise only with the ORCHESTRATOR's RAM arithmetic re-derived.
MIN_FREE_GB = float(os.environ.get("CARGOQ_MIN_FREE_GB", "3.0"))
LOG = os.path.join(os.path.dirname(os.path.abspath(__file__)), "server.log")

_lock = threading.Lock()
_queue = deque()
_running = None          # (args, thread, started)
_finished = deque(maxlen=200)


def reset_running():
    global _running
    _running = None


def log(line):
    with open(LOG, "a", encoding="utf-8") as f:
        f.write(f"{time.strftime('%H:%M:%S')} {line}\n")


def resolve_cargo():
    path = os.environ.get("PATH", "")
    here = os.path.dirname(os.path.abspath(__file__))
    for d in path.split(os.pathsep):
        if os.path.abspath(d or ".") == here:
            continue
        for ext in (".exe", ".cmd", ".bat", ""):
            c = os.path.join(d, "cargo" + ext)
            if os.path.isfile(c):
                return c
    return None


CARGO = resolve_cargo()
env = dict(os.environ)
env.setdefault("CARGO_BUILD_JOBS", "2")
here = os.path.dirname(os.path.abspath(__file__))
env["PATH"] = os.pathsep.join(
    p for p in env.get("PATH", "").split(os.pathsep)
    if os.path.abspath(p or ".") != here)


def free_ram_gb():
    """(free physical GB, commit headroom fraction). Callers hold jobs when
    EITHER meter is short: the 2026-09-14 night deaths (cargoq server,
    watchdog WinError 1455, test binaries 0xC0000409/0xC000013A) were COMMIT
    exhaustion - committed 25.9 of 27.2 GB with 4 worker hosts resident -
    while the physical-free gate looked satisfiable through the pagefile."""
    if sys.platform != "win32":
        return 999.0, 0.0
    import ctypes

    class MEMORYSTATUSEX(ctypes.Structure):
        _fields_ = [
            ("dwLength", ctypes.c_uint32),
            ("dwMemoryLoad", ctypes.c_uint32),
            ("ullTotalPhys", ctypes.c_uint64),
            ("ullAvailPhys", ctypes.c_uint64),
            ("ullTotalPageFile", ctypes.c_uint64),
            ("ullAvailPageFile", ctypes.c_uint64),
            ("ullTotalVirtual", ctypes.c_uint64),
            ("ullAvailVirtual", ctypes.c_uint64),
            ("ullAvailExtendedVirtual", ctypes.c_uint64)]

    st = MEMORYSTATUSEX()
    st.dwLength = ctypes.sizeof(st)
    if not ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(st)):
        return 999.0, 0.0
    total_commit = st.ullTotalPageFile
    avail_commit = st.ullAvailPageFile
    headroom = (avail_commit / total_commit) if total_commit else 0.0
    return st.ullAvailPhys / 2**30, headroom


# --- Windows Job Object support -------------------------------------------------
# Every job process runs inside a kill-on-close Job Object. Two paid-for
# failure shapes, 2026-09-14 14:25 (atlas_fallback_laws --nocapture):
#
# 1. A hung grandchild (the test binary) inherits cargo's stdout/stderr pipe
#    handles, so communicate() blocks even after cargo is dead, and
#    proc.kill() of cargo cannot unblock it.
# 2. When cargo has ALREADY exited, the hung grandchild is reparented and
#    invisible to taskkill /T - only the job object still knows it belongs
#    to us. TerminateJobObject kills it whatever its parentage.
#
# KILL_ON_JOB_CLOSE additionally means a server crash mid-job reaps the
# whole tree instead of orphaning it.
_MS_WINDOWS = sys.platform == "win32"
if _MS_WINDOWS:
    import ctypes

    _KILL_ON_JOB_CLOSE = 0x00002000
    _JobObjectExtendedLimitInformation = 9

    class _IO_COUNTERS(ctypes.Structure):
        _fields_ = [(n, ctypes.c_uint64) for n in (
            "ReadOperationCount", "WriteOperationCount", "OtherOperationCount",
            "ReadTransferCount", "WriteTransferCount", "OtherTransferCount")]

    class _JOBOBJECT_BASIC_LIMIT_INFORMATION(ctypes.Structure):
        _fields_ = [
            ("PerProcessUserTimeLimit", ctypes.c_int64),
            ("PerJobUserTimeLimit", ctypes.c_int64),
            ("LimitFlags", ctypes.c_uint32),
            ("MinimumWorkingSetSize", ctypes.c_size_t),
            ("MaximumWorkingSetSize", ctypes.c_size_t),
            ("ActiveProcessLimit", ctypes.c_uint32),
            ("Affinity", ctypes.c_size_t),
            ("PriorityClass", ctypes.c_uint32),
            ("SchedulingClass", ctypes.c_uint32)]

    class _JOBOBJECT_EXTENDED_LIMIT_INFORMATION(ctypes.Structure):
        _fields_ = [
            ("BasicLimitInformation", _JOBOBJECT_BASIC_LIMIT_INFORMATION),
            ("IoInfo", _IO_COUNTERS),
            ("ProcessMemoryLimit", ctypes.c_size_t),
            ("JobMemoryLimit", ctypes.c_size_t),
            ("PeakProcessMemoryUsed", ctypes.c_size_t),
            ("PeakJobMemoryUsed", ctypes.c_size_t)]

    def _job_assign_impl(proc):
        """Put proc (and, by inheritance, its whole tree) in a kill-on-close
        Job Object. Returns the job handle, or None if assignment failed."""
        k32 = ctypes.windll.kernel32
        # restypes/argtypes are load-bearing: without them ctypes defaults to
        # a 32-bit c_int return, and a 64-bit HANDLE truncated to 32 bits can
        # silently corrupt every subsequent call's target.
        k32.CreateJobObjectW.restype = ctypes.c_void_p
        k32.CreateJobObjectW.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
        k32.SetInformationJobObject.restype = ctypes.c_bool
        k32.SetInformationJobObject.argtypes = [
            ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_uint32]
        k32.AssignProcessToJobObject.restype = ctypes.c_bool
        k32.AssignProcessToJobObject.argtypes = [
            ctypes.c_void_p, ctypes.c_void_p]
        k32.TerminateJobObject.restype = ctypes.c_bool
        k32.TerminateJobObject.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
        k32.CloseHandle.argtypes = [ctypes.c_void_p]
        job = k32.CreateJobObjectW(None, None)
        if not job:
            return None
        info = _JOBOBJECT_EXTENDED_LIMIT_INFORMATION()
        info.BasicLimitInformation.LimitFlags = _KILL_ON_JOB_CLOSE
        if not k32.SetInformationJobObject(
                job, _JobObjectExtendedLimitInformation,
                ctypes.byref(info), ctypes.sizeof(info)):
            k32.CloseHandle(job)
            return None
        if not k32.AssignProcessToJobObject(job, int(proc._handle)):
            print(f"[cargoq] job assign failed err={k32.GetLastError()}",
                  file=sys.stderr)
            k32.CloseHandle(job)
            return None
        return job

    def _job_kill_impl(job):
        """Terminate every process in the job - direct child, hung test
        binaries, and grandchildren whose parent already died."""
        ctypes.windll.kernel32.TerminateJobObject(job, 1)

    def _job_close_impl(job):
        ctypes.windll.kernel32.CloseHandle(job)


def job_assign(proc):
    return _job_assign_impl(proc) if _MS_WINDOWS else None


def job_kill(job):
    if _MS_WINDOWS and job:
        _job_kill_impl(job)


def job_close(job):
    if _MS_WINDOWS and job:
        _job_close_impl(job)


def worker(job, cond):
    global _running
    args, timeout = job["args"], job.get("timeout") or DEFAULT_TIMEOUT
    # The caller's cwd is load-bearing (session 51): workers live in slot
    # worktrees, and a bare `cargo test -p` / `cargo fmt --all` executed in
    # the SERVER's cwd silently operated on the MAIN tree - wrong-tree
    # checks and main-tree fmt drift. The client sends its cwd per job;
    # absent cwd (old client), the job runs here and the log says so.
    cwd = job.get("cwd") or os.getcwd()
    # The caller's env is load-bearing (2026-10-14): jobs launched with the
    # SERVER's env lost CARGO_TARGET_DIR (every build cold-rebuilt into the
    # repo-root target/) and the python dir on PATH (pyo3 test binaries died
    # STATUS_DLL_NOT_FOUND). The client is a same-machine cargo shim; its
    # env verbatim is the correct job env. Same CARGO_BUILD_JOBS default.
    if job.get("env"):
        job_env = dict(job["env"])
        job_env.setdefault("CARGO_BUILD_JOBS", "2")
    else:
        job_env = env
    t0 = time.time()
    job_handle = None
    log(f"START [cwd={cwd}] cargo {' '.join(args)}")
    try:
        proc = subprocess.Popen(
            [CARGO] + args, env=job_env, cwd=cwd, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE)
        job_handle = job_assign(proc)
        try:
            out, err = proc.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            # Kill the whole PROCESS TREE, not just the direct child. On
            # Windows the grandchild (the hung test binary) inherits cargo's
            # stdout/stderr pipe handles, so after proc.kill() the pipe never
            # closes and the follow-up communicate() blocks FOREVER - the
            # timeout path itself wedges and the queue head is stuck, every
            # worker on the machine stalled behind it. Paid for 2026-09-14
            # 14:25 (atlas_fallback_laws --nocapture hung 25+ min; cargo was
            # already gone, only the test binary lived, holding the pipe).
            # TerminateJobObject is authoritative (it reaches reparented
            # grandchildren taskkill /T can no longer see); taskkill is the
            # fallback for the job-assign-failed case.
            # 2026-10-28/29: the job kill alone missed a hung truck123d test
            # binary (cargo -> cargo -> test exe, all still parented) and the
            # unbounded communicate() below held the queue head for 11 hours,
            # twice. Run taskkill /T as well, and never wait unbounded: after
            # the grace period the pipes are abandoned and the job reported.
            if job_handle:
                job_kill(job_handle)
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(proc.pid)],
                           capture_output=True)
            try:
                out, err = proc.communicate(timeout=120)
            except subprocess.TimeoutExpired:
                out, err = b"", b"[cargoq] pipes still held after the kill; abandoned\n"
            log(f"TIMEOUT after {timeout}s: cargo {' '.join(args)}")
            job["result"] = {"exit": 3,
                             "stdout": out.decode(errors="replace"),
                             "stderr": (err.decode(errors="replace") +
                                        f"\n[cargoq] killed after {timeout}s")}
            return
        job["result"] = {"exit": proc.returncode,
                         "stdout": out.decode(errors="replace"),
                         "stderr": err.decode(errors="replace")}
        log(f"DONE exit={proc.returncode} in {int(time.time()-t0)}s: "
            f"cargo {' '.join(args)}")
    except Exception as e:  # noqa: BLE001 - the server must never die
        job["result"] = {"exit": 127, "stdout": "",
                         "stderr": f"[cargoq] server error: {e}"}
        log(f"ERROR {e}: cargo {' '.join(args)}")
    finally:
        job_close(job_handle)
        with cond:
            reset_running()
            cond.notify()


def pump():
    """Background thread: pop the FIFO, run ONE job at a time."""
    global _running
    cond = _cond
    while True:
        with cond:
            while not _queue or _running is not None:
                cond.wait()
            job = _queue.popleft()
            _running = (job["args"], time.time())
        # RAM admission gate, OUTSIDE the lock: hold the job while the
        # machine cannot afford the spike - free physical below the floor
        # OR commit headroom below 7% (the silent-death regime: a held job
        # still counts as _running (ping shows it); workers waiting on it
        # hold their HTTP call exactly as for a long build).
        held = False
        while True:
            free_gb, commit_head = free_ram_gb()
            if free_gb >= MIN_FREE_GB and commit_head >= 0.07:
                break
            if not held:
                log(f"HOLD free RAM {free_gb:.2f} GB, commit headroom "
                    f"{commit_head:.1%}: holding "
                    f"'cargo {' '.join(job['args'])}'")
                held = True
            time.sleep(20)
        if held:
            log(f"RELEASE free RAM {free_gb:.2f} GB, commit headroom "
                f"{commit_head:.1%}: starting "
                f"'cargo {' '.join(job['args'])}'")
        threading.Thread(target=worker, args=(job, cond),
                         daemon=True).start()


_cond = threading.Condition()
threading.Thread(target=pump, daemon=True).start()


class Handler(BaseHTTPRequestHandler):
    def _send(self, obj, code=200):
        body = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path == "/ping":
            self._send({"ok": True, "queued": len(_queue),
                        "running": _running is not None})
        elif self.path == "/stats":
            self._send({"finished": list(_finished)[-30:],
                        "queued": len(_queue),
                        "running": _running[0] if _running else None})
        else:
            self._send({"error": "not found"}, 404)

    def do_POST(self):
        if self.path != "/run":
            self._send({"error": "not found"}, 404)
            return
        try:
            body = json.loads(self.rfile.read(
                int(self.headers.get("Content-Length", "0"))))
        except Exception:  # noqa: BLE001
            self._send({"error": "bad body"}, 400)
            return
        args = body.get("args") or []
        if not args or CARGO is None:
            self._send({"exit": 127, "stdout": "",
                        "stderr": "[cargoq] no args or no cargo"}, 200)
            return
        job = {"args": args, "timeout": body.get("timeout"),
               "cwd": body.get("cwd"), "env": body.get("env")}
        cond = _cond
        with cond:
            _queue.append(job)
            cond.notify()  # wake the pump thread (the deadlock class: appending without notifying)
        # Poll for the result (simple; workers are few and jobs are long)
        while not job.get("result"):
            time.sleep(0.5)
        r = job.pop("result")
        _finished.append({"args": args, "exit": r["exit"]})
        self._send(r)

    def log_message(self, format, *args):  # noqa: A002 - stdlib signature
        pass  # silence the default request log


class ExclusiveThreadingHTTPServer(ThreadingHTTPServer):
    """One port, one owner, or die loudly.

    HTTPServer's allow_reuse_address=1 (SO_REUSEADDR) on Windows permits
    MULTIPLE live listeners on the same port: every bind succeeds and
    connections land on an arbitrary one. A second server must crash at
    startup, not shadow the first."""

    allow_reuse_address = False


if __name__ == "__main__":
    if CARGO is None:
        print("cargoq: real cargo not found", file=sys.stderr)
        sys.exit(1)
    log(f"SERVER START port={PORT} cargo={CARGO} min_free_gb={MIN_FREE_GB}")
    ExclusiveThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
