#!/usr/bin/env python3
"""Spec 2 v3 §6 generalization gates: Gate 3 (fresh BREP_BENCH_SEED probes) and Gate 5 (595/17 parity partition)."""

from __future__ import annotations

import argparse
from collections import Counter
from dataclasses import dataclass
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from typing import Any, Callable, Mapping, Sequence

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.brepbench.cases import (  # noqa: E402
    CATALOG_612_PATH,
    eval_param_expr,
    get_catalog_case,
    load_catalog_612,
    resolve_params,
)

DEFAULT_FRESH_SEEDS: tuple[int, ...] = (20261223, 20261224, 20261225)
EXPECTED_TOTAL_CASES = 612
EXPECTED_SETTLED_CASES = 595
EXPECTED_UNSETTLED_CASES = 17
EXPECTED_UNSETTLED_BY_CATEGORY: dict[str, int] = {
    "fillet": 1,
    "offset": 1,
    "swept": 15,
}
BENCHY_CASE_ID = "integration/benchy"
BENCHY_TOL = 2.0e-5
DEFAULT_CASE_TOL = 1.0e-6
MESH_VOLUME_REL_TOL = 2.0e-2
PARAM_MATCH_REL_TOL = 1.0e-9

CANONICAL_GRADES: dict[str, str] = {
    "certified": "Certified",
    "snapped": "Snapped",
    "floatdecided": "FloatDecided",
    "float_decided": "FloatDecided",
}
GRADE_RANK: dict[str, int] = {
    "Certified": 2,
    "Snapped": 1,
    "FloatDecided": 0,
}

ProbeRunnerFn = Callable[[str, Path | None, Mapping[str, str], float], dict[str, Any]]


def normalize_grade(grade: Any) -> str | None:
    if not isinstance(grade, str):
        return None
    stripped = grade.strip()
    if not stripped:
        return None
    return CANONICAL_GRADES.get(stripped.lower())


def grade_rank(grade: Any) -> int | None:
    canon = normalize_grade(grade)
    return GRADE_RANK.get(canon) if canon is not None else None


def rel_err(actual: float, expected: float) -> float:
    return abs(actual - expected) / max(abs(expected), 1.0e-12)


def case_tolerance(case_id: str) -> float:
    return BENCHY_TOL if case_id == BENCHY_CASE_ID else DEFAULT_CASE_TOL


def _is_finite_number(val: Any) -> bool:
    return isinstance(val, (int, float)) and not isinstance(val, bool) and math.isfinite(float(val))


def _mesh_is_valid(row: Mapping[str, Any]) -> bool:
    if row.get("status") != "ok":
        return True
    if "mesh_closed" in row:
        if row.get("mesh_closed") is not True:
            return False
    elif "step_fixture" in row:
        topo = row.get("topology")
        if not isinstance(topo, Mapping) or topo.get("valid") is not True:
            return False
    else:
        return False

    mrv = row.get("mesh_volume_rel_err", row.get("mesh_rel_v"))
    if mrv is not None:
        if not _is_finite_number(mrv) or float(mrv) > MESH_VOLUME_REL_TOL:
            return False
    return True


def _run_case_subprocess_with_env(
    case_id: str,
    ext_path: Path | None,
    extra_env: Mapping[str, str],
    timeout_s: float,
) -> dict[str, Any]:
    with tempfile.TemporaryDirectory(prefix="gen_gate3_") as td:
        out_stl = Path(td) / "out.stl"
        cmd = [
            sys.executable,
            str(REPO_ROOT / "tools" / "brepbench" / "run.py"),
            "run",
            case_id,
            str(out_stl),
        ]
        if ext_path is not None:
            cmd.extend(["--ext", str(ext_path)])
        env = os.environ.copy()
        env.update(extra_env)
        try:
            proc = subprocess.run(
                cmd,
                cwd=REPO_ROOT,
                env=env,
                capture_output=True,
                text=True,
                check=False,
                timeout=timeout_s,
            )
        except subprocess.TimeoutExpired:
            return {
                "status": "error",
                "case": case_id,
                "refusal_class": "TimeoutExpired",
                "reason": f"timed out after {timeout_s}s",
            }
        lines = [ln.strip() for ln in (proc.stdout or "").splitlines() if ln.strip()]
        if lines:
            try:
                parsed = json.loads(lines[-1])
                if isinstance(parsed, dict):
                    return parsed
            except json.JSONDecodeError:
                pass
        detail = (proc.stderr or proc.stdout or f"exit={proc.returncode}").strip()
        return {
            "status": "error",
            "case": case_id,
            "refusal_class": "SubprocessError",
            "reason": f"exit={proc.returncode}: {detail[-400:]}",
        }


def discover_parameterized_cases(catalog_path: Path | None = None) -> list[str]:
    """Discover all parameterized case_ids from catalog_612.json."""
    meta = load_catalog_612(catalog_path or CATALOG_612_PATH)
    found: list[str] = []
    for entry in meta.get("cases", ()):
        if entry.get("parameterized") or entry.get("param_specs"):
            found.append(str(entry["case_id"]))
    return sorted(found)


def _validate_drawn_params(
    case_id: str,
    drawn: Mapping[str, float],
    *,
    catalog_path: Path | None = None,
) -> tuple[bool, list[str]]:
    """Verify drawn params are finite, within spec bounds, and distinct from public defaults."""
    case = get_catalog_case(case_id)
    if not case.param_specs:
        return False, [f"{case_id}: has no param_specs"]

    reasons: list[str] = []
    defaults = {k: float(spec.default) for k, spec in case.param_specs.items()}
    env_vals: dict[str, float] = {}
    draw_order = list(case.param_order) if case.param_order else sorted(case.param_specs)

    for pname in draw_order:
        if pname not in drawn:
            reasons.append(f"missing parameter {pname!r}")
            continue
        val = drawn[pname]
        if not _is_finite_number(val):
            reasons.append(f"non-finite parameter {pname}={val!r}")
            continue
        fval = float(val)
        spec = case.param_specs[pname]
        lo = eval_param_expr(spec.min_expr, env_vals) if spec.min_expr is not None else float(spec.min_val)
        hi = eval_param_expr(spec.max_expr, env_vals) if spec.max_expr is not None else float(spec.max_val)
        if fval < lo - 1.0e-12 or fval > hi + 1.0e-12:
            reasons.append(f"parameter {pname}={fval} out of bounds [{lo}, {hi}]")
        env_vals[pname] = fval

    if all(abs(float(drawn.get(k, defaults[k])) - defaults[k]) <= 1.0e-9 for k in defaults):
        reasons.append("drawn parameters match public defaults")

    return len(reasons) == 0, reasons


def _check_single_probe_result(
    case_id: str,
    res: Mapping[str, Any],
    expected_params: Mapping[str, float],
) -> list[str]:
    failures: list[str] = []
    if res.get("status") != "ok":
        failures.append(f"status={res.get('status')!r} ({res.get('refusal_class')})")
        return failures
    if res.get("exact_available") is not True:
        failures.append(f"exact_available={res.get('exact_available')!r}")
    if grade_rank(res.get("grade")) is None:
        failures.append(f"unknown_or_missing_grade={res.get('grade')!r}")
    vol, area = res.get("volume"), res.get("area")
    if not (_is_finite_number(vol) and float(vol) > 0.0):
        failures.append(f"invalid volume={vol!r}")
    if not (_is_finite_number(area) and float(area) > 0.0):
        failures.append(f"invalid area={area!r}")
    if not _mesh_is_valid(res):
        failures.append(
            f"mesh invalid (mesh_closed={res.get('mesh_closed')!r}, mesh_rel={res.get('mesh_volume_rel_err')!r})"
        )
    reported_params = res.get("params")
    if isinstance(reported_params, Mapping):
        for k, exp_v in expected_params.items():
            got_v = reported_params.get(k)
            if not _is_finite_number(got_v) or rel_err(float(got_v), float(exp_v)) > PARAM_MATCH_REL_TOL:
                failures.append(f"param {k!r} mismatch: got {got_v!r}, expected {exp_v!r}")
    return failures


def run_gate3_parameterized_probes(
    *,
    ext_path: Path | None = None,
    ext_path_b: Path | None = None,
    cases: Sequence[str] | None = None,
    seeds: Sequence[int] = DEFAULT_FRESH_SEEDS,
    case_timeout: float = 300.0,
    catalog_path: Path | None = None,
    probe_runner: ProbeRunnerFn | None = None,
) -> dict[str, Any]:
    """Gate 3: Run fresh BREP_BENCH_SEED probes outside public defaults on parameterized cases."""
    seed_list = [int(s) for s in seeds]
    if not seed_list:
        raise ValueError("Gate 3 requires at least one seed")
    if len(set(seed_list)) != len(seed_list):
        raise ValueError(f"Gate 3 seeds must be distinct, got {seed_list}")

    target_cases = list(cases) if cases else discover_parameterized_cases(catalog_path)
    if not target_cases:
        raise ValueError("No parameterized cases discovered in catalog")

    for label, p in (("--ext", ext_path), ("--ext-b", ext_path_b)):
        if p is not None and probe_runner is None and not p.is_file():
            raise FileNotFoundError(f"{label} binary not found at {p}")

    runner = probe_runner or _run_case_subprocess_with_env
    probe_rows: list[dict[str, Any]] = []
    passed_probes = 0
    failed_probes = 0
    ab_mismatches = 0

    for cid in target_cases:
        case = get_catalog_case(cid)
        seen_param_tuples: set[tuple[tuple[str, float], ...]] = set()
        for seed in seed_list:
            env_patch = {"BREP_BENCH_SEED": str(seed)}
            drawn = resolve_params(case, env=env_patch)
            params_ok, param_failures = _validate_drawn_params(cid, drawn, catalog_path=catalog_path)
            ptup = tuple((k, round(float(drawn[k]), 12)) for k in sorted(drawn))
            if ptup in seen_param_tuples:
                param_failures.append(f"seed {seed} produced duplicate parameter draw")
                params_ok = False
            seen_param_tuples.add(ptup)

            res_a = runner(cid, ext_path, env_patch, case_timeout)
            failures = list(param_failures) + _check_single_probe_result(cid, res_a, drawn)

            row: dict[str, Any] = {
                "case_id": cid,
                "seed": seed,
                "params": drawn,
                "differs_from_default": params_ok,
                "status": res_a.get("status"),
                "exact_available": res_a.get("exact_available"),
                "grade": normalize_grade(res_a.get("grade")) or res_a.get("grade"),
                "volume": res_a.get("volume"),
                "area": res_a.get("area"),
                "mesh_closed": res_a.get("mesh_closed"),
                "mesh_volume_rel_err": res_a.get("mesh_volume_rel_err"),
            }

            if ext_path_b is not None:
                res_b = runner(cid, ext_path_b, env_patch, case_timeout)
                b_failures = _check_single_probe_result(cid, res_b, drawn)
                if b_failures:
                    failures.extend([f"arm_b:{f}" for f in b_failures])
                if res_a.get("status") == "ok" and res_b.get("status") != "ok":
                    failures.append("arm_b ok_to_refused")
                    ab_mismatches += 1
                elif res_a.get("status") == "ok" and res_b.get("status") == "ok":
                    ra = grade_rank(res_a.get("grade"))
                    rb = grade_rank(res_b.get("grade"))
                    if ra is None or rb is None or rb < ra:
                        failures.append(
                            f"arm_b grade_downgrade ({res_a.get('grade')} -> {res_b.get('grade')})"
                        )
                        ab_mismatches += 1
                    va, aa = res_a.get("volume"), res_a.get("area")
                    vb, ab_area = res_b.get("volume"), res_b.get("area")
                    if all(_is_finite_number(x) for x in (va, aa, vb, ab_area)):
                        rv = rel_err(float(vb), float(va))
                        ra_err = rel_err(float(ab_area), float(aa))
                        if max(rv, ra_err) > DEFAULT_CASE_TOL:
                            failures.append(f"arm_b V/A divergence (rel_v={rv:.3e}, rel_a={ra_err:.3e})")
                            ab_mismatches += 1
                row["arm_b_status"] = res_b.get("status")
                row["arm_b_grade"] = normalize_grade(res_b.get("grade")) or res_b.get("grade")

            row["failures"] = failures
            row["passed"] = len(failures) == 0
            if row["passed"]:
                passed_probes += 1
            else:
                failed_probes += 1
            probe_rows.append(row)

    return {
        "gate": "gate3_fresh_seed_parameterized",
        "gate3_passed": failed_probes == 0 and passed_probes > 0,
        "parameterized_cases": target_cases,
        "seeds": seed_list,
        "total_probes": len(probe_rows),
        "passed_probes": passed_probes,
        "failed_probes": failed_probes,
        "ab_mismatches": ab_mismatches,
        "probes": probe_rows,
    }


@dataclass(frozen=True)
class CatalogPartition:
    entries_by_id: dict[str, dict[str, Any]]
    settled_ids: frozenset[str]
    unsettled_ids: frozenset[str]
    unsettled_by_category: dict[str, int]
    errors: tuple[str, ...]


def load_catalog_partition(catalog_path: Path | None = None) -> CatalogPartition:
    """Load catalog_612.json and verify the 595 settled / 17 unsettled expect_cells partition."""
    meta = load_catalog_612(catalog_path or CATALOG_612_PATH)
    entries = meta.get("cases", ())
    by_id: dict[str, dict[str, Any]] = {}
    settled: set[str] = set()
    unsettled: set[str] = set()
    unsettled_cats: Counter[str] = Counter()
    errors: list[str] = []

    for entry in entries:
        cid = str(entry["case_id"])
        if cid in by_id:
            errors.append(f"duplicate catalog entry {cid!r}")
            continue
        by_id[cid] = entry
        v_ref = entry.get("volume_ref")
        a_ref = entry.get("area_ref")
        has_refs = (
            isinstance(v_ref, Mapping)
            and isinstance(a_ref, Mapping)
            and _is_finite_number(v_ref.get("value"))
            and _is_finite_number(a_ref.get("value"))
        )
        if entry.get("settled") is True:
            settled.add(cid)
            if not has_refs:
                errors.append(f"settled case {cid!r} lacks numeric volume_ref/area_ref")
        else:
            unsettled.add(cid)
            unsettled_cats[str(entry.get("category") or cid.split("/")[0])] += 1
            if v_ref is not None or a_ref is not None:
                errors.append(f"unsettled case {cid!r} has non-null volume_ref/area_ref")

    if len(by_id) != EXPECTED_TOTAL_CASES:
        errors.append(f"catalog total={len(by_id)} != {EXPECTED_TOTAL_CASES}")
    if len(settled) != EXPECTED_SETTLED_CASES:
        errors.append(f"settled count={len(settled)} != {EXPECTED_SETTLED_CASES}")
    if len(unsettled) != EXPECTED_UNSETTLED_CASES:
        errors.append(f"unsettled count={len(unsettled)} != {EXPECTED_UNSETTLED_CASES}")
    if dict(sorted(unsettled_cats.items())) != EXPECTED_UNSETTLED_BY_CATEGORY:
        errors.append(
            f"unsettled_by_category={dict(sorted(unsettled_cats.items()))} != {EXPECTED_UNSETTLED_BY_CATEGORY}"
        )

    return CatalogPartition(
        entries_by_id=by_id,
        settled_ids=frozenset(settled),
        unsettled_ids=frozenset(unsettled),
        unsettled_by_category=dict(sorted(unsettled_cats.items())),
        errors=tuple(errors),
    )


def _load_report_rows(
    report: Path | Mapping[str, Any] | Sequence[Mapping[str, Any]],
    *,
    arm: str | None = None,
) -> list[Mapping[str, Any]]:
    if isinstance(report, Path):
        if not report.is_file():
            raise FileNotFoundError(f"Report file not found: {report}")
        text = report.read_text(encoding="utf-8")
        stripped = text.strip()
        if not stripped:
            return []
        if stripped.startswith("{") or stripped.startswith("["):
            try:
                parsed = json.loads(stripped)
            except json.JSONDecodeError:
                parsed = [json.loads(ln) for ln in stripped.splitlines() if ln.strip()]
        else:
            parsed = [json.loads(ln) for ln in stripped.splitlines() if ln.strip()]
    else:
        parsed = report

    if isinstance(parsed, Mapping):
        rows = parsed.get("results")
        if isinstance(rows, Sequence) and not isinstance(rows, (str, bytes)):
            raw_rows = list(rows)
        else:
            raise ValueError("Report mapping must contain a 'results' list")
    elif isinstance(parsed, Sequence) and not isinstance(parsed, (str, bytes)):
        raw_rows = list(parsed)
    else:
        raise ValueError(f"Unsupported report payload type: {type(parsed).__name__}")

    filtered: list[Mapping[str, Any]] = []
    for row in raw_rows:
        if row.get("warmup"):
            continue
        if arm is not None and row.get("arm") != arm:
            continue
        filtered.append(row)
    return filtered


def _index_report_rows(
    rows: Sequence[Mapping[str, Any]],
    partition: CatalogPartition,
) -> tuple[dict[str, Mapping[str, Any]], list[str], list[str], list[str], list[str]]:
    by_case: dict[str, Mapping[str, Any]] = {}
    duplicates: list[str] = []
    unknown: list[str] = []
    for row in rows:
        cid = row.get("case") or row.get("case_id")
        if not isinstance(cid, str) or not cid:
            unknown.append("<missing_case_id>")
            continue
        if cid not in partition.entries_by_id:
            unknown.append(cid)
            continue
        if cid in by_case:
            duplicates.append(cid)
            continue
        by_case[cid] = row

    settled_missing = sorted(partition.settled_ids - set(by_case))
    unsettled_missing = sorted(partition.unsettled_ids - set(by_case))
    return by_case, duplicates, unknown, settled_missing, unsettled_missing


def verify_gate5_parity_partition(
    report: Path | Mapping[str, Any] | Sequence[Mapping[str, Any]],
    *,
    baseline_report: Path | Mapping[str, Any] | Sequence[Mapping[str, Any]] | None = None,
    catalog_path: Path | None = None,
    arm: str | None = None,
    require_all_settled_ok: bool = False,
) -> dict[str, Any]:
    """Gate 5: Verify 595 settled vs 17 unsettled parity partition without cross-cell masking."""
    partition = load_catalog_partition(catalog_path)
    rows = _load_report_rows(report, arm=arm)
    by_case, duplicates, unknown, settled_missing, unsettled_missing = _index_report_rows(
        rows, partition
    )

    settled_counts = {
        "total": len(partition.settled_ids),
        "ok": 0,
        "within_tol": 0,
        "wrong_va": 0,
        "mesh_bad": 0,
        "bad_grade": 0,
        "refused": 0,
        "error": 0,
        "missing": len(settled_missing),
    }
    unsettled_counts = {
        "total": len(partition.unsettled_ids),
        "ok": 0,
        "refused": 0,
        "error": 0,
        "missing": len(unsettled_missing),
        "by_category": dict(partition.unsettled_by_category),
    }

    settled_failures: list[dict[str, Any]] = []
    max_norm_rel_va = 0.0

    for cid in sorted(partition.settled_ids):
        row = by_case.get(cid)
        if row is None:
            continue
        status = str(row.get("status") or "error")
        if status == "ok":
            settled_counts["ok"] += 1
            entry = partition.entries_by_id[cid]
            ref_v = float(entry["volume_ref"]["value"])
            ref_a = float(entry["area_ref"]["value"])
            tol = case_tolerance(cid)
            vol, area = row.get("volume"), row.get("area")
            exact_ok = row.get("exact_available") is True
            mesh_ok = _mesh_is_valid(row)
            gr_ok = grade_rank(row.get("grade")) is not None

            va_ok = False
            rv = float("inf")
            ra = float("inf")
            if _is_finite_number(vol) and _is_finite_number(area):
                rv = rel_err(float(vol), ref_v)
                ra = rel_err(float(area), ref_a)
                norm = max(rv, ra) / tol
                max_norm_rel_va = max(max_norm_rel_va, norm)
                va_ok = norm <= 1.0

            if exact_ok and va_ok:
                settled_counts["within_tol"] += 1
            else:
                settled_counts["wrong_va"] += 1
            if not mesh_ok:
                settled_counts["mesh_bad"] += 1
            if not gr_ok:
                settled_counts["bad_grade"] += 1
            if not (exact_ok and va_ok and mesh_ok and gr_ok):
                settled_failures.append(
                    {
                        "case_id": cid,
                        "status": status,
                        "exact_available": exact_ok,
                        "rel_v": rv,
                        "rel_a": ra,
                        "case_tol": tol,
                        "mesh_ok": mesh_ok,
                        "grade": row.get("grade"),
                    }
                )
        elif status == "refused":
            settled_counts["refused"] += 1
            if require_all_settled_ok:
                settled_failures.append(
                    {
                        "case_id": cid,
                        "status": status,
                        "refusal_class": row.get("refusal_class"),
                    }
                )
        else:
            settled_counts["error"] += 1
            settled_failures.append(
                {
                    "case_id": cid,
                    "status": status,
                    "refusal_class": row.get("refusal_class"),
                }
            )

    for cid in sorted(partition.unsettled_ids):
        row = by_case.get(cid)
        if row is None:
            continue
        status = str(row.get("status") or "error")
        if status in ("ok", "refused", "error"):
            unsettled_counts[status] += 1
        else:
            unsettled_counts["error"] += 1

    baseline_diffs: dict[str, Any] = {
        "compared": False,
        "settled_ok_to_refused": [],
        "settled_grade_downgrades": [],
        "unsettled_ok_to_refused": [],
        "unsettled_grade_downgrades": [],
    }
    if baseline_report is not None:
        base_rows = _load_report_rows(baseline_report, arm="A" if arm == "B" else arm)
        base_by_case, base_dups, base_unk, base_smiss, base_umiss = _index_report_rows(
            base_rows, partition
        )
        baseline_diffs["compared"] = True
        baseline_diffs["baseline_duplicates"] = base_dups
        baseline_diffs["baseline_unknown"] = base_unk
        baseline_diffs["baseline_settled_missing"] = base_smiss
        baseline_diffs["baseline_unsettled_missing"] = base_umiss

        for part_name, id_set in (
            ("settled", partition.settled_ids),
            ("unsettled", partition.unsettled_ids),
        ):
            for cid in sorted(id_set):
                ra_row = base_by_case.get(cid)
                rb_row = by_case.get(cid)
                if ra_row is None or rb_row is None:
                    continue
                if ra_row.get("status") == "ok" and rb_row.get("status") != "ok":
                    baseline_diffs[f"{part_name}_ok_to_refused"].append(
                        {"case_id": cid, "new_status": rb_row.get("status")}
                    )
                elif ra_row.get("status") == "ok" and rb_row.get("status") == "ok":
                    rank_a = grade_rank(ra_row.get("grade"))
                    rank_b = grade_rank(rb_row.get("grade"))
                    if rank_a is None or rank_b is None or rank_b < rank_a:
                        baseline_diffs[f"{part_name}_grade_downgrades"].append(
                            {
                                "case_id": cid,
                                "old_grade": ra_row.get("grade"),
                                "new_grade": rb_row.get("grade"),
                            }
                        )

    expect_cells_ok = (
        not partition.errors
        and not duplicates
        and not unknown
        and not settled_missing
        and not unsettled_missing
    )
    settled_ok_gate = (
        settled_counts["wrong_va"] == 0
        and settled_counts["mesh_bad"] == 0
        and settled_counts["bad_grade"] == 0
        and settled_counts["error"] == 0
        and (not require_all_settled_ok or settled_counts["refused"] == 0)
    )
    baseline_ok = True
    if baseline_diffs["compared"]:
        baseline_ok = (
            not baseline_diffs["baseline_duplicates"]
            and not baseline_diffs["baseline_unknown"]
            and not baseline_diffs["baseline_settled_missing"]
            and not baseline_diffs["baseline_unsettled_missing"]
            and not baseline_diffs["settled_ok_to_refused"]
            and not baseline_diffs["settled_grade_downgrades"]
            and not baseline_diffs["unsettled_ok_to_refused"]
            and not baseline_diffs["unsettled_grade_downgrades"]
        )

    return {
        "gate": "gate5_settled_unsettled_partition",
        "gate5_passed": bool(expect_cells_ok and settled_ok_gate and baseline_ok),
        "expect_cells_ok": expect_cells_ok,
        "partition_errors": list(partition.errors),
        "duplicate_cases": duplicates,
        "unknown_cases": unknown,
        "settled_missing": settled_missing,
        "unsettled_missing": unsettled_missing,
        "max_norm_rel_va_settled": max_norm_rel_va,
        "settled": settled_counts,
        "unsettled": unsettled_counts,
        "settled_failures": settled_failures,
        "baseline_diff": baseline_diffs,
    }


def _emit_output(payload: Mapping[str, Any], out_path: Path | None) -> None:
    text = json.dumps(payload, indent=2, sort_keys=True) + "\n"
    if out_path is not None:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(text, encoding="utf-8")
    sys.stdout.write(text)


def build_arg_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(
        description="Spec 2 v3 §6 Gate 3 (fresh BREP_BENCH_SEED probes) & Gate 5 (595/17 partition)"
    )
    sub = ap.add_subparsers(dest="cmd", required=True)

    p3 = sub.add_parser("gate3", help="Run Gate 3 fresh BREP_BENCH_SEED parameterized probes")
    p3.add_argument("--ext", type=Path, default=None)
    p3.add_argument("--ext-b", type=Path, default=None)
    p3.add_argument("--cases", nargs="+", default=None)
    p3.add_argument("--seeds", type=int, nargs="+", default=list(DEFAULT_FRESH_SEEDS))
    p3.add_argument("--case-timeout", type=float, default=300.0)
    p3.add_argument("--catalog", type=Path, default=None)
    p3.add_argument("--out", type=Path, default=None)

    p5 = sub.add_parser("gate5", help="Run Gate 5 (595 settled vs 17 unsettled partition check)")
    p5.add_argument("--report", type=Path, required=True)
    p5.add_argument("--baseline", type=Path, default=None)
    p5.add_argument("--catalog", type=Path, default=None)
    p5.add_argument("--arm", choices=("A", "B"), default=None)
    p5.add_argument("--require-all-settled-ok", action="store_true", default=False)
    p5.add_argument("--out", type=Path, default=None)

    pc = sub.add_parser("check", help="Run both Gate 3 and Gate 5")
    pc.add_argument("--report", type=Path, required=True)
    pc.add_argument("--baseline", type=Path, default=None)
    pc.add_argument("--ext", type=Path, default=None)
    pc.add_argument("--ext-b", type=Path, default=None)
    pc.add_argument("--cases", nargs="+", default=None)
    pc.add_argument("--seeds", type=int, nargs="+", default=list(DEFAULT_FRESH_SEEDS))
    pc.add_argument("--case-timeout", type=float, default=300.0)
    pc.add_argument("--catalog", type=Path, default=None)
    pc.add_argument("--arm", choices=("A", "B"), default=None)
    pc.add_argument("--require-all-settled-ok", action="store_true", default=False)
    pc.add_argument("--out", type=Path, default=None)
    return ap


def main(argv: Sequence[str] | None = None) -> int:
    ap = build_arg_parser()
    args = ap.parse_args(argv)
    try:
        if args.cmd == "gate3":
            payload = run_gate3_parameterized_probes(
                ext_path=args.ext,
                ext_path_b=args.ext_b,
                cases=args.cases,
                seeds=args.seeds,
                case_timeout=args.case_timeout,
                catalog_path=args.catalog,
            )
            _emit_output(payload, args.out)
            return 0 if payload["gate3_passed"] else 1
        if args.cmd == "gate5":
            payload = verify_gate5_parity_partition(
                args.report,
                baseline_report=args.baseline,
                catalog_path=args.catalog,
                arm=args.arm,
                require_all_settled_ok=args.require_all_settled_ok,
            )
            _emit_output(payload, args.out)
            return 0 if payload["gate5_passed"] else 1

        g3 = run_gate3_parameterized_probes(
            ext_path=args.ext,
            ext_path_b=args.ext_b,
            cases=args.cases,
            seeds=args.seeds,
            case_timeout=args.case_timeout,
            catalog_path=args.catalog,
        )
        g5 = verify_gate5_parity_partition(
            args.report,
            baseline_report=args.baseline,
            catalog_path=args.catalog,
            arm=args.arm,
            require_all_settled_ok=args.require_all_settled_ok,
        )
        combined = {
            "gen_gates_3_5_passed": bool(g3["gate3_passed"] and g5["gate5_passed"]),
            "gate3": g3,
            "gate5": g5,
        }
        _emit_output(combined, args.out)
        return 0 if combined["gen_gates_3_5_passed"] else 1
    except (ValueError, FileNotFoundError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
