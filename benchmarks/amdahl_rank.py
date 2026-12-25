#!/usr/bin/env python3
"""Spec 2 v3 §5 ``look.bth.bench.v1`` JSONL converter and Amdahl ceiling ranker.

Supports:
1. Converting ``tools/brepbench/run.py batch`` JSON (or case-result JSON/JSONL)
   into canonical ``look.bth.bench.v1`` sample JSONL compatible with
   ``benchmarks/brepbench_ab.py --summarize-only``.
2. Ranking per-stage optimization targets by Amdahl's Law ceiling speedup
   (``1 / (1 - f_stage)``), plus slowest bottleneck cases and per-stratum
   wall-time / peak-RSS / grade summaries.

Usage:
  python benchmarks/amdahl_rank.py convert batch.json -o samples.jsonl [--arm A]
  python benchmarks/amdahl_rank.py rank samples.jsonl [--arm A] [--top 10] [--json]
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import statistics
import sys
from typing import Any, Mapping, Sequence

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from benchmarks.brepbench_ab import (  # noqa: E402
    GRADE_RANK,
    ProvenanceInfo,
    SCHEMA_VERSION,
    _build_sample_row,
    _sha256_file,
    collect_provenance,
    infer_cargo_profile_from_path,
    normalize_grade,
    percentile,
    sample_host_metrics,
)


def _load_raw_records(input_path: Path) -> list[dict[str, Any]]:
    """Load records from ``run.py batch`` JSON, a JSON list, or JSONL."""
    text = input_path.read_text(encoding="utf-8")
    stripped = text.strip()
    if not stripped:
        return []
    if stripped[0] == "{":
        try:
            obj = json.loads(stripped)
        except json.JSONDecodeError:
            obj = None
        if isinstance(obj, dict):
            if isinstance(obj.get("results"), list):
                return [dict(r) for r in obj["results"] if isinstance(r, Mapping)]
            return [obj]
    if stripped[0] == "[":
        arr = json.loads(stripped)
        if not isinstance(arr, list):
            raise ValueError(f"{input_path}: expected JSON array")
        return [dict(r) for r in arr if isinstance(r, Mapping)]

    rows: list[dict[str, Any]] = []
    for lineno, line in enumerate(text.splitlines(), start=1):
        ln = line.strip()
        if not ln:
            continue
        item = json.loads(ln)
        if not isinstance(item, Mapping):
            raise ValueError(f"{input_path}:{lineno}: expected JSON object")
        rows.append(dict(item))
    return rows


def convert_run_results_to_bth_samples(
    records: Sequence[Mapping[str, Any]],
    *,
    arm: str = "A",
    pair_idx: int = 0,
    warmup: bool = False,
    tier: str = "2",
    run_tag: str = "brepbench-batch",
    jobs: int = 1,
    subprocess_per_case: bool = True,
    realize_cache: bool = True,
    stage_timing: bool | None = None,
    cargo_profile: str | None = None,
    so_path: Path | None = None,
    provenance: ProvenanceInfo | None = None,
    loadavg_1m: float | None = None,
    free_mem_gb: float | None = None,
) -> list[dict[str, Any]]:
    """Convert ``tools/brepbench/run.py`` result dicts into ``look.bth.bench.v1`` rows."""
    prov = provenance if provenance is not None else collect_provenance()
    if loadavg_1m is None or free_mem_gb is None:
        sampled_load, sampled_mem = sample_host_metrics()
        resolved_load = sampled_load if loadavg_1m is None else float(loadavg_1m)
        resolved_mem = sampled_mem if free_mem_gb is None else float(free_mem_gb)
    else:
        resolved_load = float(loadavg_1m)
        resolved_mem = float(free_mem_gb)

    bin_sha = _sha256_file(so_path)
    resolved_prof = cargo_profile or infer_cargo_profile_from_path(so_path) or "release"
    run_mode = "uncontended" if jobs == 1 else "contended"
    has_stages = any(
        isinstance(rec.get("stages_ms"), Mapping) and bool(rec.get("stages_ms"))
        for rec in records
    )
    resolved_timing = has_stages if stage_timing is None else bool(stage_timing)

    out: list[dict[str, Any]] = []
    for rec in records:
        if rec.get("schema") == SCHEMA_VERSION:
            row = dict(rec)
            row["grade"] = normalize_grade(row.get("grade"))
            out.append(row)
            continue

        case_id = str(rec.get("case_id") or rec.get("case") or "")
        if not case_id:
            raise ValueError(f"Record missing 'case' / 'case_id': {rec!r}")
        row = _build_sample_row(
            raw=rec,
            run_tag=run_tag,
            arm=arm,
            pair_idx=pair_idx,
            warmup=warmup,
            tier=tier,
            case_id=case_id,
            run_mode=run_mode,
            jobs=jobs,
            subprocess_per_case=subprocess_per_case,
            realize_cache=realize_cache,
            stage_timing=resolved_timing,
            cargo_profile=resolved_prof,
            binary_sha256=bin_sha,
            prov=prov,
            loadavg_1m=resolved_load,
            free_mem_gb=resolved_mem,
        )
        out.append(row)
    return out


def convert_file_to_bth_jsonl(
    input_path: Path,
    output_path: Path,
    **kwargs: Any,
) -> list[dict[str, Any]]:
    """Read ``input_path``, convert to ``look.bth.bench.v1``, and write JSONL."""
    records = _load_raw_records(input_path)
    samples = convert_run_results_to_bth_samples(records, **kwargs)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    with output_path.open("w", encoding="utf-8") as fh:
        for row in samples:
            fh.write(json.dumps(row, sort_keys=True, separators=(",", ":")) + "\n")
    return samples


def load_bench_samples(
    input_path: Path,
    **convert_kwargs: Any,
) -> list[dict[str, Any]]:
    """Load ``look.bth.bench.v1`` samples from JSONL or ``run.py batch`` JSON."""
    records = _load_raw_records(input_path)
    if not records:
        return []
    if all(r.get("schema") == SCHEMA_VERSION for r in records):
        out: list[dict[str, Any]] = []
        for r in records:
            row = dict(r)
            row["grade"] = normalize_grade(row.get("grade"))
            out.append(row)
        return out
    return convert_run_results_to_bth_samples(records, **convert_kwargs)


def _worst_grade(grades: Sequence[str | None]) -> str | None:
    best_grade: str | None = None
    best_rank = 999
    for raw in grades:
        canon = normalize_grade(raw)
        if canon is None:
            continue
        rank = GRADE_RANK.get(canon, -1)
        if best_grade is None or rank < best_rank:
            best_grade = canon
            best_rank = rank
    return best_grade


def _case_wall_ms(row: Mapping[str, Any]) -> float:
    wall = row.get("wall_ms")
    if isinstance(wall, (int, float)) and not isinstance(wall, bool) and math.isfinite(float(wall)):
        return max(0.0, float(wall))
    elapsed = row.get("elapsed_s")
    if isinstance(elapsed, (int, float)) and not isinstance(elapsed, bool) and math.isfinite(float(elapsed)):
        return max(0.0, float(elapsed) * 1000.0)
    return 0.0


def rank_amdahl_ceilings(
    samples: Sequence[Mapping[str, Any]],
    *,
    arm: str | None = None,
    include_warmup: bool = False,
    status_filter: str | None = None,
    top_n: int = 10,
) -> dict[str, Any]:
    """Compute per-stage Amdahl ceiling speedups and top bottleneck cases.

    Repeated pairs for the same ``(arm, case_id)`` are aggregated by median
    ``wall_ms`` and median per-stage ``stages_ms`` so cases with more pairs are
    never overweighted.
    """
    filtered = [
        r for r in samples if include_warmup or not bool(r.get("warmup", False))
    ]
    if status_filter is not None:
        filtered = [r for r in filtered if str(r.get("status")) == status_filter]

    available_arms = sorted({str(r.get("arm") or "") for r in filtered if r.get("arm") is not None})
    selected_arm: str | None = arm
    if selected_arm is None:
        if "A" in available_arms and "B" in available_arms:
            selected_arm = "A"
        elif len(available_arms) == 1:
            selected_arm = available_arms[0]
    if selected_arm is not None and selected_arm != "all":
        filtered = [r for r in filtered if str(r.get("arm") or "") == selected_arm]

    grouped: dict[tuple[str, str], list[Mapping[str, Any]]] = {}
    for r in filtered:
        cid = str(r.get("case_id") or r.get("case") or "")
        if not cid:
            continue
        r_arm = str(r.get("arm") or "")
        grouped.setdefault((r_arm, cid), []).append(r)

    case_rows: list[dict[str, Any]] = []
    status_counts = {"ok": 0, "refused": 0, "error": 0}
    grade_counts: dict[str, int] = {"Certified": 0, "Snapped": 0, "FloatDecided": 0, "ungraded": 0}

    for (r_arm, cid), group in sorted(grouped.items()):
        walls = [_case_wall_ms(r) for r in group]
        med_wall = float(statistics.median(walls)) if walls else 0.0

        stage_lists: dict[str, list[float]] = {}
        for r in group:
            st_map = r.get("stages_ms")
            if isinstance(st_map, Mapping):
                for sname, sval in st_map.items():
                    if isinstance(sval, (int, float)) and not isinstance(sval, bool) and math.isfinite(float(sval)):
                        stage_lists.setdefault(str(sname), []).append(max(0.0, float(sval)))
        med_stages: dict[str, float] = {
            sname: round(float(statistics.median(vals)), 3)
            for sname, vals in sorted(stage_lists.items())
            if vals
        }

        rss_vals = [
            int(r["peak_rss_bytes"])
            for r in group
            if isinstance(r.get("peak_rss_bytes"), (int, float))
            and not isinstance(r.get("peak_rss_bytes"), bool)
            and int(r["peak_rss_bytes"]) > 0
        ]
        peak_rss = max(rss_vals) if rss_vals else 0

        statuses = [str(r.get("status") or "error") for r in group]
        rep_status = "error" if "error" in statuses else ("refused" if "refused" in statuses else "ok")
        status_counts[rep_status] = status_counts.get(rep_status, 0) + 1

        grade = _worst_grade([normalize_grade(r.get("grade")) for r in group])
        if grade is None:
            grade_counts["ungraded"] += 1
        else:
            grade_counts[grade] = grade_counts.get(grade, 0) + 1

        dom_stage = ""
        dom_ms = 0.0
        if med_stages:
            dom_stage, dom_ms = max(med_stages.items(), key=lambda kv: (kv[1], kv[0]))

        case_rows.append(
            {
                "arm": r_arm,
                "case_id": cid,
                "stratum": str(group[0].get("stratum") or cid.split("/")[0]),
                "status": rep_status,
                "grade": grade,
                "wall_ms": round(med_wall, 3),
                "peak_rss_bytes": peak_rss,
                "dominant_stage": dom_stage,
                "dominant_stage_ms": dom_ms,
                "stages_ms": med_stages,
                "samples": len(group),
            }
        )

    total_wall_ms = sum(c["wall_ms"] for c in case_rows)
    stage_entries: dict[str, list[tuple[str, float, float]]] = {}
    for c in case_rows:
        for sname, sms in c["stages_ms"].items():
            if sms > 0.0:
                stage_entries.setdefault(sname, []).append((c["case_id"], sms, c["wall_ms"]))

    ranked_stages: list[dict[str, Any]] = []
    for sname, entries in stage_entries.items():
        vals = [e[1] for e in entries]
        stage_total = sum(vals)
        raw_frac = stage_total / total_wall_ms if total_wall_ms > 0.0 else 0.0
        clamped = min(max(raw_frac, 0.0), 1.0 - 1.0e-9)
        ceiling = 1.0 / (1.0 - clamped)
        s2x = 1.0 / ((1.0 - clamped) + clamped / 2.0)
        s10x = 1.0 / ((1.0 - clamped) + clamped / 10.0)
        top_contributors = [
            {
                "case_id": cid,
                "stage_ms": round(sms, 3),
                "wall_ms": round(wms, 3),
                "share_of_stage": round(sms / stage_total, 6) if stage_total > 0.0 else 0.0,
            }
            for cid, sms, wms in sorted(entries, key=lambda x: (-x[1], x[0]))[: max(1, top_n)]
        ]
        ranked_stages.append(
            {
                "stage": sname,
                "case_count": len(vals),
                "total_ms": round(stage_total, 3),
                "mean_ms": round(stage_total / len(vals), 3),
                "p50_ms": round(percentile(vals, 50.0), 3),
                "p95_ms": round(percentile(vals, 95.0), 3),
                "max_ms": round(max(vals), 3),
                "wall_fraction": round(raw_frac, 6),
                "amdahl_ceiling_speedup": round(ceiling, 4),
                "speedup_at_2x": round(s2x, 4),
                "speedup_at_10x": round(s10x, 4),
                "top_cases": top_contributors,
            }
        )

    ranked_stages.sort(key=lambda s: (-s["amdahl_ceiling_speedup"], -s["total_ms"], s["stage"]))

    sorted_cases = sorted(case_rows, key=lambda c: (-c["wall_ms"], c["case_id"]))
    top_cases: list[dict[str, Any]] = []
    cum_wall = 0.0
    for c in sorted_cases[: max(1, top_n)]:
        cum_wall += c["wall_ms"]
        top_cases.append(
            {
                **c,
                "wall_fraction": round(c["wall_ms"] / total_wall_ms, 6) if total_wall_ms > 0.0 else 0.0,
                "cum_wall_fraction": round(cum_wall / total_wall_ms, 6) if total_wall_ms > 0.0 else 0.0,
            }
        )

    by_stratum: dict[str, dict[str, Any]] = {}
    for c in case_rows:
        bucket = by_stratum.setdefault(
            c["stratum"],
            {
                "cases": 0,
                "ok": 0,
                "refused": 0,
                "error": 0,
                "total_wall_ms": 0.0,
                "max_peak_rss_bytes": 0,
            },
        )
        bucket["cases"] += 1
        bucket[c["status"]] = bucket.get(c["status"], 0) + 1
        bucket["total_wall_ms"] += c["wall_ms"]
        bucket["max_peak_rss_bytes"] = max(bucket["max_peak_rss_bytes"], c["peak_rss_bytes"])
    for bucket in by_stratum.values():
        bucket["wall_fraction"] = (
            round(bucket["total_wall_ms"] / total_wall_ms, 6) if total_wall_ms > 0.0 else 0.0
        )
        bucket["total_wall_ms"] = round(bucket["total_wall_ms"], 3)

    wall_vals = [c["wall_ms"] for c in case_rows]
    rss_all = [float(c["peak_rss_bytes"]) for c in case_rows if c["peak_rss_bytes"] > 0]
    stage_timing_cases = sum(1 for c in case_rows if c["stages_ms"])

    return {
        "schema": SCHEMA_VERSION,
        "arm": selected_arm or "all",
        "available_arms": available_arms,
        "total_cases": len(case_rows),
        "stage_timing_cases": stage_timing_cases,
        "status_counts": status_counts,
        "grade_counts": grade_counts,
        "total_wall_ms": round(total_wall_ms, 3),
        "p50_wall_ms": round(percentile(wall_vals, 50.0), 3),
        "p95_wall_ms": round(percentile(wall_vals, 95.0), 3),
        "max_wall_ms": round(max(wall_vals) if wall_vals else 0.0, 3),
        "max_peak_rss_bytes": int(max(rss_all)) if rss_all else 0,
        "median_peak_rss_bytes": int(round(percentile(rss_all, 50.0))) if rss_all else 0,
        "stages": ranked_stages,
        "top_cases": top_cases,
        "by_stratum": by_stratum,
    }


def format_amdahl_report(report: Mapping[str, Any], *, top_n: int = 10) -> str:
    """Render an Amdahl ceiling ranking report as concise plain text."""
    lines = [
        f"Amdahl Stage Ranking (arm={report['arm']}, cases={report['total_cases']}, "
        f"timed={report['stage_timing_cases']}, total_wall={report['total_wall_ms']:.1f}ms, "
        f"max_rss={report['max_peak_rss_bytes'] / (1024 * 1024):.1f}MiB)",
        "",
        "Stage                          Cases    Total(ms)   Share    Ceiling    2x     10x",
        "-" * 82,
    ]
    for st in report.get("stages", [])[:top_n]:
        lines.append(
            f"{st['stage']:<30} {st['case_count']:>5} {st['total_ms']:>11.1f} "
            f"{st['wall_fraction'] * 100:>6.2f}% {st['amdahl_ceiling_speedup']:>9.2f}x "
            f"{st['speedup_at_2x']:>5.2f}x {st['speedup_at_10x']:>6.2f}x"
        )
    lines.extend(["", "Top Cases                      Stratum       Wall(ms)   Share   Dominant Stage"])
    lines.append("-" * 82)
    for tc in report.get("top_cases", [])[:top_n]:
        lines.append(
            f"{tc['case_id']:<30} {tc['stratum']:<13} {tc['wall_ms']:>8.1f} "
            f"{tc['wall_fraction'] * 100:>6.2f}% {tc['dominant_stage'] or '-'}"
        )
    return "\n".join(lines)


def build_arg_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(
        description="look.bth.bench.v1 JSONL converter and Amdahl ceiling ranker"
    )
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_conv = sub.add_parser(
        "convert",
        help="Convert run.py batch JSON (or JSONL) into look.bth.bench.v1 JSONL",
    )
    p_conv.add_argument("input", type=Path)
    p_conv.add_argument("-o", "--output", type=Path, required=True)
    p_conv.add_argument("--arm", default="A")
    p_conv.add_argument("--pair-idx", type=int, default=0)
    p_conv.add_argument("--tier", default="2")
    p_conv.add_argument("--run-tag", default="brepbench-batch")
    p_conv.add_argument("--jobs", type=int, default=1)
    p_conv.add_argument("--cargo-profile", choices=("release", "quick"), default=None)
    p_conv.add_argument("--so", type=Path, default=None)

    p_rank = sub.add_parser(
        "rank",
        help="Rank optimization targets by Amdahl ceiling speedup from samples.jsonl or batch.json",
    )
    p_rank.add_argument("input", type=Path)
    p_rank.add_argument("--arm", default=None, help="Arm to rank ('A', 'B', or 'all')")
    p_rank.add_argument("--status", default=None, help="Optional status filter (ok/refused/error)")
    p_rank.add_argument("--include-warmup", action="store_true")
    p_rank.add_argument("--top", type=int, default=10)
    p_rank.add_argument("--json", action="store_true")
    p_rank.add_argument("-o", "--output", type=Path, default=None)

    return ap


def main(argv: Sequence[str] | None = None) -> int:
    ap = build_arg_parser()
    args = ap.parse_args(argv)
    if args.cmd == "convert":
        samples = convert_file_to_bth_jsonl(
            args.input,
            args.output,
            arm=args.arm,
            pair_idx=args.pair_idx,
            tier=args.tier,
            run_tag=args.run_tag,
            jobs=args.jobs,
            cargo_profile=args.cargo_profile,
            so_path=args.so,
        )
        print(json.dumps({"written": len(samples), "output": str(args.output), "schema": SCHEMA_VERSION}))
        return 0

    samples = load_bench_samples(args.input)
    report = rank_amdahl_ceilings(
        samples,
        arm=args.arm,
        include_warmup=args.include_warmup,
        status_filter=args.status,
        top_n=args.top,
    )
    if args.output is not None:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
    else:
        print(format_amdahl_report(report, top_n=args.top))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
