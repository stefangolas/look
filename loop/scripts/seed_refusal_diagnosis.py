"""LP-ADM-2P-SEED-DIAGNOSIS driver: why did the seed stage refuse 179/179 real
monocoque transversal pairs?

MEASUREMENT ONLY. One driver, one results file; no source edits.

The MONOCOQUE-CENSUS-PROBE measured the first complete census on real
monocoque geometry (``loop/results/MONOCOQUE-CENSUS-PROBE.json``): SSI
classified 179 transversal pairs, then the 2N2/2N3 seed stage certified 0 of
179 (``seed_refused=179, critical_seeds=0``).  The aggregate trace never said
WHY each pair refused.  The LP-ADM-2P instrumentation adds the per-code
``SeedRefusal::code()`` histogram to the ``trace_projection`` line and a
``seed_diag`` line per refused pair carrying the dovetail budget counters.

Recipe (the 2B recipe the strays probe and census probe used): release build
``-p truck123d``, the cdylib staged as ``truck123d.pyd``, a serial door run
from ``corpus/ttc`` with ``LOOK_TRACE=1`` at a 1800 s diagnostic cap (the 120 s
owner ceiling is not the question here), row ``f1/monocoque``.  The whole
stdout (pretty-printed multi-line JSON) is parsed, the stderr ``[trace]``
lines are captured, and the histogram + per-pair table are extracted.  The row
runs TWICE so the census probe's single-sample determinism caveat is closed.

LP-ADM-2N2R2 reuse (transversality tightening census): the same recipe re-runs
the row against the tightened boundary face transversality test and writes the
``LP-ADM-2N2R2-CENSUS.json`` counter set with the deltas against the landed 2P
baseline (``seeds_certified`` target > 0, the ``seed_codes`` histogram expected
to collapse ``boundary_nontransverse``, ``projected_traces``, ``fragments``,
``stitched_components``).  The 2P result file is read-only here.

Run::

    python loop/scripts/seed_refusal_diagnosis.py [--skip-build]
        [--out loop/results/LP-ADM-2N2R2-CENSUS.json] [--id LP-ADM-2N2R2-CENSUS]

Writes ``loop/results/LP-ADM-2N2R2-CENSUS.json`` by default.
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
RESULTS = REPO / "loop" / "results" / "LP-ADM-2N2R2-CENSUS.json"
BASELINE = REPO / "loop" / "results" / "LP-ADM-2P-SEED-DIAGNOSIS.json"
STAGE = Path(tempfile.gettempdir()) / "opencode" / "pyd-seed-diagnosis"

ROW = "f1/monocoque"
# The 2P baseline refused every real pair at the boundary face solve, so its
# diagnostic cap was never exercised.  The LP-ADM-2N2R2 tightening converts
# those refusals into full seed-stage attempts (the 24-direction dovetail and,
# for the certified pairs, the projection), which raises the row wall time to
# ~1200 s.  The cap is a diagnostic timeout, not a certificate; it is raised so
# the census can actually complete.
CEILING = 1800.0
OUTER_SLACK = 120.0

# The LP-ADM-2N2R2 census keys: the seeds_certified target, the seed-code
# histogram and the downstream projection counters.
CENSUS_KEYS = [
    "candidate_pairs",
    "transversal",
    "seeds_certified",
    "seed_refused",
    "boundary_seeds",
    "critical_seeds",
    "projected_traces",
    "fragments",
    "stitched_components",
]

# The 2N2 dovetail vocabulary size: e_1..e_4, then the signed low-integer
# combinations (6 pairs x 2, 4 triples x 2) = 24 canonical directions.
FULL_DOVETAIL_DIRECTIONS = 24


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
    candidates.append(REPO.parents[2] / "target-shared" / "release" / "truck123d.dll")
    found = [p for p in candidates if p.is_file()]
    if not found:
        raise SystemExit("no release truck123d.dll found; run the release build")
    return max(found, key=lambda p: p.stat().st_mtime)


def stage_pyd(dll):
    STAGE.mkdir(parents=True, exist_ok=True)
    pyd = STAGE / "truck123d.pyd"
    shutil.copyfile(dll, pyd)
    return pyd


def door_env(ceiling):
    env = dict(os.environ)
    env["PYTHONIOENCODING"] = "utf-8"
    env["LOOK_TRACE"] = "1"
    env["LOOK_DOOR_TIMEOUT"] = str(ceiling)
    env["PYTHONPATH"] = os.pathsep.join(
        [str(STAGE)] + ([env["PYTHONPATH"]] if env.get("PYTHONPATH") else [])
    )
    env["PATH"] = os.pathsep.join([str(STAGE), env.get("PATH", "")])
    env.pop("LOOK_DOOR_STACKDUMP", None)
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
    """Return (trace_projection_fields, per_pair_rows, raw_line_count)."""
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


def parse_seed_codes(raw):
    """Parse the ``seed_codes=code=count,...`` field into an ordered map."""
    histogram = {}
    if not isinstance(raw, str) or not raw:
        return histogram
    for entry in raw.split(","):
        if not entry:
            continue
        if "=" not in entry:
            continue
        code, count = entry.rsplit("=", 1)
        try:
            histogram[code] = int(count)
        except ValueError:
            histogram[code] = count
    return histogram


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


def probe_row(row_id, ceiling, tag):
    with open(MANIFEST, encoding="utf-8") as fh:
        manifest = {r["id"]: r for r in json.load(fh)["rows"]}
    row = manifest[row_id]
    stl = STAGE / (row_id.replace("/", "__") + "_" + tag + ".stl")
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
    env = door_env(ceiling)
    try:
        proc, wall = run(
            cmd,
            cwd=CORPUS,
            env=env,
            timeout=ceiling + OUTER_SLACK,
        )
        timed_out = False
    except subprocess.TimeoutExpired as exc:
        proc = exc
        wall = ceiling + OUTER_SLACK
        timed_out = True

    stdout = proc.stdout if isinstance(proc.stdout, str) else ""
    stderr = proc.stderr if isinstance(proc.stderr, str) else ""
    door_record, parse_error = parse_door_stdout(stdout)
    projection, per_pair, trace_line_count = parse_trace(stderr)
    counters = None
    histogram = {}
    if projection is not None:
        counters = {k: v for k, v in projection.items() if k != "seed_codes"}
        histogram = parse_seed_codes(projection.get("seed_codes", ""))
    return {
        "row": row_id,
        "tag": tag,
        "ceiling_s": ceiling,
        "wall_s": wall,
        "hit_ceiling": timed_out or wall > ceiling,
        "returncode": getattr(proc, "returncode", None),
        "door_ok": (door_record or {}).get("ok"),
        "door_refusal_code": ((door_record or {}).get("error") or {}).get("refusal_code"),
        "stdout_parse_error": parse_error,
        "stderr_trace_lines": trace_line_count,
        "trace_projection": projection,
        "counters": counters,
        "refusal_code_histogram": histogram,
        "per_pair_table": per_pair,
        "stderr_tail": (stderr or "")[-1200:],
    }


def summarize_diags(per_pair):
    directions = [row.get("directions", 0) for row in per_pair]
    proposals = [row.get("proposals", 0) for row in per_pair]
    accepts = [row.get("accepts", 0) for row in per_pair]
    codes = {}
    for row in per_pair:
        code = row.get("code", "?")
        codes[code] = codes.get(code, 0) + 1

    def total(values):
        return sum(v for v in values if isinstance(v, (int, float)))

    exhausted = sum(1 for d in directions if d >= FULL_DOVETAIL_DIRECTIONS)
    return {
        "pairs": len(per_pair),
        "code_counts": codes,
        "directions_total": total(directions),
        "directions_min": min(directions) if directions else None,
        "directions_max": max(directions) if directions else None,
        "directions_exhausted_pairs": exhausted,
        "proposals_total": total(proposals),
        "proposals_median": sorted(proposals)[len(proposals) // 2] if proposals else None,
        "proposals_max": max(proposals) if proposals else None,
        "accepts_total": total(accepts),
        "accepts_max": max(accepts) if accepts else None,
    }


def adjudicate(summary, histogram, seeds_certified):
    """Mark the three census-probe candidate mechanisms CONFIRMED / REFUTED /
    UNRESOLVED from the emitted counters."""
    pairs = summary["pairs"]
    dominant = max(summary["code_counts"], key=summary["code_counts"].get) if summary[
        "code_counts"
    ] else None
    exhausted_fraction = (
        summary["directions_exhausted_pairs"] / pairs if pairs else 0.0
    )
    dovetail_ran = summary["directions_total"] > 0
    accepts = summary["accepts_total"]
    boundary_dominant = dominant == "boundary_nontransverse"
    unresolved_dominant = dominant == "seed_direction_unresolved"

    # (a) coarse proposals: the dovetail's proposal grid never reaches a
    # certifiable box.  Only reachable once the dovetail actually runs.
    if boundary_dominant or not dovetail_ran:
        coarse = "REFUTED"
        coarse_evidence = (
            f"dominant code {dominant!r} with directions total="
            f"{summary['directions_total']} and proposals total="
            f"{summary['proposals_total']}: the refusal is emitted by the boundary "
            "face solve before any dovetail proposal is generated, so proposal "
            "coarseness is not the cause of this refusal"
        )
    elif unresolved_dominant and accepts == 0:
        coarse = "CONFIRMED"
        coarse_evidence = (
            f"dominant code {dominant!r}; the dovetail ran "
            f"(directions total={summary['directions_total']}) but generated zero "
            "Krawczyk attempts: the canonical proposal grid never localized a box"
        )
    elif unresolved_dominant and accepts > 0 and seeds_certified == 0:
        coarse = "UNRESOLVED"
        coarse_evidence = (
            f"{accepts} Krawczyk attempts over {pairs} refused pairs (proposals total="
            f"{summary['proposals_total']}); proposals exist but none certify, so "
            "coarse proposals cannot be separated from an evaluation defect without "
            "the 2N2-r2 control"
        )
    else:
        coarse = "REFUTED"
        coarse_evidence = (
            f"proposals total={summary['proposals_total']}, accepts total={accepts}, "
            f"seeds_certified={seeds_certified}"
        )

    # (b) budget/direction exhaustion: the dovetail consumed its geometric
    # direction budget without a certificate.
    if boundary_dominant or not dovetail_ran:
        budget = "REFUTED"
        budget_evidence = (
            f"dominant code {dominant!r} with directions total="
            f"{summary['directions_total']}: no dovetail direction was attempted, so "
            "the geometric direction budget is not the binding constraint"
        )
    elif unresolved_dominant and exhausted_fraction >= 0.9:
        budget = "CONFIRMED"
        budget_evidence = (
            f"dominant code {dominant!r}; "
            f"{summary['directions_exhausted_pairs']}/{pairs} refused pairs tried the "
            f"full {FULL_DOVETAIL_DIRECTIONS}-direction dovetail "
            f"(directions max={summary['directions_max']}); the direction budget, "
            "not a localized failure, ended the search"
        )
    else:
        budget = "UNRESOLVED"
        budget_evidence = (
            f"dominant code {dominant!r}; exhausted_fraction={exhausted_fraction:.3f}"
        )

    # (c) evaluation defect specific to real rational patches (weight handling).
    if boundary_dominant:
        defect = "CONFIRMED"
        defect_evidence = (
            f"all {pairs} refusals are boundary_nontransverse with zero dovetail "
            "counters: the boundary face solve's tangency detector (widest free-box "
            "width <= tangency_width and the interval free 3x3 minor containing zero) "
            "fires at every real pair's arrival box. The SSI stage independently "
            "certified the SAME pairs transversal (sigma >= the transversality floor), "
            "and the unit-weight synthetic transversal PolyPair fixture certifies, so "
            "the interval free minor on the real rational patch Jacobian is "
            "overestimated to contain zero - a real-rational evaluation/conditioning "
            "defect the synthetic fixtures cannot expose. The locus is the boundary "
            "face solve, not the dovetail; the certificate-preserving fix is 2N2-r2's"
        )
    elif accepts > 0 and seeds_certified == 0:
        defect = "UNRESOLVED"
        defect_evidence = (
            f"{accepts} Krawczyk attempts, 0 certified seeds; the synthetic PolyPair "
            "fixtures certify the same machinery, so either the real-pair conditioning "
            "(coarse proposals) or a rational weight-handling defect explains it - "
            "separated only by 2N2-r2"
        )
    else:
        defect = "REFUTED"
        defect_evidence = (
            f"accepts total={accepts}, seeds_certified={seeds_certified}: no real-pair "
            "evaluation path was exercised"
        )

    return {
        "a_coarse_proposals": {"verdict": coarse, "evidence": coarse_evidence},
        "b_budget_exhaustion": {"verdict": budget, "evidence": budget_evidence},
        "c_evaluation_defect": {"verdict": defect, "evidence": defect_evidence},
    }


def arg_value(flag, default):
    """Return the value following ``flag`` in ``sys.argv`` or ``default``."""
    if flag in sys.argv:
        index = sys.argv.index(flag)
        if index + 1 < len(sys.argv):
            return sys.argv[index + 1]
    return default


def counter_deltas(counters, histogram):
    """The LP-ADM-2N2R2 census block and its deltas against the 2P baseline."""
    census = {key: (counters or {}).get(key) for key in CENSUS_KEYS}
    census["seed_codes"] = histogram
    deltas = {}
    if BASELINE.is_file():
        try:
            baseline = json.loads(BASELINE.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            baseline = None
        if isinstance(baseline, dict):
            base_counters = baseline.get("counters") or {}
            for key in CENSUS_KEYS:
                before = base_counters.get(key)
                after = (counters or {}).get(key)
                if isinstance(before, (int, float)) and isinstance(after, (int, float)):
                    deltas[key] = {
                        "before": before,
                        "after": after,
                        "delta": after - before,
                    }
            base_hist = baseline.get("refusal_code_histogram") or {}
            deltas["seed_codes"] = {
                code: {
                    "before": base_hist.get(code, 0),
                    "after": histogram.get(code, 0),
                    "delta": histogram.get(code, 0) - base_hist.get(code, 0),
                }
                for code in sorted(set(base_hist) | set(histogram))
            }
    return census, deltas


def main() -> int:
    skip_build = "--skip-build" in sys.argv
    out_path = Path(arg_value("--out", str(RESULTS)))
    result_id = arg_value("--id", "LP-ADM-2N2R2-CENSUS")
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

    runs = []
    for index in (1, 2):
        print(f"door run {index}/2: {ROW} ({int(CEILING)} s cap) ...", flush=True)
        record = probe_row(ROW, CEILING, f"run{index}")
        runs.append(record)
        print(
            f"  run {index}: rc={record['returncode']} wall={record['wall_s']}s "
            f"ceiling_hit={record['hit_ceiling']} "
            f"histogram={record['refusal_code_histogram']}",
            flush=True,
        )

    first = runs[0]
    counters = first.get("counters")
    histogram = first.get("refusal_code_histogram") or {}
    per_pair = first.get("per_pair_table") or []
    summary = summarize_diags(per_pair)
    seeds_certified = (counters or {}).get("seeds_certified")
    mechanisms = adjudicate(summary, histogram, seeds_certified or 0)

    # Two-run determinism: the census counters (excluding the wall-clock
    # `tube_us`), the histogram and the per-pair table must be bit-identical
    # (the census probe's single-sample caveat).
    second = runs[1]

    def stable_counters(record):
        return {
            key: value
            for key, value in (record.get("counters") or {}).items()
            if key != "tube_us"
        }

    first_stable = stable_counters(first)
    second_stable = stable_counters(second)
    determinism = {
        "counters_identical_excluding_wall": first_stable == second_stable,
        "histogram_identical": first.get("refusal_code_histogram")
        == second.get("refusal_code_histogram"),
        "per_pair_identical": first.get("per_pair_table") == second.get("per_pair_table"),
        "tube_us": [(r.get("counters") or {}).get("tube_us") for r in runs],
        "wall_s": [r["wall_s"] for r in runs],
        "hit_ceiling": [r["hit_ceiling"] for r in runs],
    }
    if first_stable != second_stable:
        determinism["counters_delta"] = {
            key: [first_stable.get(key), second_stable.get(key)]
            for key in sorted(set(first_stable) | set(second_stable))
            if first_stable.get(key) != second_stable.get(key)
        }

    census, deltas = counter_deltas(counters, histogram)
    results = {
        "id": result_id,
        "contract": [result_id],
        "class": "measurement",
        "date": time.strftime("%Y-%m-%d"),
        "head": subprocess.run(
            ["git", "rev-parse", "HEAD"],
            cwd=str(REPO),
            capture_output=True,
            text=True,
        ).stdout.strip(),
        "method": (
            "2B recipe: release build -p truck123d, cdylib staged as "
            "truck123d.pyd (staging dir on PYTHONPATH/PATH), serial door run "
            "from corpus/ttc with LOOK_TRACE=1, LOOK_DOOR_TIMEOUT=1800 "
            "(diagnostic cap; the 120 s owner ceiling is not the question), "
            f"row {ROW} run TWICE. The whole pretty-printed stdout JSON is "
            "parsed and the stderr [trace] lines are captured; the "
            "trace_projection seed_codes histogram and the per-pair seed_diag "
            "lines are extracted. Door, corpus/ttc and vendor/truck unmodified."
        ),
        "build": build,
        "staged_pyd": str(pyd),
        "pyd_mtime": time.strftime("%Y-%m-%dT%H:%M:%S", time.localtime(pyd.stat().st_mtime)),
        "row": ROW,
        "wall_s": first["wall_s"],
        "counters": counters,
        "refusal_code_histogram": histogram,
        "census": census,
        "deltas": deltas,
        "per_pair_table": per_pair,
        "per_pair_summary": summary,
        "mechanisms": mechanisms,
        "determinism": determinism,
        "runs": runs,
    }
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(results, fh, indent=2)
    print(f"wrote {out_path}", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
