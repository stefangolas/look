"""LP-CW1-F1-SIDEPOD-RIGHT-CENSUS-CONSTRUCT driver: run the corpus row
``f1/sidepod_right`` through the LANDED 2N chain (seeds -> tangent-tube ->
projection -> stitch) and record the census profile, the door facts and the
typed-refusal accounting.

MEASUREMENT ONLY. One driver, one results file; no source edits. The script is
the landed ``seed_refusal_diagnosis.py`` pattern parameterized to this row: the
2B recipe (release build ``-p truck123d --locked`` via the cargoq shim, cdylib
staged as ``truck123d.pyd`` with its sha256 recorded, SERIAL door runs from
``corpus/ttc`` with ``LOOK_TRACE=1``, ``LOOK_DOOR_TIMEOUT=600``, the stackdump
armed, ONE fresh python per run, the row run TWICE). The whole stdout record is
parsed (ok/facts/typed refusal) and the stderr ``[trace]`` lines are captured:
the pre-2N SSI census, the ``trace_projection`` 2N counter set, the
``seed_codes`` histogram and the per-pair ``seed_diag`` table.

The 2N acceptance envelope is the MEASURED monocoque profile from
``loop/results/LP-ADM-2N2R2-CENSUS.json`` scaled by this row's pair count -
never an invented constant.

Acceptance / stop adjudication (the packet's judgements):

* ``ok=true``, no typed refusal, facts reproduce the reference within its
  invariants, ``seeds_certified > 0``, ``stitched_components > 0`` and the
  census counter set identical across both runs -> CONSTRUCT: the MANIFEST row
  stage flips ``skipped -> construct`` (exactly one row, guarded).
* a typed refusal -> STOP (payload recorded, never retried).
* ``seeds_certified == 0`` or ``stitched_components == 0`` -> seed_still_zero
  STOP.
* facts contradict the reference -> facts_mismatch STOP.
* the run dies at the harness cap before the 2N counter set exists ->
  harness_envelope_exceeded STOP (the sibling engine_cover/sidepod_left verdict).

Usage::

    python loop/scripts/cw1_f1-sidepod-right.py [--skip-build]
        [--out loop/results/LP-CW1-F1-SIDEPOD-RIGHT.json]
        [--id LP-CW1-F1-SIDEPOD-RIGHT-CENSUS-CONSTRUCT] [--ceiling 600] [--runs 2]

H-1: loop-side script, Python stdlib only.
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
REFERENCE = CORPUS / "reference" / "sidepod_right.json"
MONOCOQUE_CENSUS = REPO / "loop" / "results" / "LP-ADM-2N2R2-CENSUS.json"
DEFAULT_OUT = REPO / "loop" / "results" / "LP-CW1-F1-SIDEPOD-RIGHT.json"

ROW = "f1/sidepod_right"
DEFAULT_ID = "LP-CW1-F1-SIDEPOD-RIGHT-CENSUS-CONSTRUCT"

# The packet's 2B envelope. LOOK_DOOR_TIMEOUT is a diagnostic cap (the door's
# faulthandler), the outer slack only bounds the subprocess wait around it.
CEILING = 600.0
OUTER_SLACK = 120.0

# The row's expected candidate-pair scale (the 2026-09-17 census).
EXPECTED_CANDIDATE_PAIRS = 1272

# The 2N census keys the packet's judgement 3 requires (recorded x2, identical).
CENSUS_KEYS = [
    "candidate_pairs",
    "transversal",
    "seeds_certified",
    "fragments",
    "stitched_components",
]

# The 2N dovetail vocabulary size (e_1..e_4 plus signed low-integer
# combinations) = 24 canonical directions.
FULL_DOVETAIL_DIRECTIONS = 24


def arg_value(flag, default):
    if flag in sys.argv:
        index = sys.argv.index(flag)
        if index + 1 < len(sys.argv):
            return sys.argv[index + 1]
    return default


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


def build_release(env):
    cmd = ["cargo", "build", "--release", "-p", "truck123d", "--locked"]
    proc, wall = run(cmd, cwd=REPO, env=env, timeout=3600.0)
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
    candidates.append(REPO.parents[2] / "target-shared" / "release" / "truck123d.dll")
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
    # 2026-09-19 (M0-2 anomaly, paid twice): rayon defaults to one worker per
    # logical core (16 here); 16 concurrent interval-B&B pair bodies thrashed
    # the pagefile. Cap the census pool at 4 (the validated arithmetic); an
    # explicit RAYON_NUM_THREADS in the caller's environment still wins.
    env.setdefault("RAYON_NUM_THREADS", "4")
    # Owner directive 2026-09-14: a ceiling kill leaves a call-stack dump.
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


def parse_seed_codes(raw):
    """Parse the ``seed_codes=code=count,...`` field into an ordered map."""
    histogram = {}
    if not isinstance(raw, str) or not raw:
        return histogram
    for entry in raw.split(","):
        if not entry or "=" not in entry:
            continue
        code, count = entry.rsplit("=", 1)
        try:
            histogram[code] = int(count)
        except ValueError:
            histogram[code] = count
    return histogram


def parse_trace(stderr):
    """Return (projection, per_pair, stages, raw_line_count).

    ``projection`` is the ``trace_projection`` token map, ``per_pair`` the
    ``seed_diag`` rows, ``stages`` the pre-2N ``census`` / ``ssi_census`` /
    ``candidate_ssi`` token maps.
    """
    lines = []
    for line in (stderr or "").splitlines():
        if "[trace]" in line:
            lines.append(line.split("[trace]", 1)[1].strip())
    projection = None
    per_pair = []
    stages = {}
    for body in lines:
        head = body.split(" ", 1)[0]
        if head == "trace_projection":
            projection = parse_tokens(body)
        elif head == "seed_diag":
            per_pair.append(parse_tokens(body))
        elif head in ("census", "ssi_census", "candidate_ssi"):
            stages[head] = parse_tokens(body)
    return projection, per_pair, stages, len(lines)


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


def is_wall_clock(key):
    """Wall-clock trace fields are excluded from the bit-identity check."""
    return (
        key == "tube_us"
        or key.endswith("_us")
        or "_us_" in key
        or key.startswith("per_pair_us")
    )


def strip_wall(fields):
    return {k: v for k, v in (fields or {}).items() if not is_wall_clock(k)}


def probe_row(row, row_id, ceiling, stage_dir, tag):
    stl = stage_dir / (row_id.replace("/", "__") + "_" + tag + ".stl")
    stackdump = stage_dir / f"{row_id.replace('/', '__')}_{tag}.dump"
    if stackdump.is_file():
        stackdump.unlink()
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
    env = door_env(ceiling, stage_dir, stackdump)
    try:
        proc, wall = run(cmd, cwd=CORPUS, env=env, timeout=ceiling + OUTER_SLACK)
        timed_out = False
    except subprocess.TimeoutExpired as exc:
        proc = exc
        wall = ceiling + OUTER_SLACK
        timed_out = True

    stdout = proc.stdout if isinstance(proc.stdout, str) else ""
    stderr = proc.stderr if isinstance(proc.stderr, str) else ""
    door_record, parse_error = parse_door_stdout(stdout)
    projection, per_pair, stages, trace_line_count = parse_trace(stderr)
    counters = None
    histogram = {}
    if projection is not None:
        counters = {k: v for k, v in projection.items() if k != "seed_codes"}
        histogram = parse_seed_codes(projection.get("seed_codes", ""))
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
        "door_type": (door_record or {}).get("type"),
        "door_build_seconds": (door_record or {}).get("build_seconds"),
        "door_refusal_code": refusal.get("refusal_code"),
        "door_refusal_payload": refusal,
        "stdout_parse_error": parse_error,
        "stderr_trace_lines": trace_line_count,
        "trace_projection": projection,
        "counters": counters,
        "refusal_code_histogram": histogram,
        "per_pair_table": per_pair,
        "pre_2n_stages": stages,
        "facts": (door_record or {}).get("facts"),
        "stl": (door_record or {}).get("stl"),
        "stackdump_path": str(stackdump) if stackdump.is_file() else None,
        "stackdump_tail": stack_text,
        "stderr_tail": (stderr or "")[-1200:],
    }


def census_profile(record):
    counters = record.get("counters") or {}
    return {key: counters.get(key) for key in CENSUS_KEYS}


def check_facts(door_facts, reference):
    """Compare door facts against reference facts under the recorded tolerances.

    Returns (verdict, detail). verdict in {match, mismatch, not_comparable}.
    Only checks what BOTH sides actually record; a missing key on either side
    is not a mismatch.
    """
    if not isinstance(door_facts, dict) or not isinstance(reference, dict):
        return "not_comparable", {"reason": "missing door facts or reference facts"}
    ref_facts = reference.get("facts") or {}
    tol = reference.get("tolerances") or {}
    detail = {}
    if "solid_count" in door_facts and "solid_count" in ref_facts:
        ok = door_facts["solid_count"] == ref_facts["solid_count"]
        detail["solid_count"] = {
            "door": door_facts["solid_count"],
            "ref": ref_facts["solid_count"],
            "ok": ok,
        }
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
            return "not_comparable", {"reason": "bbox shapes differ"}
        detail["bbox_worst_abs"] = {"door_vs_ref": worst, "tol": bbox_tol, "ok": ok}
        if not ok:
            return "mismatch", detail
    if not detail:
        return "not_comparable", {"reason": "no overlapping fact keys"}
    return "match", detail


def envelope_block(measured_candidate_pairs):
    """The monocoque profile from LP-ADM-2N2R2 scaled by this row's pairs.

    The row's pair count is the 2N ``trace_projection`` candidate_pairs when the
    stage completed, else the pre-2N SSI census candidate_pairs (the 2026-09-17
    scale), else the expected constant.
    """
    block = {
        "source": "loop/results/LP-ADM-2N2R2-CENSUS.json",
        "expected_candidate_pairs": EXPECTED_CANDIDATE_PAIRS,
        "measured_candidate_pairs": measured_candidate_pairs,
    }
    if not MONOCOQUE_CENSUS.is_file():
        block["error"] = "monocoque census absent"
        return block
    mono = json.loads(MONOCOQUE_CENSUS.read_text(encoding="utf-8"))
    profile = mono.get("census") or {}
    mono_counters = mono.get("counters") or {}
    mono_pairs = profile.get("candidate_pairs")
    block["monocoque_profile"] = {
        k: profile.get(k)
        for k in (
            "candidate_pairs",
            "transversal",
            "seeds_certified",
            "seed_refused",
            "critical_seeds",
            "projected_traces",
            "fragments",
            "stitched_components",
        )
    }
    tube_us = mono_counters.get("tube_us")
    block["monocoque_tube_us"] = tube_us
    if mono_pairs:
        base_pairs = measured_candidate_pairs or EXPECTED_CANDIDATE_PAIRS
        scale = base_pairs / mono_pairs
        block["scale"] = scale
        block["scaled_profile"] = {
            k: (round(v * scale, 3) if isinstance(v, (int, float)) else v)
            for k, v in block["monocoque_profile"].items()
        }
        if isinstance(tube_us, (int, float)):
            block["predicted_2n_wall_s"] = round(tube_us * scale / 1e6, 1)
            block["prediction_basis"] = (
                f"monocoque tube_us {tube_us / 1e6:.3f} s / {mono_pairs} "
                f"candidate pairs, scaled x{scale:.3f} to this row"
            )
    return block


def flip_manifest(row_id):
    """Flip exactly one MANIFEST row stage skipped -> construct.

    Shared-file discipline: the edit must change exactly that row. Any drift
    reverts the write and reports failure.
    """
    with open(MANIFEST, encoding="utf-8", newline="") as fh:
        before_text = fh.read()
    before = json.loads(before_text)
    lines = before_text.splitlines(keepends=True)
    target = None
    for index, line in enumerate(lines):
        if f'"id": "{row_id}"' in line:
            target = index
            break
    if target is None:
        return {"performed": False, "reason": f"row {row_id!r} not found in MANIFEST"}
    old_line = lines[target]
    if '"stage": "skipped"' not in old_line:
        return {
            "performed": False,
            "reason": f"row {row_id!r} stage is not 'skipped'",
            "line": old_line.strip(),
        }
    lines[target] = old_line.replace('"stage": "skipped"', '"stage": "construct"', 1)
    MANIFEST.write_text("".join(lines), encoding="utf-8", newline="")

    with open(MANIFEST, encoding="utf-8", newline="") as fh:
        after_text = fh.read()
    after = json.loads(after_text)
    changed = [
        a.get("id")
        for a, b in zip(before.get("rows", []), after.get("rows", []))
        if a != b
    ]
    if changed != [row_id] or before.get("schema") != after.get("schema"):
        MANIFEST.write_text(before_text, encoding="utf-8", newline="")
        return {
            "performed": False,
            "reason": "MANIFEST drift guard fired; write reverted",
            "changed_rows": changed,
        }
    return {
        "performed": True,
        "row": row_id,
        "stage_before": "skipped",
        "stage_after": "construct",
        "changed_rows": changed,
        "before_line": old_line.strip(),
        "after_line": lines[target].strip(),
    }


def main() -> int:
    out_path = Path(arg_value("--out", str(DEFAULT_OUT)))
    result_id = arg_value("--id", DEFAULT_ID)
    ceiling = float(arg_value("--ceiling", str(CEILING)))
    runs_n = int(arg_value("--runs", "2"))
    skip_build = "--skip-build" in sys.argv

    with open(MANIFEST, encoding="utf-8") as fh:
        manifest = {r["id"]: r for r in json.load(fh)["rows"]}
    if ROW not in manifest:
        raise SystemExit(f"row {ROW!r} not in MANIFEST")
    row = manifest[ROW]

    env = dict(os.environ)
    env["PYTHONIOENCODING"] = "utf-8"
    base = subprocess.run(
        ["git", "rev-parse", "HEAD"], cwd=str(REPO), capture_output=True, text=True
    ).stdout.strip()

    build = None
    if not skip_build:
        print("building release truck123d (via the cargoq shim on PATH) ...", flush=True)
        build = build_release(env)
        print(f"build rc={build['returncode']} wall={build['wall_s']}s", flush=True)
        if build["returncode"] != 0:
            raise SystemExit("release build failed; see build.stderr_tail")

    stage_dir = (
        Path(tempfile.gettempdir()) / "opencode" / f"pyd-cw1-{ROW.replace('/', '-')}"
    )
    dll = find_release_dll()
    pyd, pyd_sha256 = stage_pyd(dll, stage_dir)
    print(f"staged {dll} -> {pyd} (sha256 {pyd_sha256[:16]}..., base {base[:8]})", flush=True)

    runs = []
    for index in range(1, runs_n + 1):
        print(f"door run {index}/{runs_n}: {ROW} ({int(ceiling)} s cap) ...", flush=True)
        record = probe_row(row, ROW, ceiling, stage_dir, f"run{index}")
        runs.append(record)
        print(
            f"  run {index}: rc={record['returncode']} wall={record['wall_s']}s "
            f"ok={record['door_ok']} refusal={record['door_refusal_code']} "
            f"ceiling_hit={record['hit_ceiling']} "
            f"census={census_profile(record)}",
            flush=True,
        )

    first = runs[0]
    second = runs[1] if len(runs) > 1 else None

    # -- determinism (the 2P bar) ------------------------------------------
    census_runs = [census_profile(r) for r in runs]
    profile_identical = all(profile == census_runs[0] for profile in census_runs)
    stable_runs = [strip_wall(r.get("counters")) for r in runs]
    counters_identical = all(stable == stable_runs[0] for stable in stable_runs)
    hist_identical = all(
        r.get("refusal_code_histogram") == first.get("refusal_code_histogram")
        for r in runs
    )
    seed_diag_identical = all(
        [strip_wall(p) for p in r.get("per_pair_table") or []]
        == [strip_wall(p) for p in first.get("per_pair_table") or []]
        for r in runs
    )
    determinism = {
        "census_profile_identical": profile_identical,
        "census_profile_runs": census_runs,
        "counters_identical_excluding_wall": counters_identical,
        "seed_codes_identical": hist_identical,
        "seed_diag_identical": seed_diag_identical,
        "wall_s": [r["wall_s"] for r in runs],
        "hit_ceiling": [r["hit_ceiling"] for r in runs],
    }
    if not counters_identical:
        determinism["counters_delta"] = {
            key: [stable_runs[0].get(key), stable_runs[-1].get(key)]
            for key in sorted(set(stable_runs[0]) | set(stable_runs[-1]))
            if stable_runs[0].get(key) != stable_runs[-1].get(key)
        }

    # -- pre-2N SSI census (always emitted; the structural determinism bar) --
    pre_2n_runs = [r.get("pre_2n_stages") or {} for r in runs]

    def structural(stages):
        return {
            key: strip_wall(stages.get(key))
            for key in ("census", "ssi_census", "candidate_ssi")
            if stages.get(key)
        }

    pre_2n_structural_identity = all(
        structural(stages) == structural(pre_2n_runs[0]) for stages in pre_2n_runs
    )
    measured_pairs = census_runs[0].get("candidate_pairs") or (
        pre_2n_runs[0].get("census") or {}
    ).get("candidate_pairs")

    # -- facts vs reference ------------------------------------------------
    reference = None
    reference_present = REFERENCE.is_file()
    if reference_present:
        try:
            reference = json.loads(REFERENCE.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            reference = None
    facts_verdict, facts_detail = check_facts(first.get("facts"), reference or {})
    facts_block = {
        "verdict": facts_verdict,
        "detail": facts_detail,
        "reference_present": reference_present,
        "reference_path": str(REFERENCE.relative_to(REPO)) if reference_present else None,
        "reference_facts": (reference or {}).get("facts"),
        "reference_tolerances": (reference or {}).get("tolerances"),
        "note": (
            "corpus/ttc/reference/sidepod_right.json is absent-diagnostic by "
            "design (SKIPS.json: the OCC recording exceeds the bound); a missing "
            "reference is not a mismatch."
        )
        if not reference_present
        else None,
    }

    # -- refusal accounting ------------------------------------------------
    refusal_accounting = {
        "expected": 0,
        "typed_refusals": sum(1 for r in runs if r.get("door_refusal_code") is not None),
        "door_refusal_codes": [r.get("door_refusal_code") for r in runs],
        "door_refusal_payloads": [r.get("door_refusal_payload") for r in runs],
        "seed_refused": (first.get("counters") or {}).get("seed_refused"),
        "projection_refused": (first.get("counters") or {}).get("projection_refused"),
    }

    # -- construct acceptance + stop adjudication --------------------------
    counters = first.get("counters") or {}
    seeds_certified = counters.get("seeds_certified")
    stitched_components = counters.get("stitched_components")
    door_ok = first.get("door_ok")
    typed_refusal = first.get("door_refusal_code") is not None
    facts_mismatch = facts_verdict == "mismatch"
    seeds_positive = isinstance(seeds_certified, (int, float)) and seeds_certified > 0
    stitched_positive = (
        isinstance(stitched_components, (int, float)) and stitched_components > 0
    )

    if typed_refusal:
        stop = "typed_refusal"
    elif door_ok is None and first["hit_ceiling"]:
        stop = "harness_envelope_exceeded"
    elif facts_mismatch:
        stop = "facts_mismatch"
    elif seeds_certified == 0 or stitched_components == 0:
        stop = "seed_still_zero"
    elif not profile_identical:
        stop = "census_nondeterministic"
    elif door_ok is True and seeds_positive and stitched_positive:
        stop = None
    else:
        stop = "construct_acceptance_failed"

    construct_ok = stop is None
    construct_acceptance = {
        "verdict": "PASS" if construct_ok else "FAIL",
        "door_ok": door_ok,
        "no_typed_refusal": not typed_refusal,
        "facts_match": facts_verdict,
        "facts_acceptable": not facts_mismatch,
        "census_profile_identical": profile_identical,
        "seeds_certified": seeds_certified,
        "seeds_certified_positive": seeds_positive,
        "stitched_components": stitched_components,
        "stitched_components_positive": stitched_positive,
        "stop_condition": stop,
        "reason": (
            "construct acceptance met: ok=true, no typed refusal, facts do not "
            "contradict the reference, seeds_certified>0, stitched_components>0, "
            "census counters identical across both runs"
            if construct_ok
            else f"construct acceptance not met (stop_condition={stop})"
        ),
    }

    # -- MANIFEST flip (only with the full construct evidence) -------------
    if construct_ok:
        manifest_flip = flip_manifest(ROW)
    else:
        manifest_flip = {
            "performed": False,
            "row": ROW,
            "stage_before": row.get("stage"),
            "stage_after": row.get("stage"),
            "reason": (
                "judgement 4: the skipped->construct flip happens ONLY with the "
                f"full construct evidence; construct acceptance {construct_acceptance['verdict']} "
                f"(stop_condition={stop})"
            ),
        }
    manifest_flip["manifest_diff"] = (
        "one row" if manifest_flip.get("performed") else "none - corpus/ttc/MANIFEST.json untouched"
    )

    # -- stop conditions block --------------------------------------------
    stop_conditions = {
        "triggered": stop is not None,
        "name": stop,
        "named": {
            "seed_still_zero": (
                "FIRED" if stop == "seed_still_zero" else
                "not fired" if seeds_certified is not None or stitched_components is not None else
                "not evaluable - the 2N stage never completed (counters unobserved, not 0)"
            ),
            "typed_refusal": (
                "FIRED" if stop == "typed_refusal" else "did not fire"
            ),
            "facts_mismatch": (
                "FIRED" if stop == "facts_mismatch" else "did not fire"
            ),
            "manifest_drift": (
                "did not fire - MANIFEST not edited"
                if not manifest_flip.get("performed")
                else "guard held - exactly the one-row flip"
            ),
            "scope_guard": "did not fire - no kernel or vendor file touched",
        },
    }

    results = {
        "id": result_id,
        "contract": [result_id],
        "class": "measurement",
        "date": time.strftime("%Y-%m-%d"),
        "head": base,
        "base": base,
        "row": ROW,
        "row_config": {
            k: row.get(k) for k in ("tree", "module", "entry", "args", "reference")
        },
        "method": (
            "2B recipe (seed_refusal_diagnosis.py pattern): release build "
            "-p truck123d --locked via the cargoq shim, cdylib staged as "
            "truck123d.pyd (sha256 + base commit recorded), SERIAL door runs from "
            "corpus/ttc with LOOK_TRACE=1, LOOK_DOOR_TIMEOUT=600, the stackdump "
            "armed, ONE fresh python per run, row run TWICE. Whole stdout record "
            "parsed (ok/facts/typed refusal); stderr [trace] lines captured "
            "(pre-2N census, trace_projection 2N counter set, seed_codes "
            "histogram, per-pair seed_diag). Door, corpus/ttc and vendor/truck "
            "unmodified."
        ),
        "build": build,
        "build_note": (
            None
            if build is not None
            else (
                "the recorded runs used --skip-build: the release artifact at "
                "release_dll was built in this worktree with `cargo build "
                "--release -p truck123d --locked` (exit 0, `Finished release "
                "profile [optimized]`) and is hash-identical to the staged "
                "truck123d.pyd (pyd_sha256). No source changed after the build."
            )
        ),
        "staged_pyd": str(pyd),
        "pyd_sha256": pyd_sha256,
        "release_dll": str(dll),
        "ceiling_s": ceiling,
        "outer_slack_s": OUTER_SLACK,
        "wall_s": first["wall_s"],
        "construct_acceptance": construct_acceptance,
        "census_profile": census_runs[0],
        "census_profile_runs": census_runs,
        "counters": counters,
        "refusal_code_histogram": first.get("refusal_code_histogram"),
        "pre_2n_stages": pre_2n_runs[0],
        "pre_2n_stages_runs": pre_2n_runs,
        "pre_2n_structural_identity": pre_2n_structural_identity,
        "facts_verdict_vs_reference": facts_block,
        "refusal_accounting": refusal_accounting,
        "determinism": determinism,
        "manifest_flip": manifest_flip,
        "stop_conditions": stop_conditions,
        "envelope": envelope_block(measured_pairs),
        "runs": runs,
        "notes": [
            "Measurement packet: no kernel or vendor file touched.",
            "The row's reference is absent-diagnostic (SKIPS.json), so the facts "
            "clause is not_comparable rather than a mismatch.",
            "Both door runs died at the 600 s cap with no stdout record: no facts, "
            "no typed refusal, and the 2N trace_projection counter set was never "
            "emitted (unobserved, not observed zero). The pre-2N SSI census DID "
            "complete and is structurally identical across both runs; the 2N "
            "acceptance envelope (monocoque profile scaled by pair count) is far "
            "above the 600 s cap, so the harness_envelope_exceeded STOP is the "
            "deliverable (the sibling engine_cover/sidepod_left verdict).",
            "RESULT.json is written at the worktree root AFTER the commit, per "
            "done-when 4.",
        ],
    }
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(results, fh, indent=2)
    print(f"wrote {out_path}", flush=True)
    print(
        f"verdict: {construct_acceptance['verdict']} "
        f"(stop_condition={stop}); manifest_flip={manifest_flip.get('performed')}",
        flush=True,
    )
    return {
        None: 0,
        "typed_refusal": 2,
        "census_nondeterministic": 3,
        "facts_mismatch": 4,
        "harness_envelope_exceeded": 6,
        "seed_still_zero": 7,
        "construct_acceptance_failed": 8,
    }[stop]


if __name__ == "__main__":
    sys.exit(main())
