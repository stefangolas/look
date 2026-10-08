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


def door_env(ceiling, stage_dir, stackdump):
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
    env["PYTHONPATH"] = os.pathsep.join(
        [str(stage_dir)] + ([env["PYTHONPATH"]] if env.get("PYTHONPATH") else [])
    )
    env["PATH"] = os.pathsep.join([str(stage_dir), env.get("PATH", "")])
    return env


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


def probe_row(row, row_id, ceiling, stage_dir, tag):
    stl = stage_dir / (row_id.replace("/", "__") + "_" + tag + ".stl")
    stackdump = stage_dir / f"stack_{row_id.replace('/', '__')}_{tag}.txt"
    cmd = [
        sys.executable, str(DOOR), "--engine", "truck",
        row["tree"], row["module"], row["entry"],
        json.dumps(row.get("args", [])), str(stl),
    ]
    env = door_env(ceiling, stage_dir, stackdump)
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
        "stackdump_path": str(stackdump) if stackdump.is_file() else None,
        "stackdump_tail": stack_text,
        "stderr_tail": (stderr or "")[-1200:],
        "stderr_full": stderr,
    }


def stable_counters(record):
    return {
        k: v for k, v in (record.get("counters") or {}).items()
        if k not in WALL_CLOCK_KEYS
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


def main() -> int:
    row_id = arg_value("--row", None)
    if not row_id:
        raise SystemExit("--row <manifest row id> is required")
    out_path = Path(arg_value("--out", str(REPO / "loop" / "results" / "CENSUS-ROW.json")))
    result_id = arg_value("--id", out_path.stem)
    ceiling = float(arg_value("--ceiling", "600"))
    runs_n = int(arg_value("--runs", "2"))
    skip_build = "--skip-build" in sys.argv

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

    runs = []
    for index in range(1, runs_n + 1):
        print(f"door run {index}/{runs_n}: {row_id} ({int(ceiling)} s cap) ...", flush=True)
        record = probe_row(row, row_id, ceiling, stage_dir, f"run{index}")
        runs.append(record)
        print(
            f"  run {index}: rc={record['returncode']} wall={record['wall_s']}s "
            f"ok={record['door_ok']} refusal={record['door_refusal_code']} "
            f"ceiling_hit={record['hit_ceiling']}",
            flush=True,
        )

    first = runs[0]
    others = runs[1:]

    # Ceiling kill (owner directive 2026-09-14: a ceiling hit is a CEILING
    # verdict booking a faster solver, never a silent retry): the run died
    # at the cap with no door record. The stackdump is the evidence.
    if first["door_ok"] is None and first["hit_ceiling"]:
        print("CEILING VERDICT: the run hit the timeout cap with no door record.", flush=True)
        for r in runs:
            print(
                f"  run {r['tag']}: wall={r['wall_s']}s stackdump={r['stackdump_path']}",
                flush=True,
            )
            if r["stackdump_tail"]:
                print(r["stackdump_tail"], flush=True)
        verdict = "ceiling"

    # Typed refusal / non-ok door record: report and STOP (exit 2). No retry.
    elif first["door_ok"] is not True:
        print("TYPED REFUSAL / non-ok door record; full payload:", flush=True)
        print(json.dumps({
            "row": row_id,
            "refusal_code": first["door_refusal_code"],
            "payload": first["door_refusal_payload"],
            "counters": first["counters"],
            "stderr_tail": first["stderr_tail"],
        }, indent=2), flush=True)
        verdict = "refused"

    # Determinism bar: enforced HERE, hard.
    elif any(stable_counters(first) != stable_counters(r) for r in others):
        print("DETERMINISM BAR FAILED: counters differ across runs:", flush=True)
        for r in others:
            delta = {
                k: [stable_counters(first).get(k), stable_counters(r).get(k)]
                for k in sorted(set(stable_counters(first)) | set(stable_counters(r)))
                if stable_counters(first).get(k) != stable_counters(r).get(k)
            }
            print(json.dumps(delta, indent=2), flush=True)
        verdict = "nondeterministic"

    else:
        verdict = "constructed"

    # Facts vs reference (recorded under the row's own tolerances).
    reference = None
    if row.get("reference"):
        ref_path = CORPUS / "reference" / row["reference"]
        if ref_path.is_file():
            reference = json.loads(ref_path.read_text(encoding="utf-8"))
    facts_verdict, facts_detail = check_facts(first.get("facts"), reference or {})
    if verdict == "constructed" and facts_verdict == "mismatch":
        print(f"FACTS MISMATCH vs reference: {json.dumps(facts_detail, indent=2)}", flush=True)
        verdict = "facts_mismatch"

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
            "cargoq shim, cdylib staged as truck123d.pyd (sha256 + HEAD recorded), SERIAL "
            "door runs from corpus/ttc with LOOK_TRACE=1, ONE fresh python per run, the "
            "row run TWICE, counters bit-identical excluding wall-clock keys enforced by "
            "the driver. Door, corpus/ttc and vendor/truck unmodified. The driver reports; "
            "the packet worker adjudicates."
        ),
        "build": build,
        "staged_pyd": str(pyd),
        "pyd_sha256": pyd_sha256,
        "verdict": verdict,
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

    return {
        "constructed": 0,
        "refused": 2,
        "nondeterministic": 3,
        "facts_mismatch": 4,
        "harness_error": 5,
        "ceiling": 6,
    }[verdict]


if __name__ == "__main__":
    sys.exit(main())
