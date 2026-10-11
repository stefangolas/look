"""Census row driver: the 2B recipe parameterized over MANIFEST rows.

MEASUREMENT HARNESS ONLY. One command runs one corpus row through the landed
census path exactly as the CW1/W2/W3 measurement packets specify: release
build ``-p truck123d --locked`` (through the cargoq shim on PATH), the cdylib
staged as ``truck123d.pyd`` (sha256 + HEAD recorded), serial door runs from
``corpus/ttc`` with ``LOOK_TRACE=1``, ONE fresh python per run, the row run
TWICE, and the two-run determinism bar enforced HERE (counters bit-identical
excluding wall-clock keys) rather than in worker memory.

This script never retries a refusal, never widens a cap, and never edits a
MANIFEST row. It reports; the packet worker adjudicates.

Usage::

    python loop/scripts/census_row_driver.py --row f1/monocoque \
        --out loop/results/LP-CW1-F1-MONOCOQUE.json \
        [--id LP-CW1-F1-MONOCOQUE] [--ceiling 600] [--runs 2] [--skip-build]

Exit codes:
    0  constructed (ok=true, no typed refusal) and deterministic
    2  typed refusal or non-ok door record (payload printed + recorded)
    3  determinism bar failed (counters differ across runs)
    4  facts vs reference mismatch beyond the recorded tolerances
    5  harness error (build failed, row missing, door unparsable)

House rules encoded: door runs are SERIAL (never concurrent); cargo is
invoked as ``cargo`` from PATH so the cargoq shim owns every spike; the
staging dir is per-row; the door, corpus/ttc and vendor/truck are untouched.
"""

from __future__ import annotations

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


def door_env(ceiling, stage_dir, stackdump, extra_env=None):
    env = dict(os.environ)
    env["PYTHONIOENCODING"] = "utf-8"
    env["LOOK_TRACE"] = "1"
    env["LOOK_DOOR_TIMEOUT"] = str(ceiling)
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


def probe_row(row, row_id, ceiling, stage_dir, tag, dry_trace=False):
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
    env = door_env(ceiling, stage_dir, stackdump, extra_env=extra_env)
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
    """BC-SHIM-2 Part A: the C4 verdict vocabulary, in contract order.

    ``ceiling`` / ``nondeterministic`` / ``facts_mismatch`` keep their landed
    semantics; ``refused`` gains ``refusal_property`` / ``refusal_where``;
    ``not_built``, ``constructed_with_notes`` and ``unverified`` are new.
    ``unverified`` is the honest verdict when the operand hashes are absent, so
    the census can no longer fail open into ``constructed``. Verdicts are
    exactly: constructed, constructed_with_notes, not_built, unverified,
    refused, ceiling, nondeterministic, facts_mismatch (snake_case JSON
    contract)."""
    derived = {
        "not_built_check": None,
        "ledger_notes": None,
        "op_trace": first.get("op_trace"),
        "refusal_property": None,
        "refusal_where": None,
    }
    if first.get("door_ok") is None and first.get("hit_ceiling"):
        derived["verdict"] = "ceiling"
    elif first.get("door_ok") is not True:
        refusal = first.get("door_refusal_payload") or {}
        derived["refusal_property"] = (
            refusal.get("payload") if refusal.get("payload") is not None
            else refusal.get("verb") or refusal.get("carrier")
        )
        derived["refusal_where"] = refusal.get("client_site")
        derived["verdict"] = "refused"
    elif any(stable_counters(first) != stable_counters(r) for r in others):
        derived["verdict"] = "nondeterministic"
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
            row, row_id, ceiling, stage_dir, f"run{index}", dry_trace=dry_trace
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
        print("DETERMINISM BAR FAILED: counters differ across runs:", flush=True)
        for r in others:
            delta = {
                k: [stable_counters(first).get(k), stable_counters(r).get(k)]
                for k in sorted(set(stable_counters(first)) | set(stable_counters(r)))
                if stable_counters(first).get(k) != stable_counters(r).get(k)
            }
            print(json.dumps(delta, indent=2), flush=True)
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
            "LOOK_TRACE=1, ONE fresh python per run, the row run TWICE, counters "
            "bit-identical excluding wall-clock and notes keys enforced by the driver. "
            "Door, corpus/ttc and vendor/truck unmodified. The driver reports; the packet "
            "worker adjudicates."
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
    }[verdict]


if __name__ == "__main__":
    sys.exit(main())
