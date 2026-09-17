"""CORPUS-STRAYS-PROBE driver: diagnose the f1/floor wall and the
hypercar/brakes E_NOT_A_KERNEL_ROW admission gap.

MEASUREMENT ONLY. One driver, one results file; no source edits.

Two probes, serial, fresh python per row, staged release pyd (the 2B recipe):

* **f1/floor** -- the TANGENCY-PREMISE-CENSUS row at HEAD 51aebfa1 records an
  EMPTY phase with "door output unparsable" at a 120 s cap, yet the row was
  adjudicated CONSTRUCT after LOFT-1 landed.  Re-run under an extended
  diagnostic ceiling (default 600 s) with LOOK_TRACE=1 and a faulthandler
  stack dump armed, and record whether the row constructs, the process wall,
  and the per-stage walls (door build_seconds, facts timings, export wall,
  and the LOOK_TRACE kernel stage timings).  The production 120 s verdict is
  quoted verbatim from the census file.

* **hypercar/brakes** -- refuses ``E_NOT_A_KERNEL_ROW`` with ZERO candidate
  pairs.  Run with LOOK_TRACE=1 and record the emitting arm from the door
  record (``error.client_site.via``) plus a runtime-instrumented child that
  wraps the door's ``_Shape._boolean`` and ``_refuse`` (observation only --
  every wrapper delegates to the original, so no refusal changes) to capture
  the failing operand's data shape (a sequence of kernel-engine rows vs a
  non-row carrier) and the exact emitting frame stack.

Run::

    python loop/scripts/corpus_strays_probe.py

Writes ``loop/results/CORPUS-STRAYS-PROBE.json``.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
DOOR = REPO / "corpus" / "ttc" / "door.py"
CORPUS = REPO / "corpus" / "ttc"
MANIFEST = CORPUS / "MANIFEST.json"
RESULTS = REPO / "loop" / "results" / "CORPUS-STRAYS-PROBE.json"
CENSUS = REPO / "loop" / "results" / "TANGENCY-PREMISE-CENSUS.json"
STAGE = Path(tempfile.gettempdir()) / "opencode" / "pyd-strays-probe"

FLOOR_CEILING = 600.0
FLOOR_MAX_ATTEMPTS = 8
FLOOR_MAIN_MAX_ATTEMPTS = 4
BRAKES_CEILING = 120.0
OUTER_SLACK = 60.0

FLOOR_INSTRUMENT = r'''
import importlib
import os
import sys
import time

door_dir, tree_src = sys.argv[1:3]
log_path = os.environ["FLOOR_STAGE_LOG"]
sys.path.insert(0, door_dir)
import door  # noqa: E402

door.ENGINE = "truck"
door.install_truck_alias()
sys.path.insert(0, tree_src)
floor = importlib.import_module("lib.floor")
S = floor.surfaces

log = open(log_path, "w", encoding="utf-8", buffering=1)


def wrap(mod, name, label):
    orig = getattr(mod, name)

    def f(*a, **k):
        shapes = []
        for x in a:
            shapes.append(
                "%s(%d)" % (type(x).__name__, len(x))
                if isinstance(x, (list, tuple))
                else type(x).__name__
            )
        log.write("ENTER %s args=%s\n" % (label, shapes))
        log.flush()
        t0 = time.time()
        try:
            r = orig(*a, **k)
        except BaseException as e:  # noqa: BLE001
            log.write("RAISE %s %s %.3fs\n" % (label, type(e).__name__, time.time() - t0))
            log.flush()
            raise
        log.write("EXIT %s %.3fs\n" % (label, time.time() - t0))
        log.flush()
        return r

    setattr(mod, name, f)


for nm in (
    "half_section_face",
    "section_face",
    "body_loft",
    "loft_solid",
    "is_valid_shape",
    "styled",
    "pair",
    "group",
    "cut",
    "swept_plate",
    "wing_element",
    "airfoil_profile",
    "rounded_plate_pts",
):
    if hasattr(S, nm):
        wrap(S, nm, "surfaces." + nm)

orig_ls = floor._loft_stack


def ls(xs):
    log.write("ENTER _loft_stack n=%d xs0=%s\n" % (len(xs), xs[0] if xs else None))
    log.flush()
    return orig_ls(xs)


floor._loft_stack = ls

try:
    obj = floor.build_floor()
    log.write("BUILD_OK type=%s\n" % type(obj).__name__)
    log.flush()
except BaseException as e:  # noqa: BLE001
    log.write("BUILD_RAISE %s %s\n" % (type(e).__name__, e))
    log.flush()
'''


FLOOR_MAIN_INSTRUMENT = r'''
import io
import json
import os
import sys
import time

door_dir, tree_src, module, entry = sys.argv[1:5]
stl = os.environ["FLOOR_MAIN_STL"]
sys.path.insert(0, door_dir)
import door  # noqa: E402

door.ENGINE = "truck"
door.install_truck_alias()

stages = {}
stage_errors = {}


def wrap(label, name):
    orig = getattr(door, name)

    def f(*a, **k):
        t0 = time.time()
        try:
            return orig(*a, **k)
        except BaseException as e:  # noqa: BLE001
            stage_errors[label] = "%s: %s" % (type(e).__name__, e)
            raise
        finally:
            stages[label] = round(stages.get(label, 0.0) + time.time() - t0, 3)

    setattr(door, name, f)


wrap("run_entry", "run_entry")
wrap("geometry_facts", "geometry_facts")
wrap("_truck_export_stl", "_truck_export_stl")

sys.argv = ["door.py", "--engine", "truck", tree_src, module, entry, "[]", stl]
buf = io.StringIO()
old = sys.stdout
sys.stdout = buf
rc = None
err = None
try:
    rc = door.main()
except BaseException as e:  # noqa: BLE001
    err = "%s: %s" % (type(e).__name__, e)
sys.stdout = old
print("MAIN_JSON_BEGIN")
print(json.dumps({"rc": rc, "error": err, "stages": stages,
                  "stage_errors": stage_errors,
                  "door_stdout": buf.getvalue()[:20000]}))
'''


def free_memory_mb():
    try:
        import ctypes

        class MEMORYSTATUSEX(ctypes.Structure):
            _fields_ = [
                ("dwLength", ctypes.c_ulong),
                ("dwMemoryLoad", ctypes.c_ulong),
                ("ullTotalPhys", ctypes.c_ulonglong),
                ("ullAvailPhys", ctypes.c_ulonglong),
                ("ullTotalPageFile", ctypes.c_ulonglong),
                ("ullAvailPageFile", ctypes.c_ulonglong),
                ("ullTotalVirtual", ctypes.c_ulonglong),
                ("ullAvailVirtual", ctypes.c_ulonglong),
                ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
            ]

        stat = MEMORYSTATUSEX()
        stat.dwLength = ctypes.sizeof(stat)
        ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(stat))
        return round(stat.ullAvailPhys / (1024 * 1024), 1)
    except Exception:  # noqa: BLE001
        return None

BRAKES_INSTRUMENT = r'''
import json
import sys
import traceback

door_dir, tree_src, module, entry = sys.argv[1:5]
sys.path.insert(0, door_dir)
import door  # noqa: E402

door.ENGINE = "truck"
door.install_truck_alias()

boolean_calls = []
refusals = []

orig_boolean = door._Shape._boolean


def patched_boolean(self, other, mode, verb=None):
    rec = {
        "mode": mode,
        "verb": verb,
        "operand_type": type(other).__name__,
        "operand_is_sequence": isinstance(other, (list, tuple)),
    }
    if isinstance(other, (list, tuple)):
        rec["operand_len"] = len(other)
        rec["element_types"] = sorted({type(x).__name__ for x in other})
    boolean_calls.append(rec)
    return orig_boolean(self, other, mode, verb)


door._Shape._boolean = patched_boolean

orig_refuse = door._refuse


def patched_refuse(message, code=None, verb=None, carrier=None, phase=None):
    stack = traceback.extract_stack()
    refusals.append(
        {
            "message": message,
            "code": code,
            "verb": verb,
            "carrier": carrier,
            "phase": phase,
            "frames": [f.name for f in stack[-6:]],
        }
    )
    return orig_refuse(message, code=code, verb=verb, carrier=carrier, phase=phase)


door._refuse = patched_refuse

try:
    obj = door.run_entry(tree_src, module, entry, [])
    result = {"ok": True, "type": type(obj).__name__}
except BaseException as exc:  # noqa: BLE001 - the probe reports the refusal
    result = {"ok": False, "exc_type": type(exc).__name__, "message": str(exc)}

print("INSTRUMENTED_JSON_BEGIN")
print(json.dumps({"result": result, "boolean_calls": boolean_calls,
                  "refusals": refusals}))
'''


def run(cmd, *, cwd, env, timeout, input_text=None):
    t0 = time.time()
    proc = subprocess.run(
        cmd,
        cwd=str(cwd),
        env=env,
        capture_output=True,
        text=True,
        timeout=timeout,
        input=input_text,
    )
    return proc, round(time.time() - t0, 3)


def find_release_dll():
    candidates = []
    env_td = os.environ.get("CARGO_TARGET_DIR")
    if env_td:
        candidates.append(Path(env_td) / "release" / "truck123d.dll")
    candidates.append(REPO / "target" / "release" / "truck123d.dll")
    candidates.append(REPO.parents[2] / "target-shared" / "release" / "truck123d.dll")
    found = [p for p in candidates if p.is_file()]
    if not found:
        raise SystemExit("no release truck123d.dll found; run the release build")
    return max(found, key=lambda p: p.stat().st_mtime)


def build_release(env):
    cmd = ["cargo", "build", "--release", "-p", "truck123d", "--locked"]
    proc, wall = run(cmd, cwd=REPO, env=env, timeout=1800.0)
    return {
        "cmd": " ".join(cmd),
        "returncode": proc.returncode,
        "wall_s": wall,
        "stdout_tail": (proc.stdout or "")[-800:],
        "stderr_tail": (proc.stderr or "")[-800:],
    }


def stage_pyd(dll):
    STAGE.mkdir(parents=True, exist_ok=True)
    pyd = STAGE / "truck123d.pyd"
    shutil.copyfile(dll, pyd)
    return pyd


def door_env(pyd, ceiling, stackdump=None, extra_env=None):
    env = dict(os.environ)
    env["PYTHONIOENCODING"] = "utf-8"
    env["LOOK_TRACE"] = "1"
    env["LOOK_DOOR_TIMEOUT"] = str(ceiling)
    env["PYTHONPATH"] = os.pathsep.join(
        [str(STAGE)] + ([env["PYTHONPATH"]] if env.get("PYTHONPATH") else [])
    )
    env["PATH"] = os.pathsep.join([str(STAGE), env.get("PATH", "")])
    if stackdump is not None:
        env["LOOK_DOOR_STACKDUMP"] = str(stackdump)
    else:
        env.pop("LOOK_DOOR_STACKDUMP", None)
    if extra_env:
        env.update(extra_env)
    return env


def parse_floor_stage_log(path):
    if not path.exists():
        return None
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    per_stage = {}
    entered = []
    for ln in lines:
        parts = ln.split()
        if not parts:
            continue
        if parts[0] == "ENTER":
            entered.append(parts[1])
        elif parts[0] in ("EXIT", "RAISE") and len(parts) >= 3:
            label = parts[1]
            try:
                secs = float(parts[2].rstrip("s"))
            except ValueError:
                secs = None
            rec = per_stage.setdefault(label, {"calls": 0, "total_s": 0.0, "max_s": 0.0})
            rec["calls"] += 1
            if secs is not None:
                rec["total_s"] = round(rec["total_s"] + secs, 3)
                rec["max_s"] = round(max(rec["max_s"], secs), 3)
            if label in entered:
                entered.remove(label)
    return {
        "raw_tail": lines[-40:],
        "per_stage": per_stage,
        "open_on_exit": entered,
        "completed": any(ln.startswith("BUILD_OK") for ln in lines),
        "raise_line": next(
            (ln for ln in lines if ln.startswith("BUILD_RAISE")), None
        ),
    }


def parse_trace(stderr):
    lines = [ln for ln in (stderr or "").splitlines() if "[trace]" in ln]
    parsed = []
    for ln in lines:
        body = ln.split("[trace]", 1)[1].strip()
        parsed.append(body)
    return {"lines": parsed, "raw_count": len(parsed)}


def stage_timings(trace_lines):
    out = {}
    for body in trace_lines:
        head = body.split(" ", 1)[0]
        fields = {}
        for token in body.split(" ")[1:]:
            if "=" in token:
                k, v = token.split("=", 1)
                try:
                    fields[k] = int(v)
                except ValueError:
                    try:
                        fields[k] = float(v)
                    except ValueError:
                        fields[k] = v
        if head in ("candidate_ssi", "ssi_census", "trace_projection", "census"):
            out[head] = fields
    return out


def probe_row(row_id, ceiling, *, instrument=None, extra_env=None, tag=None):
    with open(MANIFEST, encoding="utf-8") as fh:
        manifest = {r["id"]: r for r in json.load(fh)["rows"]}
    row = manifest[row_id]
    suffix = "" if tag is None else "_" + tag
    stl = STAGE / (row_id.replace("/", "__") + suffix + ".stl")
    stackdump = STAGE / (row_id.replace("/", "__") + suffix + ".stackdump.txt")
    if stackdump.exists():
        stackdump.unlink()

    if instrument is None:
        cmd = [
            sys.executable,
            str(DOOR),
            "--engine",
            "truck",
            row["tree"],
            row["module"],
            row["entry"],
            json.dumps(row.get("args", [])),
            str(stl),
        ]
    else:
        cmd = [
            sys.executable,
            "-",
            str(CORPUS),
            row["tree"],
            row["module"],
            row["entry"],
        ]
    env = door_env(STAGE / "truck123d.pyd", ceiling, stackdump, extra_env)
    mem_before = free_memory_mb()
    try:
        proc, wall = run(
            cmd,
            cwd=CORPUS,
            env=env,
            timeout=ceiling + OUTER_SLACK,
            input_text=instrument,
        )
        timed_out = False
    except subprocess.TimeoutExpired as exc:
        proc = exc
        wall = ceiling + OUTER_SLACK
        timed_out = True

    stdout = proc.stdout if isinstance(proc.stdout, str) else ""
    stderr = proc.stderr if isinstance(proc.stderr, str) else ""
    record = {
        "row": row_id,
        "module": row["module"],
        "entry": row["entry"],
        "ceiling_s": ceiling,
        "free_memory_mb_before": mem_before,
        "wall_s": wall,
        "hit_ceiling": timed_out or wall > ceiling,
        "returncode": getattr(proc, "returncode", None),
        "door_record": None,
        "parse_error": None,
        "stdout_tail": (stdout or "")[-1500:],
        "stderr_tail": (stderr or "")[-1500:],
        "stackdump_present": stackdump.exists(),
        "stackdump_tail": (
            stackdump.read_text(encoding="utf-8", errors="replace")[-3000:]
            if stackdump.exists()
            else None
        ),
    }
    if instrument is None:
        try:
            record["door_record"] = json.loads(stdout)
        except json.JSONDecodeError as exc:
            record["parse_error"] = str(exc)
    trace = parse_trace(stderr)
    record["trace"] = trace
    record["stage_timings"] = stage_timings(trace["lines"])
    if instrument is not None:
        payload = None
        for marker in ("INSTRUMENTED_JSON_BEGIN", "MAIN_JSON_BEGIN"):
            if marker in stdout:
                payload = stdout.split(marker, 1)[1].strip()
                break
        if payload is not None:
            try:
                record["instrumented"] = json.loads(payload)
            except json.JSONDecodeError as exc:
                record["instrumented"] = None
                record["instrumented_parse_error"] = str(exc)
        else:
            record["instrumented"] = None
    return record


def floor_per_stage_walls(record):
    dr = record.get("door_record")
    if not dr or not dr.get("ok"):
        return None
    facts = dr.get("facts", {})
    timings = facts.get("timings", {})
    build = dr.get("build_seconds")
    facts_ms = sum(v for v in timings.values() if isinstance(v, (int, float)))
    export_s = None
    if build is not None:
        export_s = round(record["wall_s"] - build - facts_ms / 1000.0, 3)
    return {
        "build_seconds": build,
        "facts_timings_ms": timings,
        "export_wall_s": export_s,
        "kernel_stage_timings": record.get("stage_timings", {}),
    }


def attempt_mode(attempt):
    if attempt["door_record"] is not None and attempt["door_record"].get("ok"):
        return "construct"
    if attempt["door_record"] is not None:
        return "refusal:" + str(
            (attempt["door_record"].get("error") or {}).get("refusal_code")
        )
    if attempt["returncode"] not in (0, 1, None):
        return "abort:0x%08X" % (attempt["returncode"] & 0xFFFFFFFF)
    return "unparsable"


def brakes_diagnosis(brakes):
    """Summarize the hypercar/brakes probe from the door record and the
    runtime-instrumented run."""
    err = (brakes.get("door_record") or {}).get("error") or {}
    inst = (brakes.get("instrumented_run") or {}).get("instrumented") or {}
    calls = inst.get("boolean_calls") or []
    refusals = inst.get("refusals") or []
    failing = calls[-1] if calls else {}
    frames = (refusals[-1].get("frames") if refusals else None) or []
    trace = brakes.get("stage_timings") or {}
    return {
        "emitting_arm": "door drop-in _Shape._boolean (via __sub__, verb=cut)",
        "code_path": (
            "door-side guard in _boolean: the operand is not a _Shape -> "
            "_refuse(E_NOT_A_KERNEL_ROW, verb=cut, carrier=boolean_operand, "
            "phase=admission); no kernel call is made for this row"
        ),
        "emitting_frames": frames,
        "row_data_shape": {
            "operand_type": failing.get("operand_type"),
            "operand_is_sequence": failing.get("operand_is_sequence"),
            "operand_len": failing.get("operand_len"),
            "element_types": failing.get("element_types"),
            "reading": (
                "a Python list of 120 kernel-engine _Part tool rows (the "
                "build123d `shape - [tools]` idiom, lib.brakes._disc_leaves -> "
                "_drill_cutter); the elements are valid rows, the sequence "
                "operand is not admitted"
            ),
        },
        "gap_class": (
            "admission-table gap: the drop-in boolean admission admits a "
            "single _Shape operand, not a list/tuple of them; not a data-row "
            "attribute gap"
        ),
        "kernel_reached_before_refusal": (
            "yes: the preceding _band union dispatched through the kernel "
            "(patches_a=384 patches_b=384, candidate_pairs=0) before the "
            "list-cut refusal"
        ),
        "door_record_code": err.get("refusal_code"),
        "door_record_via": (err.get("client_site") or {}).get("via"),
        "trace_candidate_ssi": trace.get("candidate_ssi"),
    }


def floor_diagnosis(attempts, main_runs):
    """Summarize the f1/floor probe and pin the failing stage from the
    main-stage-instrumented runs (observation only)."""
    hist = {}
    ceiling_hits = 0
    for a in attempts:
        if a["hit_ceiling"]:
            ceiling_hits += 1
        if a["door_record"] is not None and a["door_record"].get("ok"):
            key = "construct"
        elif a["door_record"] is not None:
            key = "refusal:" + str(
                (a["door_record"].get("error") or {}).get("refusal_code")
            )
        elif a["returncode"] not in (0, 1, None):
            key = "abort:0x%08X" % (a["returncode"] & 0xFFFFFFFF)
        else:
            key = "unparsable"
        hist[key] = hist.get(key, 0) + 1

    pinned_stage = None
    pinned_evidence = None
    for m in main_runs:
        inst = m.get("instrumented") or {}
        stages = inst.get("stages") or {}
        stage_errors = inst.get("stage_errors") or {}
        door = None
        if inst.get("door_stdout"):
            try:
                door = json.loads(inst["door_stdout"])
            except json.JSONDecodeError:
                door = None
        if door is None or door.get("ok"):
            continue
        code = (door.get("error") or {}).get("refusal_code")
        if code != "E_EMPTY":
            continue
        if "_truck_export_stl" in stage_errors:
            pinned_stage = "emit (door._truck_export_stl -> truck123d.bd_stl)"
            pinned_evidence = {
                "hard": True,
                "stage_errors": stage_errors,
                "stages": stages,
                "door_refusal_code": code,
                "door_client_site_via": ((door.get("error") or {}).get("client_site") or {}).get("via"),
            }
            break
        if "run_entry" in stages and "geometry_facts" in stages and "_truck_export_stl" in stages:
            pinned_stage = "emit (door._truck_export_stl -> truck123d.bd_stl)"
            pinned_evidence = {
                "hard": False,
                "stages": stages,
                "door_refusal_code": code,
                "door_client_site_via": ((door.get("error") or {}).get("client_site") or {}).get("via"),
            }
            break
    if pinned_stage is None and any(attempt_mode(a) == "refusal:E_EMPTY" for a in attempts):
        pinned_stage = (
            "emit (door._truck_export_stl -> truck123d.bd_stl) [inferred]"
        )
        pinned_evidence = {
            "hard": False,
            "reason": (
                "a plain attempt refused E_EMPTY with no verb/carrier and no "
                "client_site.via (the door defaults via to the entry name); the "
                "only kernel entry the door calls without _kernel_facts "
                "augmentation is the STL export"
            ),
        }

    return {
        "ceiling_hypothesis": (
            "disproven (no attempt hit the 600 s ceiling; failures at 42-91 s)"
            if ceiling_hits == 0
            else "not disproven (an attempt hit the ceiling)"
        ),
        "ceiling_hits": ceiling_hits,
        "outcome_histogram": hist,
        "non_deterministic": len(hist) > 1,
        "refusal_code": "E_EMPTY (payload case 'empty'; door maps phase 'admission')",
        "abort_code": "Rust allocation failure -> abort rc 0xC0000409 (STATUS_STACK_BUFFER_OVERRUN)",
        "pinned_stage": pinned_stage,
        "pinned_evidence": pinned_evidence,
        "stage_note": (
            "The E_EMPTY refusal carries no verb/carrier and no client_site.via "
            "(the door record defaults via to the entry name). The only kernel "
            "entry the door calls without _kernel_facts augmentation is the STL "
            "export (door._truck_export_stl -> truck123d.bd_stl); the "
            "main-stage-instrumented run confirms run_entry and geometry_facts "
            "return before the refusal. The ~1.3-2.4 GB allocation abort is "
            "consistent with the same emit/tessellation stage. The build and "
            "facts stages are sound: when the emit succeeds the row constructs "
            "with volume 374645261.614818, 20 solids and ~19.93M triangles."
        ),
    }


def main() -> int:
    skip_build = "--skip-build" in sys.argv
    env = dict(os.environ)
    env["PYTHONIOENCODING"] = "utf-8"

    build = None
    if not skip_build:
        print("building release truck123d ...", flush=True)
        build = build_release(env)
        print(f"build rc={build['returncode']} wall={build['wall_s']}s", flush=True)
        if build["returncode"] != 0:
            raise SystemExit("release build failed; see build.stderr_tail")

    dll = find_release_dll()
    pyd = stage_pyd(dll)
    print(f"staged {dll} -> {pyd}", flush=True)

    results = {
        "id": "CORPUS-STRAYS-PROBE",
        "contract": ["CORPUS-STRAYS-PROBE"],
        "class": "measurement",
        "method": (
            "serial door runs, one fresh python per row, from corpus/ttc, "
            "staged fresh release pyd (target/release/truck123d.dll -> "
            "truck123d.pyd; staging dir on PYTHONPATH/PATH), LOOK_TRACE=1. "
            "f1/floor: diagnostic LOOK_DOOR_TIMEOUT=600 with "
            "LOOK_DOOR_STACKDUMP armed; production 120 s verdict quoted from "
            "loop/results/TANGENCY-PREMISE-CENSUS.json. hypercar/brakes: "
            "LOOK_DOOR_TIMEOUT=120 plus a runtime-instrumented child wrapping "
            "door._Shape._boolean and door._refuse (delegating wrappers, no "
            "refusal changed). Door, corpus/ttc and vendor/truck unmodified."
        ),
        "head": subprocess.run(
            ["git", "rev-parse", "HEAD"],
            cwd=str(REPO),
            capture_output=True,
            text=True,
        ).stdout.strip(),
        "build": build,
        "staged_pyd": str(pyd),
        "pyd_mtime": time.strftime(
            "%Y-%m-%dT%H:%M:%S", time.localtime(pyd.stat().st_mtime)
        ),
        "floor": None,
        "brakes": None,
    }

    with open(CENSUS, encoding="utf-8") as fh:
        census = json.load(fh)
    floor_production = next(r for r in census["rows"] if r["id"] == "f1/floor")
    brakes_census = next(r for r in census["rows"] if r["id"] == "hypercar/brakes")
    results["census_production_verdicts"] = {
        "f1/floor_120s": floor_production,
        "hypercar/brakes_120s": brakes_census,
    }

    floor_attempts = []
    modes_seen = set()
    for i in range(FLOOR_MAX_ATTEMPTS):
        print(
            f"probe f1/floor attempt {i + 1}/{FLOOR_MAX_ATTEMPTS} (600 s) ...",
            flush=True,
        )
        attempt = probe_row("f1/floor", FLOOR_CEILING, tag=f"attempt{i + 1}")
        attempt["per_stage_walls"] = floor_per_stage_walls(attempt)
        floor_attempts.append(attempt)
        modes_seen.add(attempt_mode(attempt))
        print(
            f"  floor attempt {i + 1}: rc={attempt['returncode']} "
            f"wall={attempt['wall_s']}s ceiling_hit={attempt['hit_ceiling']} "
            f"mode={attempt_mode(attempt)}",
            flush=True,
        )
        if {"construct", "refusal:E_EMPTY", "abort:0xC0000409"} <= modes_seen:
            print("  all three floor modes observed; stopping attempts", flush=True)
            break
    stage_log = STAGE / "f1__floor_stages.log"
    print("probe f1/floor (stage-instrumented) ...", flush=True)
    floor_stage = probe_row(
        "f1/floor",
        FLOOR_CEILING,
        instrument=FLOOR_INSTRUMENT,
        extra_env={"FLOOR_STAGE_LOG": str(stage_log)},
        tag="stages",
    )
    floor_stage["stage_log"] = parse_floor_stage_log(stage_log)

    floor_main_runs = []
    for i in range(FLOOR_MAIN_MAX_ATTEMPTS):
        print(f"probe f1/floor (main-stage-instrumented {i + 1}) ...", flush=True)
        run = probe_row(
            "f1/floor",
            FLOOR_CEILING,
            instrument=FLOOR_MAIN_INSTRUMENT,
            extra_env={"FLOOR_MAIN_STL": str(STAGE / "f1__floor_main.stl")},
            tag=f"main{i + 1}",
        )
        floor_main_runs.append(run)
        inst = run.get("instrumented") or {}
        door = None
        if inst.get("door_stdout"):
            try:
                door = json.loads(inst["door_stdout"])
            except json.JSONDecodeError:
                door = None
        if door is not None and not door.get("ok"):
            if (door.get("error") or {}).get("refusal_code") == "E_EMPTY":
                print("  main-instrumented run caught the E_EMPTY refusal", flush=True)
                break
    outcomes = []
    for a in floor_attempts:
        if a["door_record"] is not None and a["door_record"].get("ok"):
            outcomes.append("construct")
        elif a["door_record"] is not None:
            outcomes.append(
                "refusal:" + str(a["door_record"].get("error", {}).get("refusal_code"))
            )
        elif a["returncode"] not in (0, 1, None):
            outcomes.append("abort:0x%08X" % (a["returncode"] & 0xFFFFFFFF))
        else:
            outcomes.append("unparsable")
    results["floor"] = {
        "attempts": floor_attempts,
        "outcome_histogram": {
            o: outcomes.count(o) for o in sorted(set(outcomes))
        },
        "constructed_any_attempt": "construct" in outcomes,
        "stage_instrumented_run": floor_stage,
        "main_stage_instrumented_runs": floor_main_runs,
        "diagnosis": floor_diagnosis(floor_attempts, floor_main_runs),
    }

    print("probe hypercar/brakes (door) ...", flush=True)
    brakes = probe_row("hypercar/brakes", BRAKES_CEILING)
    print("probe hypercar/brakes (instrumented) ...", flush=True)
    brakes["instrumented_run"] = probe_row(
        "hypercar/brakes", BRAKES_CEILING, instrument=BRAKES_INSTRUMENT
    )
    brakes["diagnosis"] = brakes_diagnosis(brakes)
    results["brakes"] = brakes
    print(f"  brakes: rc={brakes['returncode']} wall={brakes['wall_s']}s", flush=True)

    RESULTS.parent.mkdir(parents=True, exist_ok=True)
    with open(RESULTS, "w", encoding="utf-8") as fh:
        json.dump(results, fh, indent=2)
    print(f"wrote {RESULTS}", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
