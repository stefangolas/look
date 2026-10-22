"""Census row driver: the 2B recipe parameterized over MANIFEST rows.

MEASUREMENT HARNESS ONLY. One command runs one corpus row through the landed
census path exactly as the CW1/W2/W3 measurement packets specify: release
build ``-p truck123d --locked`` (through the cargoq shim on PATH), the cdylib
staged as ``truck123d.pyd`` (sha256 + HEAD recorded), serial door runs from
``corpus/ttc`` with ``LOOK_TRACE=1``, ONE fresh python per run, the row run
TWICE, and the two-run determinism bar enforced HERE (the full run records
minus timing-shaped fields, refused runs INCLUDED -- G11, the E9 fix) rather
than in worker memory.

This script never retries a refusal, never widens a cap, and never edits a
MANIFEST row. It reports; the packet worker adjudicates.

The record is ``schema: "census-run.v3"``: alongside the verdict and the run
records it carries the ``realize`` block (the R9-marshal view) --
``{first_unpassed_stage, refusal: {kernel, client}, stage_records[],
oracle: {samples, certified, mismatches}, determinism: {compared, equal}}``.
``--realize`` arms the door's ``LOOK_REALIZE=1`` route so the run reports the
realize pipeline; G10 runs the V1 oracle block on any ``constructed`` row and
a mismatch sets the verdict ``oracle_mismatch``. G12 records
``first_unpassed_stage`` per census so a realize-program packet can quote it
before/after in its ledger row.

Usage::

    python loop/scripts/census_row_driver.py --row f1/monocoque \
        --out loop/results/LP-CW1-F1-MONOCOQUE.json \
        [--id LP-CW1-F1-MONOCOQUE] [--ceiling 600] [--runs 2] [--skip-build]
        [--realize]

Exit codes:
    0  constructed (ok=true, no typed refusal) and deterministic
    2  typed refusal or non-ok door record (payload printed + recorded)
    3  determinism bar failed (full records differ across runs, refused included)
    4  facts vs reference mismatch beyond the recorded tolerances
    5  harness error (build failed, row missing, door unparsable)
    9  constructed but the V1 oracle reported a mismatch (oracle_mismatch)

House rules encoded: door runs are SERIAL (never concurrent); cargo is
invoked as ``cargo`` from PATH so the cargoq shim owns every spike; the
staging dir is per-row; the door, corpus/ttc and vendor/truck are untouched.
"""

from __future__ import annotations

import copy
import hashlib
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

WALL_CLOCK_KEYS = {
    # the original pair-census wall key
    "tube_us",
    # LP-SCHED-TIMERS-1: the phase_wall_diag keys (wall-clock by construction;
    # excluded from the bit-identity check).
    "pairs_us",
    "scheduler_us",
    "membership_us",
    "emit_us",
    "cover_us",
    "queue_us",
    "queue_consult_us",
    "phase_wall_us",
}

# BC-SHIM-2: the verdict vocabulary adds payload keys that are NOT deterministic
# census counters (the new verdict check and the kernel ledger notes). They join
# the exclusion list so the determinism bar never compares notes payload (the
# TIMERS-1 trap: an unexcluded new key fails every determinism check).
STABLE_COUNTER_EXCLUSIONS = frozenset(WALL_CLOCK_KEYS) | {
    "not_built_check",
    "ledger_notes",
}

# RZ-32 (census-run.v3, G11): the determinism bar now compares the FULL run
# records across runs, refused runs included (the E9 fix), minus timing-shaped
# fields. Exclusions are named field-by-field at any depth -- never a whole
# block -- so the typed refusal payload (the E-R5 {kernel, client} namespaces)
# is compared in full. See the stop condition: a timing-shaped field inside a
# refusal is excluded only by naming it here with its reason.
TIMING_KEYS = frozenset(WALL_CLOCK_KEYS) | {
    # the driver's own per-run wall clock, and the ceiling flag derived from it
    "wall_s",
    "hit_ceiling",
    # the dry-trace constructive-build budget note (a recorded duration)
    "slow_s",
}
RUN_LOCATED_KEYS = frozenset({
    # run identity and per-run temp paths: location, not content
    "tag",
    "stderr_path",
    "stackdump_path",
})
DIAGNOSTIC_TEXT_KEYS = frozenset({
    # raw [trace] text embeds phase_wall_diag durations, so the full text is not
    # a stable counter; the structured trace_projection/counters ARE compared.
    "stderr_full",
    "stderr_tail",
    # a ceiling run's call-stack text is a liveness artefact (timing-shaped)
    "stackdump_tail",
})
# BC-SHIM-2 policy carried into the full-record comparison: the verdict-vocabulary
# payload keys are not run content, so they never gate determinism (they stay in
# STABLE_COUNTER_EXCLUSIONS for the counter-level view too).
NON_CONTENT_KEYS = frozenset({
    "not_built_check",
    "ledger_notes",
})

# RZ-32: the record schema version (emission guide Part III item 4). Any field
# addition bumps this and appends to the index in
# docs/EMISSION_INSPECTION_GUIDE.md Part II section 3.
SCHEMA = "census-run.v3"

# BC-SHIM-2A: the authoring-layer dry-trace verb classes. The driver records
# per-row counts and, when `--dry-trace` is set (LOOK_DRY_TRACE=1 in the door),
# asserts the trace is non-empty: the blindness BC-010 found (a boolean that
# hangs in the kernel funnel never refuses, so the refusal-boundary trace was
# empty) fails the harness here instead of returning an empty survey.
BOOLEAN_VERBS = frozenset({"cut", "fuse", "intersect", "subtract", "union"})
COMPOSITION_VERBS = frozenset({"mirror", "group"})
PROBE_VERBS = frozenset(
    {"obox", "is_valid_shape", "repair", "volume", "bbox", "validity"}
)


def summarize_op_trace(entries):
    """Per-row counts over the authoring-layer op trace.

    `ops_total` is every recorded op; `booleans` / `compositions` / `probes`
    are the verb-class counts. Never raises: a missing/odd trace is zero."""
    entries = entries or []
    verbs = [e.get("verb") for e in entries if isinstance(e, dict)]
    return {
        "ops_total": len(entries),
        "booleans": sum(1 for verb in verbs if verb in BOOLEAN_VERBS),
        "compositions": sum(1 for verb in verbs if verb in COMPOSITION_VERBS),
        "probes": sum(1 for verb in verbs if verb in PROBE_VERBS),
    }


def arg_value(flag, default):
    if flag in sys.argv:
        index = sys.argv.index(flag)
        if index + 1 < len(sys.argv):
            return sys.argv[index + 1]
    return default


def run(cmd, *, cwd, env, timeout, input_text=None):
    t0 = time.time()
    proc = subprocess.run(
        cmd, cwd=str(cwd), env=env, capture_output=True, text=True,
        timeout=timeout, input=input_text,
    )
    return proc, round(time.time() - t0, 3)


def build_release(env):
    cmd = ["cargo", "build", "--release", "-p", "truck123d", "--locked"]
    proc, wall = run(cmd, cwd=REPO, env=env, timeout=2400.0)
    return {
        "cmd": " ".join(cmd),
        "returncode": proc.returncode,
        "wall_s": wall,
        "stdout_tail": (proc.stdout or "")[-1200:],
        "stderr_tail": (proc.stderr or "")[-1200:],
    }


def find_release_dll():
    candidates = []
    env_td = os.environ.get("CARGO_TARGET_DIR")
    if env_td:
        candidates.append(Path(env_td) / "release" / "truck123d.dll")
    candidates.append(REPO / "target" / "release" / "truck123d.dll")
    found = [p for p in candidates if p.is_file()]
    if not found:
        raise SystemExit("no release truck123d.dll found; run the release build")
    return max(found, key=lambda p: p.stat().st_mtime)


def stage_pyd(dll, stage_dir):
    stage_dir.mkdir(parents=True, exist_ok=True)
    pyd = stage_dir / "truck123d.pyd"
    shutil.copyfile(dll, pyd)
    sha = hashlib.sha256(pyd.read_bytes()).hexdigest()
    return pyd, sha


def stage_pyd_on_pythonpath(env, stage_dir):
    """Prepend the staged-pyd dir to ``PYTHONPATH`` (NOT merely ``PATH``).

    BC-SHIM-2 Part D. PATH-prepend alone is wrong: the interpreter's stdlib
    directory ships a stale ``truck123d.pyd`` (the Sep-16 build), and an
    ``import truck123d`` searches the stdlib/site dirs that sit on ``sys.path``
    ahead of any bare ``PATH`` entry, so the stale binary silently wins (the
    spec s10 staging trap). A ``PYTHONPATH`` entry is searched *before* the
    stdlib/site dirs, so the freshly staged pyd is the one imported.
    """
    existing = env.get("PYTHONPATH")
    env["PYTHONPATH"] = os.pathsep.join(
        [str(stage_dir)] + ([existing] if existing else [])
    )
    return env


def door_env(ceiling, stage_dir, stackdump, extra_env=None, realize=False):
    env = dict(os.environ)
    env["PYTHONIOENCODING"] = "utf-8"
    env["LOOK_TRACE"] = "1"
    env["LOOK_DOOR_TIMEOUT"] = str(ceiling)
    if realize:
        # RZ-32: route the door's facts/mesh queries to the realize entry
        # (``truck123d.bd_realize``, R9-marshal) so the census observes the
        # realize pipeline and its typed refusal carries the E-R5 namespaces.
        env["LOOK_REALIZE"] = "1"
    # Threading history: rayon defaults to one worker per LOGICAL core (16
    # here) - 16 concurrent interval-B&B pair bodies into ~3.5 GB free
    # thrashed the pagefile and inflated heavy pairs 15-30x (1253-1330s vs
    # 26-174s single-threaded), paid twice (2026-09-19). The first response
    # capped the pool at 4. 2026-09-21 owner directive: default to PHYSICAL
    # cores - rayon keeps work-stealing (the cap only sizes the pool), the
    # per-eval working set is small (16-49 cache-resident coefficients), and
    # the thrash mechanism was never root-caused (the theorem spec's finding
    # #1 challenges the memory reading). The wave-end instrumented census at
    # the composed HEAD is the validation run; an explicit RAYON_NUM_THREADS
    # in the caller's environment still wins.
    try:
        import psutil
        _phys = psutil.cpu_count(logical=False) or os.cpu_count() or 4
    except ImportError:
        _phys = 10  # this machine's physical core count, measured 2026-09-20
    env.setdefault("RAYON_NUM_THREADS", str(_phys))
    # Owner directive 2026-09-14 (door.py): a ceiling kill must leave a
    # call-stack dump behind so the slow path is diagnosable, not silent.
    env["LOOK_DOOR_STACKDUMP"] = str(stackdump)
    # BC-SHIM-2 Part D: make the door log the truck123d module it imported.
    env["LOOK_RECORD_PYD"] = "1"
    stage_pyd_on_pythonpath(env, stage_dir)
    env["PATH"] = os.pathsep.join([str(stage_dir), env.get("PATH", "")])
    if extra_env:
        env.update(extra_env)
    return env


def probe_pyd_import(stage_dir):
    """BC-SHIM-2 Part D startup assertion: log which ``truck123d`` the staged
    PYTHONPATH resolves to in a fresh interpreter and assert it is the staged
    pyd, so a stale-pyd run is diagnosable from the run record alone."""
    env = dict(os.environ)
    env["PYTHONIOENCODING"] = "utf-8"
    stage_pyd_on_pythonpath(env, stage_dir)
    env["PATH"] = os.pathsep.join([str(stage_dir), env.get("PATH", "")])
    code = (
        "import json\n"
        "try:\n"
        "    import truck123d\n"
        "    print(json.dumps({'ok': True, 'file': getattr(truck123d, '__file__', None)}))\n"
        "except Exception as exc:\n"
        "    print(json.dumps({'ok': False, 'error': type(exc).__name__ + ': ' + str(exc)}))\n"
    )
    expected = str(stage_dir / "truck123d.pyd")
    try:
        proc = subprocess.run(
            [sys.executable, "-c", code], env=env, capture_output=True,
            text=True, timeout=180.0,
        )
    except Exception as exc:  # noqa: BLE001 - a probe never fails the harness
        return {"ok": False, "error": f"{type(exc).__name__}: {exc}",
                "expected": expected, "pythonpath": env["PYTHONPATH"],
                "asserted": False}
    try:
        info = json.loads(proc.stdout.strip().splitlines()[-1])
    except Exception:  # noqa: BLE001
        info = {"ok": False,
                "error": (proc.stderr or proc.stdout or "no output")[-400:]}
    info["expected"] = expected
    info["pythonpath"] = env["PYTHONPATH"]
    info["asserted"] = bool(info.get("ok")) and os.path.normcase(
        info.get("file") or ""
    ) == os.path.normcase(expected)
    return info


def file_sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


REFUSAL_PROPAGATION_SCRIPT = r"""
import json
import sys

sys.path.insert(0, sys.argv[1])
import door

KERNEL = {
    "kind": "unsupported_envelope",
    "envelope": "non_canonical_carrier",
    "refusal_code": "E_UNSUPPORTED_ENVELOPE",
    "backing": "unsupported",
    "stage": "R1-lift",
    "property": "carrier",
    "leaves": [[[1, 2, 3, 4], 7]],
    "node": [0],
    "evidence": {"predicate": "carrier_admission"},
    "ibox": None,
    "partial": None,
}


class Refused(Exception):
    def __init__(self, message):
        super().__init__(message)
        self.typed = True
        self.payload = {"kernel": KERNEL, "client": {}, "extensions": {}}
        self.client = {}


class Stub:
    def __init__(self):
        self.calls = []

    def bd_realize(self, text):
        self.calls.append("bd_realize")
        raise Refused(
            "kernel refusal: R1-lift refused: "
            "UnsupportedEnvelope(NonCanonicalCarrier)"
        )

    def bd_facts(self, text):
        # A valid facts row proves a facts-first call order would silently
        # succeed: the regression only passes when realize runs first.
        self.calls.append("bd_facts")
        return json.dumps({
            "solid_count": 1,
            "volume": 8.0,
            "volume_bracket": [8.0, 8.0],
            "bbox": [[0.0, 0.0, 0.0], [2.0, 2.0, 2.0]],
        })


def capture(fn, record_error=False):
    try:
        value = fn()
    except BaseException as exc:
        caught = {
            "raised": True,
            "name": type(exc).__name__,
            "code": getattr(exc, "refusal_code", None),
            "payload": getattr(exc, "payload", None),
            "message": str(exc),
        }
        if record_error:
            caught["error"] = door._error_record(
                exc, module="lib.test", entry="probe"
            )
        return caught
    return {"raised": False, "value": value}


stub = Stub()
door._T123D = stub
part = door._Part({"kind": "spline_loft", "sections": []})

out = {
    "kernel": KERNEL,
    "facts": capture(part._facts),
    "wrapped": capture(lambda: part.wrapped, record_error=True),
}
out["calls"] = stub.calls
print(json.dumps(out))
"""


def run_refusal_propagation_selftest():
    """RZ-57 regression: a kernel refusal crosses the door's row-walk layers
    verbatim, never as the door's E_NOT_A_KERNEL_ROW probe refusal.

    Mirrors the rz45_default.rs ROUTE_SCRIPT pattern: a subprocess imports the
    door, installs a stub `_T123D` whose `bd_realize` raises the kernel
    refusal while `bd_facts` would answer a valid facts row, then drives
    `_facts` -> `wrapped` -> `_error_record`."""
    env = dict(os.environ)
    env["LOOK_REALIZE"] = "1"
    env["PYTHONIOENCODING"] = "utf-8"
    env.pop("LOOK_DRY_TRACE", None)
    try:
        proc = subprocess.run(
            [sys.executable, "-c", REFUSAL_PROPAGATION_SCRIPT, str(CORPUS)],
            cwd=str(REPO), env=env, capture_output=True, text=True, timeout=120.0,
        )
    except subprocess.TimeoutExpired:
        print("RZ-57 refusal propagation selftest: FAIL (timeout)", flush=True)
        return 1
    if proc.returncode != 0:
        print("RZ-57 refusal propagation selftest: FAIL (door subprocess)", flush=True)
        print((proc.stderr or proc.stdout or "")[-1200:], flush=True)
        return 1
    try:
        out = json.loads(proc.stdout.strip().splitlines()[-1])
    except (IndexError, json.JSONDecodeError):
        print("RZ-57 refusal propagation selftest: FAIL (unparsable output)", flush=True)
        print((proc.stdout or "")[-1200:], flush=True)
        return 1

    kernel = out.get("kernel") or {}
    facts = out.get("facts") or {}
    wrapped = out.get("wrapped") or {}
    error = wrapped.get("error") or {}
    payload = error.get("payload") or {}
    problems = []
    if not facts.get("raised") or facts.get("name") != "Refused":
        problems.append("_facts did not raise the kernel Refused")
    if facts.get("code") == "E_NOT_A_KERNEL_ROW":
        problems.append("_facts converted the kernel refusal to E_NOT_A_KERNEL_ROW")
    if not wrapped.get("raised") or wrapped.get("name") != "Refused":
        problems.append("wrapped did not raise the kernel Refused")
    if ((wrapped.get("payload") or {}).get("kernel")) != kernel:
        problems.append("wrapped did not carry the kernel namespace verbatim")
    if error.get("kind") != "Refused":
        problems.append("the surfaced record is not the kernel Refused")
    if error.get("refusal_code") in (None, "E_NOT_A_KERNEL_ROW"):
        problems.append("the surfaced record lost the kernel refusal category")
    if kernel.get("refusal_code") and error.get("refusal_code") != kernel.get("refusal_code"):
        problems.append("the surfaced record does not carry the kernel refusal_code")
    if payload.get("kernel") != kernel:
        problems.append("the surfaced record lost the kernel payload")
    if out.get("calls") != ["bd_realize", "bd_realize"]:
        problems.append(
            "call order is not realize-first (calls=%r)" % (out.get("calls"),)
        )
    if problems:
        print("RZ-57 refusal propagation selftest: FAIL", flush=True)
        for problem in problems:
            print("  - " + problem, flush=True)
        print(json.dumps(out, indent=2), flush=True)
        return 1
    print("RZ-57 refusal propagation selftest: PASS", flush=True)
    return 0


def parse_tokens(body):
    fields = {}
    for token in body.split(" ")[1:]:
        if "=" not in token:
            continue
        key, value = token.split("=", 1)
        try:
            fields[key] = int(value)
        except ValueError:
            try:
                fields[key] = float(value)
            except ValueError:
                fields[key] = value
    return fields


def parse_trace(stderr):
    lines = []
    for line in (stderr or "").splitlines():
        if "[trace]" in line:
            lines.append(line.split("[trace]", 1)[1].strip())
    projection = None
    per_pair = []
    for body in lines:
        head = body.split(" ", 1)[0]
        if head == "trace_projection":
            projection = parse_tokens(body)
        elif head == "seed_diag":
            per_pair.append(parse_tokens(body))
    return projection, per_pair, len(lines)


def parse_door_stdout(stdout):
    text = (stdout or "").strip()
    if not text:
        return None, "empty stdout"
    try:
        return json.loads(text), None
    except json.JSONDecodeError:
        start = text.find("{")
        end = text.rfind("}")
        if start >= 0 and end > start:
            try:
                return json.loads(text[start : end + 1]), None
            except json.JSONDecodeError as exc:
                return None, str(exc)
        return None, "no JSON object in stdout"


def probe_row(row, row_id, ceiling, stage_dir, tag, dry_trace=False, realize=False):
    stl = stage_dir / (row_id.replace("/", "__") + "_" + tag + ".stl")
    stackdump = stage_dir / f"stack_{row_id.replace('/', '__')}_{tag}.txt"
    cmd = [
        sys.executable, str(DOOR), "--engine", "truck",
        row["tree"], row["module"], row["entry"],
        json.dumps(row.get("args", [])), str(stl),
    ]
    extra_env = {
        # BC-SHIM-2 Part B: give the door the row identity for fixture.json.
        "LOOK_FIXTURE_ROW": row_id,
        # BO-010 L1: arm the door's operand dump on EVERY census run so the
        # record carries the operand hashes `not_built_check` compares. Without
        # it the check is undecided and the census used to fail open. A per-run
        # temp dir keeps runs from sharing operands.
        "LOOK_DUMP_FIXTURES": tempfile.mkdtemp(
            prefix=f"fixture_{row_id.replace('/', '__')}_{tag}_",
            dir=str(stage_dir),
        ),
    }
    if dry_trace:
        # BC-SHIM-2A: the BC-010 path arms the authoring-layer dry trace in
        # the door, so the op inventory is recorded at the call site (no
        # boolean funnel, no ceiling) and the blindness check applies.
        extra_env["LOOK_DRY_TRACE"] = "1"
    env = door_env(
        ceiling, stage_dir, stackdump, extra_env=extra_env, realize=realize
    )
    try:
        proc, wall = run(cmd, cwd=CORPUS, env=env, timeout=ceiling + 120.0)
        timed_out = False
    except subprocess.TimeoutExpired as exc:
        proc = exc
        wall = ceiling + 120.0
        timed_out = True

    stdout = proc.stdout if isinstance(proc.stdout, str) else ""
    stderr = proc.stderr if isinstance(proc.stderr, str) else ""
    door_record, parse_error = parse_door_stdout(stdout)
    projection, per_pair, trace_line_count = parse_trace(stderr)
    counters = None
    if projection is not None:
        counters = {k: v for k, v in projection.items() if k != "seed_codes"}
    if projection is not None:
        counters = {k: v for k, v in projection.items() if k != "seed_codes"}
    refusal = (door_record or {}).get("error") or {}
    stack_text = None
    if stackdump.is_file():
        stack_text = stackdump.read_text(encoding="utf-8", errors="replace")[-4000:]
    # BC-SHIM-2 Part A: the result STL hash the not_built check compares. The
    # driver computes it from the row's own export, so the check works even
    # when the fixture dump flag is unset.
    result_stl_sha256 = file_sha256(stl) if stl.is_file() else None
    return {
        "row": row_id,
        "tag": tag,
        "ceiling_s": ceiling,
        "wall_s": wall,
        "hit_ceiling": timed_out or wall > ceiling,
        "returncode": getattr(proc, "returncode", None),
        "door_ok": (door_record or {}).get("ok"),
        "door_refusal_code": refusal.get("refusal_code"),
        "door_refusal_payload": refusal,
        "stdout_parse_error": parse_error,
        "stderr_trace_lines": trace_line_count,
        "trace_projection": projection,
        "counters": counters,
        "facts": (door_record or {}).get("facts"),
        "result_stl_sha256": result_stl_sha256,
        "operands": (door_record or {}).get("operands"),
        "fixture": (door_record or {}).get("fixture"),
        "op_trace": (door_record or {}).get("op_trace"),
        "op_trace_counts": summarize_op_trace((door_record or {}).get("op_trace")),
        "ledger_notes": (door_record or {}).get("ledger_notes"),
        "pyd_module_file": (door_record or {}).get("pyd_module_file"),
        "stackdump_path": str(stackdump) if stackdump.is_file() else None,
        "stackdump_tail": stack_text,
        "stderr_tail": (stderr or "")[-1200:],
        "stderr_full": stderr,
    }


def stable_counters(record):
    return {
        k: v for k, v in (record.get("counters") or {}).items()
        if k not in STABLE_COUNTER_EXCLUSIONS
    }


def _scrub_timing(value):
    """Drop timing-shaped and raw-diagnostic keys by name at any depth.

    Recurses into dicts and lists so a wall key nested in ``trace_projection``,
    ``counters`` or an op note is removed too. Never removes a block: only the
    named fields listed in TIMING_KEYS / DIAGNOSTIC_TEXT_KEYS."""
    if isinstance(value, dict):
        return {
            key: _scrub_timing(item) for key, item in value.items()
            if key not in TIMING_KEYS
            and key not in DIAGNOSTIC_TEXT_KEYS
            and key not in NON_CONTENT_KEYS
        }
    if isinstance(value, list):
        return [_scrub_timing(item) for item in value]
    return value


def determinism_view(record):
    """The semantic content of one run record for the G11 comparison.

    Run-located keys (the run tag, the per-run temp paths) are removed, then
    timing-shaped keys are scrubbed at any depth. The typed refusal payload is
    NOT excluded: it is compared in full, refused runs included (the E9 fix)."""
    view = {
        key: value for key, value in record.items()
        if key not in RUN_LOCATED_KEYS
    }
    return _scrub_timing(view)


def determinism_report(first, others):
    """G11: compare every run's full record (the first included).

    Returns ``{compared, equal, differing_runs}``; ``compared`` is the number
    of run records in the comparison (both runs, refused included), and
    ``differing_runs`` names the runs that disagree with the first."""
    base = determinism_view(first)
    differing = [r.get("tag") for r in others if determinism_view(r) != base]
    return {
        "compared": len(others) + 1,
        "equal": not differing,
        "differing_runs": differing,
    }


def realize_namespaces(record):
    """The E-R5 ``{kernel, client}`` namespaces of a run's typed refusal.

    Under ``LOOK_REALIZE=1`` the door's payload is ``{kernel, client,
    extensions}`` (the serialized realize ``Refusal`` under ``kernel``); the
    legacy path's frozen v1 payload has no such keys, so both answer ``None``."""
    refusal = record.get("door_refusal_payload") or {}
    payload = refusal.get("payload") if isinstance(refusal, dict) else None
    if not isinstance(payload, dict):
        return None, None
    return payload.get("kernel"), payload.get("client")


def realize_stage_record(record):
    """One terminal realize stage record for a run (the R9-marshal view).

    The RDR section 5.1 stage-entry record stream is not landed, so the driver
    records the one stage fact the door emits: for a refused run, the stage it
    stopped at (``stage``/``node``/``backing``/``kind``/``property`` of the
    serialized ``Refusal``); for a constructed run, a completed marker. It
    never invents stages the run did not report (ORCHESTRATOR section 6)."""
    kernel, _client = realize_namespaces(record)
    if isinstance(kernel, dict):
        return {
            "run": record.get("tag"),
            "passed": False,
            "stage": kernel.get("stage"),
            "node": kernel.get("node"),
            "backing": kernel.get("backing"),
            "kind": kernel.get("kind"),
            "property": kernel.get("property"),
        }
    if record.get("door_ok") is True:
        return {"run": record.get("tag"), "passed": True, "stage": None}
    return None


def oracle_result(record):
    """G10: the V1 oracle outcome carried on a run record.

    The native V1 sampling runner (RZ-24) reports ``{samples, certified,
    mismatches}`` on the realized result; the driver aggregates that block and
    treats its absence as ``0/0/0`` (nothing sampled, nothing asserted). A
    ``constructed`` row whose ``mismatches`` is nonzero is the
    ``oracle_mismatch`` verdict."""
    oracle = record.get("oracle")
    if not isinstance(oracle, dict):
        return {"samples": 0, "certified": 0, "mismatches": 0}

    def _count(key):
        value = oracle.get(key)
        return value if isinstance(value, int) and not isinstance(value, bool) else 0

    return {
        "samples": _count("samples"),
        "certified": _count("certified"),
        "mismatches": _count("mismatches"),
    }


def realize_block(first, runs, determinism):
    """The v3 ``realize`` block: the R9-marshal view of one census row.

    Built from the door's typed refusal (the E-R5 two namespaces) and each
    run's terminal stage record; ``first_unpassed_stage`` is the ``kernel``
    stage of the refusal (None when no realize stage was reported)."""
    kernel, client = realize_namespaces(first)
    first_unpassed = kernel.get("stage") if isinstance(kernel, dict) else None
    stage_records = [
        entry for entry in (realize_stage_record(run) for run in runs)
        if entry is not None
    ]
    return {
        "first_unpassed_stage": first_unpassed,
        "refusal": {"kernel": kernel, "client": client},
        "stage_records": stage_records,
        "oracle": oracle_result(first),
        "determinism": determinism,
    }


def check_facts(door_facts, reference):
    """Compare door facts against reference facts under the recorded tolerances.

    Returns (verdict, detail). verdict in {match, mismatch, not_comparable}.
    Only checks what BOTH sides actually record; a missing key on either side
    is not a mismatch.
    """
    if not isinstance(door_facts, dict) or not isinstance(reference, dict):
        return "not_comparable", "missing door facts or reference facts"
    ref_facts = reference.get("facts") or {}
    tol = reference.get("tolerances") or {}
    detail = {}
    if "solid_count" in door_facts and "solid_count" in ref_facts:
        ok = door_facts["solid_count"] == ref_facts["solid_count"]
        detail["solid_count"] = {"door": door_facts["solid_count"], "ref": ref_facts["solid_count"], "ok": ok}
        if not ok:
            return "mismatch", detail
    if "volume" in door_facts and "volume" in ref_facts:
        rel_tol = tol.get("volume_rel", 1e-4)
        abs_tol = tol.get("volume_abs", 1e-6)
        a, b = door_facts["volume"], ref_facts["volume"]
        if isinstance(a, (int, float)) and isinstance(b, (int, float)):
            ok = abs(a - b) <= max(abs_tol, rel_tol * max(abs(a), abs(b)))
            detail["volume"] = {"door": a, "ref": b, "rel": rel_tol, "ok": ok}
            if not ok:
                return "mismatch", detail
    if "bbox" in door_facts and "bbox" in ref_facts:
        bbox_tol = tol.get("bbox_abs", 1e-3)
        try:
            worst = max(
                abs(x - y)
                for da, db in zip(door_facts["bbox"], ref_facts["bbox"])
                for x, y in zip(da, db)
            )
            ok = worst <= bbox_tol
        except (TypeError, ValueError):
            return "not_comparable", "bbox shapes differ"
        detail["bbox_worst_abs"] = {"door_vs_ref": worst, "tol": bbox_tol, "ok": ok}
        if not ok:
            return "mismatch", detail
    if not detail:
        return "not_comparable", "no overlapping fact keys"
    return "match", detail


def not_built_check(record):
    """BC-SHIM-2 Part A: does the result mesh equal one of an operand's meshes?

    The kernel's boolean result path emits the base operand's mesh for an
    un-built node (verified 2026-10-09: ``append_node_mesh`` returns the base
    operand for any Boolean node), so a "green" boolean row can ship the uncut
    skin. The comparison is hash-only: the result STL's sha256 against each
    operand mesh hash. Operand hashes come from the door's per-run export; when
    the operands were not exported they come from the fixture manifest recorded
    on the run record (never a directory listing)."""
    result_sha = record.get("result_stl_sha256")
    operands = record.get("operands") or []
    operand_hashes = [
        op.get("sha256") for op in operands
        if isinstance(op, dict) and op.get("sha256")
    ]
    if not operand_hashes:
        fixture = record.get("fixture") or {}
        operand_hashes = [
            op.get("sha256") for op in (fixture.get("operands") or [])
            if isinstance(op, dict) and op.get("sha256")
        ]
    match = None
    if result_sha and operand_hashes:
        match = result_sha in operand_hashes
    return {
        "result_sha256": result_sha,
        "operands": operand_hashes,
        "match": match,
    }


def derive_verdict(first, others, reference):
    """The C4 verdict vocabulary, in contract order (census-run.v3).

    ``ceiling`` / ``facts_mismatch`` keep their landed semantics; ``refused``
    gains ``refusal_property`` / ``refusal_where``; ``not_built``,
    ``constructed_with_notes`` and ``unverified`` keep the BC-SHIM-2 meaning
    (``unverified`` still keeps the census from failing open into
    ``constructed``). RZ-32 adds G11 (``nondeterministic`` now compares the
    FULL records of BOTH runs at every depth minus timing, refused runs
    included -- the E9 fix) and G10 (``oracle_mismatch``: a constructed row
    whose V1 oracle reports a mismatch). Verdicts are exactly: constructed,
    constructed_with_notes, not_built, unverified, refused, ceiling,
    nondeterministic, facts_mismatch, oracle_mismatch (snake_case JSON
    contract)."""
    derived = {
        "not_built_check": None,
        "ledger_notes": None,
        "op_trace": first.get("op_trace"),
        "refusal_property": None,
        "refusal_where": None,
    }
    determinism = determinism_report(first, others)
    oracle = oracle_result(first)
    derived["determinism"] = determinism
    derived["oracle"] = oracle
    if first.get("door_ok") is None and first.get("hit_ceiling"):
        derived["verdict"] = "ceiling"
    elif not determinism["equal"]:
        # G11 (E9): a run whose full record differs across runs is
        # nondeterministic, whether it constructed or refused -- the refusal
        # payload is part of the compared record.
        derived["verdict"] = "nondeterministic"
    elif first.get("door_ok") is not True:
        refusal = first.get("door_refusal_payload") or {}
        derived["refusal_property"] = (
            refusal.get("payload") if refusal.get("payload") is not None
            else refusal.get("verb") or refusal.get("carrier")
        )
        derived["refusal_where"] = refusal.get("client_site")
        derived["verdict"] = "refused"
        # M2 witness discipline (loop/STATE.md 2026-10-19): a refusal whose
        # kernel leaves list is empty carries NO location data - record that
        # as `unverified`, never as neutral. Interpretation of the payload
        # tags goes through loop/census_vocab.py (M1), not prose.
        rp = derived["refusal_property"]
        if isinstance(rp, dict):
            # Copy before annotating: the run records were already compared
            # for determinism above, and the saved per-run payloads must stay
            # byte-consistent across runs (the in-place annotation of run 1
            # only made the saved artifacts differ run-to-run - the V5
            # track_rod incident, 2026-10-21).
            rp = copy.deepcopy(rp)
            derived["refusal_property"] = rp
            kernel = rp.get("kernel") or {}
            if not kernel.get("leaves"):
                kernel["witness_status"] = "unverified"
                rp["kernel"] = kernel
    else:
        check = not_built_check(first)
        derived["not_built_check"] = check
        if check.get("match"):
            derived["verdict"] = "not_built"
        elif first.get("boolean_count") == 0:
            # BO-070 harness: a zero-boolean row's mesh is determined
            # entirely by its constructive operators — there is no boolean
            # result to differ-compare against, so the hash check cannot
            # apply. Verified by construction, not failed open.
            derived["verdict"] = "constructed"
            derived["verified_constructive"] = True
        elif check.get("match") is None:
            derived["verdict"] = "unverified"
        else:
            notes = first.get("ledger_notes")
            if notes:
                derived["ledger_notes"] = notes
                derived["verdict"] = "constructed_with_notes"
            else:
                derived["verdict"] = "constructed"
        # G10: a constructed row must pass the V1 oracle; a mismatch is its
        # own verdict, never a green run.
        if (
            derived["verdict"] in ("constructed", "constructed_with_notes")
            and oracle["mismatches"] > 0
        ):
            derived["verdict"] = "oracle_mismatch"
    facts_verdict, facts_detail = check_facts(first.get("facts"), reference or {})
    derived["facts_verdict"] = facts_verdict
    derived["facts_detail"] = facts_detail
    if derived["verdict"] == "constructed" and facts_verdict == "mismatch":
        derived["verdict"] = "facts_mismatch"
    return derived


def main() -> int:
    row_id = arg_value("--row", None)
    if not row_id:
        raise SystemExit("--row <manifest row id> is required")
    out_path = Path(arg_value("--out", str(REPO / "loop" / "results" / "CENSUS-ROW.json")))
    result_id = arg_value("--id", out_path.stem)
    ceiling = float(arg_value("--ceiling", "600"))
    runs_n = int(arg_value("--runs", "2"))
    skip_build = "--skip-build" in sys.argv
    # BC-SHIM-2A: the census driver's BC-010 path. `--dry-trace` sets
    # LOOK_DRY_TRACE=1 in the door (authoring-layer op trace, no boolean
    # funnel) and enforces the blindness check below.
    dry_trace = "--dry-trace" in sys.argv
    # RZ-32: `--realize` sets LOOK_REALIZE=1 in the door so the row runs the
    # realize pipeline (R9-marshal) and its typed refusal carries the E-R5
    # {kernel, client} namespaces the `realize` block records.
    realize = "--realize" in sys.argv

    with open(MANIFEST, encoding="utf-8") as fh:
        manifest = {r["id"]: r for r in json.load(fh)["rows"]}
    if row_id not in manifest:
        raise SystemExit(f"row {row_id!r} not in MANIFEST")
    row = manifest[row_id]

    env = dict(os.environ)
    env["PYTHONIOENCODING"] = "utf-8"

    build = None
    if not skip_build:
        print("building release truck123d (via cargoq shim on PATH) ...", flush=True)
        build = build_release(env)
        print(f"build rc={build['returncode']} wall={build['wall_s']}s", flush=True)
        if build["returncode"] != 0:
            raise SystemExit("release build failed; see build.stderr_tail")

    stage_dir = Path(tempfile.gettempdir()) / "opencode" / f"pyd-census-{row_id.replace('/', '__')}"
    dll = find_release_dll()
    pyd, pyd_sha256 = stage_pyd(dll, stage_dir)
    head = subprocess.run(["git", "rev-parse", "HEAD"], cwd=str(REPO), capture_output=True, text=True).stdout.strip()
    print(f"staged {dll} -> {pyd} (sha256 {pyd_sha256[:16]}..., HEAD {head[:8]})", flush=True)

    # BC-SHIM-2 Part D startup assertion: prove the staged pyd is what a fresh
    # interpreter on the staging PYTHONPATH actually imports (the stale Sep-16
    # stdlib pyd trap, spec s10).
    pyd_staging = probe_pyd_import(stage_dir)
    print(
        f"pyd import assertion: asserted={pyd_staging.get('asserted')} "
        f"file={pyd_staging.get('file')}",
        flush=True,
    )
    # BC-SHIM-2 Part B: fixture.json identity the door cannot know on its own.
    os.environ["LOOK_FIXTURE_HEAD"] = head
    os.environ["LOOK_FIXTURE_PYD_SHA256"] = pyd_sha256

    runs = []
    for index in range(1, runs_n + 1):
        print(f"door run {index}/{runs_n}: {row_id} ({int(ceiling)} s cap) ...", flush=True)
        record = probe_row(
            row, row_id, ceiling, stage_dir, f"run{index}",
            dry_trace=dry_trace, realize=realize,
        )
        runs.append(record)
        print(
            f"  run {index}: rc={record['returncode']} wall={record['wall_s']}s "
            f"ok={record['door_ok']} refusal={record['door_refusal_code']} "
            f"ceiling_hit={record['hit_ceiling']}",
            flush=True,
        )

    first = runs[0]
    others = runs[1:]

    # Facts vs reference (recorded under the row's own tolerances).
    reference = None
    if row.get("reference"):
        ref_path = CORPUS / "reference" / row["reference"]
        if ref_path.is_file():
            reference = json.loads(ref_path.read_text(encoding="utf-8"))

    # BC-SHIM-2 Part A: the C4 verdict vocabulary (single derivation point, so
    # the unit smoke can exercise every class on a synthetic run record).
    derived = derive_verdict(first, others, reference or {})
    verdict = derived["verdict"]
    facts_verdict = derived["facts_verdict"]
    facts_detail = derived["facts_detail"]

    # BC-SHIM-2A: the blindness check. In dry-trace mode the op inventory is an
    # authoring-layer fact and MUST be non-empty; an empty trace means the
    # instrument is blind and the run fails the harness instead of returning an
    # empty survey.
    op_trace_entries = first.get("op_trace") or []
    op_trace_counts = summarize_op_trace(op_trace_entries)
    blindness_failure = bool(dry_trace) and not op_trace_entries
    if blindness_failure:
        print(
            "DRY-TRACE BLINDNESS CHECK FAILED: LOOK_DRY_TRACE=1 but op_trace is "
            "empty; failing the harness rather than returning an empty survey.",
            flush=True,
        )

    if verdict == "ceiling":
        # Owner directive 2026-09-14: a ceiling hit is a CEILING verdict
        # booking a faster solver, never a silent retry; the run died at the
        # cap with no door record. The stackdump is the evidence.
        print("CEILING VERDICT: the run hit the timeout cap with no door record.", flush=True)
        for r in runs:
            print(
                f"  run {r['tag']}: wall={r['wall_s']}s stackdump={r['stackdump_path']}",
                flush=True,
            )
            if r["stackdump_tail"]:
                print(r["stackdump_tail"], flush=True)
    elif verdict == "refused":
        # Typed refusal / non-ok door record: report and STOP (exit 2). No retry.
        print("TYPED REFUSAL / non-ok door record; full payload:", flush=True)
        print(json.dumps({
            "row": row_id,
            "refusal_code": first["door_refusal_code"],
            "refusal_property": derived["refusal_property"],
            "refusal_where": derived["refusal_where"],
            "payload": first["door_refusal_payload"],
            "counters": first["counters"],
            "stderr_tail": first["stderr_tail"],
        }, indent=2), flush=True)
    elif verdict == "nondeterministic":
        # G11: the full records differ (refused runs included). Show the
        # differing top-level keys of the determinism view against each run.
        print("DETERMINISM BAR FAILED: run records differ across runs:", flush=True)
        base = determinism_view(first)
        for r in others:
            view = determinism_view(r)
            delta = {
                k: [base.get(k), view.get(k)]
                for k in sorted(set(base) | set(view))
                if base.get(k) != view.get(k)
            }
            print(
                f"  run {r.get('tag')} vs run {first.get('tag')}: "
                f"{json.dumps(delta, indent=2)}",
                flush=True,
            )
    elif verdict == "oracle_mismatch":
        # G10: the V1 oracle sampled the realized object and found
        # inside(realized, p) != eval(T, p); the row is not constructed.
        print(
            "ORACLE MISMATCH: the V1 oracle disagrees with the tree on "
            f"{derived['oracle']['mismatches']} sample(s):",
            flush=True,
        )
        print(json.dumps(derived["oracle"], indent=2), flush=True)
    elif verdict == "not_built":
        print(
            "NOT_BUILT VERDICT: the result mesh equals an operand mesh "
            "(uncut skin shipped):",
            flush=True,
        )
        print(json.dumps(derived["not_built_check"], indent=2), flush=True)
    elif verdict == "facts_mismatch":
        print(f"FACTS MISMATCH vs reference: {json.dumps(facts_detail, indent=2)}", flush=True)

    results = {
        "schema": SCHEMA,
        "id": result_id,
        "contract": [result_id],
        "class": "measurement",
        "date": time.strftime("%Y-%m-%d"),
        "head": head,
        "row": row_id,
        "row_config": {k: row.get(k) for k in ("tree", "module", "entry", "args", "reference")},
        "method": (
            "census_row_driver (2B recipe): release build -p truck123d --locked via the "
            "cargoq shim, cdylib staged as truck123d.pyd on PYTHONPATH (sha256 + HEAD "
            "recorded; import assertion logged), SERIAL door runs from corpus/ttc with "
            "LOOK_TRACE=1, ONE fresh python per run, the row run TWICE, the full run "
            "records bit-identical minus timing-shaped fields (refused runs included, "
            "G11) enforced by the driver. "
            + ("LOOK_REALIZE=1 (the realize pipeline, R9-marshal). "
               if realize else "")
            + "Door, corpus/ttc and vendor/truck unmodified. The driver reports; the "
            "packet worker adjudicates."
        ),
        "build": build,
        "staged_pyd": str(pyd),
        "pyd_sha256": pyd_sha256,
        "pyd_staging": pyd_staging,
        "pyd_module_file": first.get("pyd_module_file"),
        "verdict": verdict,
        "dry_trace": dry_trace,
        "op_trace_counts": op_trace_counts,
        "not_built_check": derived["not_built_check"],
        "ledger_notes": derived["ledger_notes"],
        "op_trace": derived["op_trace"],
        "refusal_property": derived["refusal_property"],
        "refusal_where": derived["refusal_where"],
        "facts_verdict": facts_verdict,
        "facts_detail": facts_detail,
        "wall_s": first["wall_s"],
        "counters": first["counters"],
        # RZ-32: the realize block (the R9-marshal view). G10/G11/G12.
        "realize": realize_block(first, runs, derived["determinism"]),
        "runs": runs,
    }
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(results, fh, indent=2)
    # Archive the FULL stderr per run: the [trace] stage lines are the
    # per-pair evidence; the 1200-char tails are not enough for M0-class
    # analysis.
    for run in runs:
        run["stderr_path"] = str(stage_dir / f"stderr_{row_id.replace('/', '__')}_{run['tag']}.txt")
        with open(run["stderr_path"], "w", encoding="utf-8") as fh:
            fh.write(run.get("stderr_full") or "")
    print(f"wrote {out_path} (verdict={verdict})", flush=True)

    if blindness_failure:
        # BC-SHIM-2A: an empty dry trace is a harness failure, not a survey.
        return 5

    return {
        "constructed": 0,
        "constructed_with_notes": 0,
        # BO-010: an unverifiable row is not a green run and not a refusal; it
        # gets a distinct exit so the orchestrator can see the honesty fix.
        "unverified": 8,
        "refused": 2,
        "nondeterministic": 3,
        "facts_mismatch": 4,
        "harness_error": 5,
        "ceiling": 6,
        "not_built": 7,
        # G10: constructed rows that fail the V1 oracle get their own exit.
        "oracle_mismatch": 9,
    }[verdict]


if __name__ == "__main__":
    if "--selftest-refusal-propagation" in sys.argv:
        sys.exit(run_refusal_propagation_selftest())
    sys.exit(main())
