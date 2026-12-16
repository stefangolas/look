"""Session-3 black-box build123d/OCP sealed_dump.v1 generator for BRepBench.

Runs inside the isolated Session-3 verifier environment
(``/home/solab/.venvs/look-ocp-verifier-313`` on ``titanix``). Evaluates each
case in an isolated subprocess (one boolean per process per
``docs/CORRECTNESS_SWEEP_PROPOSAL.md`` §6.1), extracts black-box B-rep facts
(volume, area, bounding box, topological counts, validity), and emits both
core capability strata and category-sharded / held-out ``sealed_dump.v1``
bundles.

Zero runtime coupling to ``look`` or ``door.py``.
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from typing import Any, Iterable, Mapping, Sequence

REPO_ROOT = Path(__file__).resolve().parents[3]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.brepbench.cases import (  # noqa: E402
    BREPBENCH_CASES,
    CAPABILITY_IMPLEMENTED_STRATA,
    CASES_BY_ID,
    get_catalog_case,
    iter_catalog_cases,
    resolve_params,
)
from tools.brepbench.categories import (  # noqa: E402
    ALL_CATEGORIES,
    list_authored_categories,
)


def _held_out_probe_specs() -> list[tuple[str, str, str, dict[str, float]]]:
    """Build deterministic ``default + boundary + BREP_BENCH_SEED=0..2`` probes without clamping."""
    specs: list[tuple[str, str, str, dict[str, float]]] = []

    legacy_boundaries: dict[str, list[tuple[str, dict[str, float]]]] = {
        "boolean/bored-block-param": [
            (
                "boundary_low",
                {"length": 12.0, "width": 12.0, "height": 8.0, "bore_radius": 1.0, "bore_depth": 1.5},
            ),
            (
                "boundary_high",
                {"length": 80.0, "width": 80.0, "height": 50.0, "bore_radius": 4.5, "bore_depth": 6.5},
            ),
        ],
        "fillet/box-edge-param": [
            ("boundary_low", {"length": 10.0, "width": 10.0, "height": 4.0, "radius": 0.25}),
            ("boundary_high", {"length": 80.0, "width": 80.0, "height": 50.0, "radius": 3.5}),
        ],
        "shell/box-open-param": [
            ("boundary_low", {"length": 10.0, "width": 10.0, "height": 6.0, "thickness": 0.25}),
            ("boundary_high", {"length": 80.0, "width": 80.0, "height": 50.0, "thickness": 2.0}),
        ],
        "chamfer/sector-rim-distance-angle": [
            (
                "boundary_low",
                {
                    "outer_radius": 8.0,
                    "inner_radius": 2.0,
                    "height": 4.0,
                    "sweep_deg": 20.0,
                    "distance": 0.2,
                    "angle_deg": 10.0,
                },
            ),
            (
                "boundary_high",
                {
                    "outer_radius": 50.0,
                    "inner_radius": 7.0,
                    "height": 30.0,
                    "sweep_deg": 270.0,
                    "distance": 3.0,
                    "angle_deg": 75.0,
                },
            ),
        ],
        "offset/blind-bored-block-grown": [
            (
                "boundary_low",
                {
                    "length": 12.0,
                    "width": 12.0,
                    "height": 8.0,
                    "bore_radius": 1.0,
                    "bore_depth": 1.5,
                    "offset_amount": 0.25,
                },
            ),
            (
                "boundary_high",
                {
                    "length": 80.0,
                    "width": 80.0,
                    "height": 50.0,
                    "bore_radius": 4.5,
                    "bore_depth": 6.5,
                    "offset_amount": 4.0,
                },
            ),
        ],
    }

    for cid, b_list in legacy_boundaries.items():
        case = CASES_BY_ID[cid]
        specs.append(("legacy", cid, "default", resolve_params(case, env={})))
        for tag, b_params in b_list:
            specs.append(("legacy", cid, tag, dict(b_params)))
        for seed in (0, 1, 2):
            specs.append(("legacy", cid, f"seed_{seed}", resolve_params(case, env={"BREP_BENCH_SEED": str(seed)})))

    catalog_boundaries: dict[str, list[tuple[str, dict[str, float]]]] = {
        "chamfer/sector-rim-distance-angle": [
            ("boundary_low", {"radius": 5.0, "half_angle": 20.0, "distance": 0.5, "angle": 15.0}),
            ("boundary_high", {"radius": 20.0, "half_angle": 60.0, "distance": 4.0, "angle": 55.0}),
        ],
        "offset/blind-bored-block-grown": [
            (
                "boundary_low",
                {
                    "length": 20.0,
                    "width": 20.0,
                    "height": 10.0,
                    "fillet": 0.0,
                    "diameter": 6.0,
                    "depth": 8.0,
                    "growth": 0.25,
                },
            ),
            (
                "boundary_high",
                {
                    "length": 24.0,
                    "width": 18.0,
                    "height": 12.0,
                    "fillet": 0.0,
                    "diameter": 8.0,
                    "depth": 6.0,
                    "growth": 3.5,
                },
            ),
        ],
    }

    for cid, b_list in catalog_boundaries.items():
        case = get_catalog_case(cid)
        specs.append(("catalog", cid, "default", resolve_params(case, env={})))
        for tag, b_params in b_list:
            specs.append(("catalog", cid, tag, dict(b_params)))
        for seed in (0, 1, 2):
            specs.append(("catalog", cid, f"seed_{seed}", resolve_params(case, env={"BREP_BENCH_SEED": str(seed)})))

    return specs


def _load_case_for_source(case_id: str, source: str) -> Any:
    if source == "catalog":
        return get_catalog_case(case_id)
    if source == "legacy":
        return CASES_BY_ID[case_id]
    raise ValueError(f"Unsupported case source {source!r}")


def _eval_one_case_blackbox(
    case_id: str,
    params_json: str | None = None,
    *,
    source: str = "legacy",
) -> dict[str, Any]:
    """Evaluate a single case via public ``build123d`` black-box geometry queries."""
    import build123d as bd  # type: ignore[import-not-found]

    case = _load_case_for_source(case_id, source)
    overrides = json.loads(params_json) if params_json else None
    params = resolve_params(case, overrides=overrides)
    try:
        shape = case.builder(bd, params)
        if not hasattr(shape, "volume") and hasattr(shape, "__iter__"):
            items = list(shape)
            if not items:
                return {
                    "status": "refused",
                    "source": source,
                    "case_id": case_id,
                    "stratum": case.stratum,
                    "error_type": "EmptyShapeList",
                    "reason": "build123d returned empty ShapeList",
                }
            shape = items[0] if len(items) == 1 else bd.Compound(items)
    except Exception as exc:  # noqa: BLE001
        return {
            "status": "refused",
            "source": source,
            "case_id": case_id,
            "stratum": case.stratum,
            "error_type": type(exc).__name__,
            "reason": str(exc),
        }

    solids = list(shape.solids()) if hasattr(shape, "solids") else [shape]
    if not solids:
        solids = [shape]

    vol = float(shape.volume)
    area = float(shape.area)
    if not (math.isfinite(vol) and math.isfinite(area)):
        return {
            "status": "refused",
            "source": source,
            "case_id": case_id,
            "stratum": case.stratum,
            "error_type": "NonFiniteFacts",
            "reason": f"Non-finite volume={vol!r} or area={area!r}",
        }
    bb = shape.bounding_box()
    bbox = [
        float(bb.min.X),
        float(bb.min.Y),
        float(bb.min.Z),
        float(bb.max.X),
        float(bb.max.Y),
        float(bb.max.Z),
    ]
    if not all(math.isfinite(c) for c in bbox):
        return {
            "status": "refused",
            "source": source,
            "case_id": case_id,
            "stratum": case.stratum,
            "error_type": "NonFiniteBBox",
            "reason": f"Non-finite bbox={bbox!r}",
        }
    face_list = list(shape.faces())
    faces = len(face_list)
    edges = len(list(shape.edges()))
    vertices = len(list(shape.vertices())) if hasattr(shape, "vertices") else 0
    shells = len(list(shape.shells())) if hasattr(shape, "shells") else len(solids)
    components = len(solids)
    euler = int(vertices - edges + faces)
    raw_valid = getattr(shape, "is_valid", True)
    valid = bool(raw_valid() if callable(raw_valid) else raw_valid)
    is_polyhedral = (
        bool(face_list)
        and all("PLANE" in str(getattr(f, "geom_type", "")).upper() for f in face_list)
        and all(len(list(f.wires())) == 1 for f in face_list if hasattr(f, "wires"))
    )
    return {
        "status": "ok",
        "source": source,
        "case_id": case_id,
        "stratum": case.stratum,
        "params": params,
        "continuous": [vol, area, *bbox],
        "topology": [
            1 if valid else 0,
            faces,
            faces,
            edges,
            shells,
            components,
            euler,
            euler,
            0,
            0,
            0,
            0,
        ],
        "vertices": vertices,
        "is_polyhedral": is_polyhedral,
    }


def _cache_key(source: str, case_id: str, params: Mapping[str, float] | None = None) -> str:
    p_json = json.dumps(dict(params or {}), sort_keys=True, separators=(",", ":"))
    return f"{source}:{case_id}:{p_json}"


def _load_resume_cache(resume_path: Path | None) -> dict[str, dict[str, Any]]:
    cache: dict[str, dict[str, Any]] = {}
    if resume_path is None or not resume_path.is_file():
        return cache
    for line in resume_path.read_text(encoding="utf-8").splitlines():
        raw = line.strip()
        if not raw:
            continue
        try:
            row = json.loads(raw)
        except json.JSONDecodeError:
            continue
        key = row.get("cache_key")
        if isinstance(key, str) and row.get("status") in ("ok", "refused"):
            cache[key] = row
    return cache


def _append_resume_cache(resume_path: Path | None, cache_key: str, rec: Mapping[str, Any]) -> None:
    if resume_path is None:
        return
    resume_path.parent.mkdir(parents=True, exist_ok=True)
    payload = dict(rec)
    payload["cache_key"] = cache_key
    with resume_path.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(payload, sort_keys=True, separators=(",", ":")) + "\n")
        fh.flush()


def _run_case_subprocess(
    case_id: str,
    params: Mapping[str, float] | None = None,
    *,
    source: str = "legacy",
    timeout_s: float = 120.0,
) -> dict[str, Any]:
    cmd = [sys.executable, str(Path(__file__).resolve()), "--single-case", case_id, "--source", source]
    if params:
        cmd.extend(["--params-json", json.dumps(dict(params), sort_keys=True)])
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout_s, check=False)
    except subprocess.TimeoutExpired:
        return {
            "status": "error",
            "source": source,
            "case_id": case_id,
            "error_type": "TimeoutExpired",
            "reason": f"Subprocess exceeded {timeout_s}s",
        }
    lines = [ln.strip() for ln in proc.stdout.splitlines() if ln.strip()]
    if proc.returncode != 0 or not lines:
        return {
            "status": "error",
            "source": source,
            "case_id": case_id,
            "returncode": proc.returncode,
            "stderr": proc.stderr[-500:],
        }
    return json.loads(lines[-1])


def _eval_with_cache(
    *,
    source: str,
    case_id: str,
    params: Mapping[str, float] | None,
    cache: dict[str, dict[str, Any]],
    resume_path: Path | None,
) -> dict[str, Any]:
    key = _cache_key(source, case_id, params)
    if key in cache:
        return dict(cache[key])
    rec = _run_case_subprocess(case_id, params=params, source=source)
    if rec.get("status") in ("ok", "refused"):
        cache[key] = rec
        _append_resume_cache(resume_path, key, rec)
    return rec


def _load_exclusions(exclude_json: Path | None) -> tuple[set[str], set[tuple[str, str, str]]]:
    if exclude_json is None or not exclude_json.is_file():
        return set(), set()
    raw = json.loads(exclude_json.read_text(encoding="utf-8"))
    excluded_cases = {str(x) for x in raw.get("exclude_cases", ())}
    excluded_probes = {
        (str(row["source"]), str(row["case_id"]), str(row["probe_tag"]))
        for row in raw.get("exclude_probes", ())
    }
    return excluded_cases, excluded_probes


def generate_sealed_dump(
    out_dir: Path,
    *,
    strata: Sequence[str] | None = None,
    categories: Sequence[str] | None = None,
    all_authored: bool = False,
    include_core: bool | None = None,
    include_held_out: bool | None = None,
    include_per_case: bool = False,
    resume_path: Path | None = None,
    exclude_json: Path | None = None,
    producer_run_id: str = "look-sealed-brepbench-ocp-v1",
) -> dict[str, Any]:
    from bathos.parity.npy_stdlib import RawArray  # type: ignore[import-not-found]
    from bathos.parity.sealed_dump_writer import sealed_dump_arm, write_sealed_dump  # type: ignore[import-not-found]
    from bathos.parity.store import ParityStore  # type: ignore[import-not-found]

    selected_categories: list[str] = []
    if all_authored:
        selected_categories = list_authored_categories()
    elif categories:
        seen_cats: set[str] = set()
        for cat in categories:
            if cat not in ALL_CATEGORIES:
                raise ValueError(f"Unknown BRepBench category {cat!r}")
            if cat not in seen_cats:
                seen_cats.add(cat)
                selected_categories.append(cat)

    run_core = (not selected_categories and include_held_out is not True) if include_core is None else bool(include_core)
    run_held_out = bool(all_authored) if include_held_out is None else bool(include_held_out)

    cache = _load_resume_cache(resume_path)
    excluded_cases, excluded_probes = _load_exclusions(exclude_json)

    per_case_records: dict[str, dict[str, Any]] = {}
    category_records: dict[str, dict[str, dict[str, Any]]] = {}
    held_out_records: list[dict[str, Any]] = []

    stratum_rows_cont: dict[str, list[list[float]]] = {}
    stratum_rows_topo: dict[str, list[list[int]]] = {}
    stratum_case_order: dict[str, list[str]] = {}
    stratum_param_order: dict[str, list[dict[str, Any]]] = {}
    dump_cases: dict[str, dict[str, Any]] = {}

    if run_core:
        wanted = set(strata) if strata else set(CAPABILITY_IMPLEMENTED_STRATA)
        selected = [c for c in BREPBENCH_CASES if c.stratum in wanted or c.topology_exact]
        for case in selected:
            rec = _eval_with_cache(
                source="legacy",
                case_id=case.case_id,
                params=None,
                cache=cache,
                resume_path=resume_path,
            )
            per_case_records[case.case_id] = rec
            if rec.get("status") != "ok":
                if case.expected_outcome == "ok":
                    raise RuntimeError(f"Session-3 oracle failed for expected-ok case {case.case_id}: {rec}")
                continue
            stratum_rows_cont.setdefault(case.stratum, []).append(rec["continuous"])
            stratum_case_order.setdefault(case.stratum, []).append(case.case_id)
            if case.topology_exact:
                poly_stratum = (
                    "brepbench_primitives_polyhedral"
                    if case.stratum == "brepbench_primitives"
                    else "brepbench_boolean_polyhedral"
                )
                stratum_rows_topo.setdefault(poly_stratum, []).append(rec["topology"])
                stratum_case_order.setdefault(poly_stratum, []).append(case.case_id)

            safe_cid = case.case_id.replace("/", "__")
            dump_cases[safe_cid] = {
                "facts_continuous": RawArray.from_sequence([rec["continuous"]], dtype="<f8"),
                "facts_scalar": RawArray.from_sequence([rec["continuous"][:2]], dtype="<f8"),
                "facts_bbox": RawArray.from_sequence([rec["continuous"][2:]], dtype="<f8"),
                "facts_topology": RawArray.from_sequence([rec["topology"]], dtype="<i8"),
            }

    for cat in selected_categories:
        cat_stratum = f"brepbench_cat_{cat}"
        cat_poly_stratum = f"brepbench_cat_{cat}_polyhedral"
        cat_recs: dict[str, dict[str, Any]] = {}
        for row in iter_catalog_cases(category=cat):
            cid = str(row["case_id"])
            rec = _eval_with_cache(
                source="catalog",
                case_id=cid,
                params=None,
                cache=cache,
                resume_path=resume_path,
            )
            cat_recs[cid] = rec
            if rec.get("status") != "ok" or cid in excluded_cases:
                continue
            stratum_rows_cont.setdefault(cat_stratum, []).append(rec["continuous"])
            stratum_case_order.setdefault(cat_stratum, []).append(cid)
            if rec.get("is_polyhedral"):
                stratum_rows_topo.setdefault(cat_poly_stratum, []).append(rec["topology"])
                stratum_case_order.setdefault(cat_poly_stratum, []).append(cid)
            if include_per_case:
                safe_cid = f"cat__{cid.replace('/', '__')}"
                dump_cases[safe_cid] = {
                    "facts_continuous": RawArray.from_sequence([rec["continuous"]], dtype="<f8"),
                    "facts_scalar": RawArray.from_sequence([rec["continuous"][:2]], dtype="<f8"),
                    "facts_bbox": RawArray.from_sequence([rec["continuous"][2:]], dtype="<f8"),
                    "facts_topology": RawArray.from_sequence([rec["topology"]], dtype="<i8"),
                }
        category_records[cat] = cat_recs

    if run_held_out:
        ho_stratum = "brepbench_held_out_probes"
        for source, cid, probe_tag, params in _held_out_probe_specs():
            rec = _eval_with_cache(
                source=source,
                case_id=cid,
                params=params,
                cache=cache,
                resume_path=resume_path,
            )
            ho_entry = {
                "source": source,
                "case_id": cid,
                "probe_tag": probe_tag,
                "params": params,
                "record": rec,
            }
            held_out_records.append(ho_entry)
            if rec.get("status") != "ok" or (source, cid, probe_tag) in excluded_probes:
                continue
            stratum_rows_cont.setdefault(ho_stratum, []).append(rec["continuous"])
            stratum_case_order.setdefault(ho_stratum, []).append(f"{source}:{cid}:{probe_tag}")
            stratum_param_order.setdefault(ho_stratum, []).append(
                {
                    "source": source,
                    "case_id": cid,
                    "probe_tag": probe_tag,
                    "params": dict(params),
                }
            )

    for s_name, rows in sorted(stratum_rows_cont.items()):
        dump_cases[s_name] = {
            "facts_continuous": RawArray.from_sequence(rows, dtype="<f8"),
            "facts_scalar": RawArray.from_sequence([r[:2] for r in rows], dtype="<f8"),
            "facts_bbox": RawArray.from_sequence([r[2:] for r in rows], dtype="<f8"),
        }
    for s_name, rows in sorted(stratum_rows_topo.items()):
        dump_cases[s_name] = {
            "facts_topology": RawArray.from_sequence(rows, dtype="<i8"),
        }

    if not dump_cases:
        raise RuntimeError("No valid black-box oracle cases succeeded")

    out_dir.mkdir(parents=True, exist_ok=True)
    tmp_store_dir = Path(tempfile.mkdtemp(prefix="ocp_sealed_store_"))
    try:
        store = ParityStore(tmp_store_dir)
        with sealed_dump_arm("reference", frameworks=("other",)) as arm:
            pass
        metadata: dict[str, Any] = {
            "source": "session3_blackbox_ocp",
            "stratum_case_order": stratum_case_order,
        }
        if stratum_param_order:
            metadata["stratum_param_order"] = stratum_param_order
        res = write_sealed_dump(
            store=store,
            upstream_repo="https://github.com/bmander/brep-bench",
            upstream_commit="session3-ocp-0.1.9",
            producer_script=Path(__file__).resolve(),
            cases=dump_cases,
            producer_run_id=producer_run_id,
            frameworks=("other",),
            arm_runtimes={"reference": arm},
            out_dir=out_dir,
            metadata=metadata,
        )
    finally:
        shutil.rmtree(tmp_store_dir, ignore_errors=True)

    summary_payload: dict[str, Any] = dict(per_case_records)
    if category_records:
        summary_payload["_categories"] = category_records
    if held_out_records:
        summary_payload["_held_out_probes"] = held_out_records
    summary_path = out_dir / "session3_records.json"
    summary_path.write_text(json.dumps(summary_payload, indent=2, sort_keys=True) + "\n", encoding="utf-8")

    cat_summary = {
        cat: {
            "total": len(recs),
            "ok": sum(1 for r in recs.values() if r.get("status") == "ok"),
            "refused": sum(1 for r in recs.values() if r.get("status") == "refused"),
            "error": sum(1 for r in recs.values() if r.get("status") not in ("ok", "refused")),
        }
        for cat, recs in sorted(category_records.items())
    }
    return {
        "dump_sha256": res.dump_sha256,
        "manifest_path": str(res.manifest_path),
        "cases_ok": sum(1 for r in per_case_records.values() if r.get("status") == "ok"),
        "cases_total": len(per_case_records),
        "categories": cat_summary,
        "held_out_ok": sum(1 for h in held_out_records if h["record"].get("status") == "ok"),
        "held_out_total": len(held_out_records),
        "stratum_case_order": stratum_case_order,
        "stratum_param_order": stratum_param_order,
    }


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Session-3 black-box OCP/build123d sealed_dump.v1 generator")
    ap.add_argument("--single-case", default=None, help="Evaluate one case_id in this process")
    ap.add_argument("--source", choices=("legacy", "catalog"), default="legacy", help="Case registry for --single-case")
    ap.add_argument("--params-json", default=None, help="JSON parameter override for --single-case")
    ap.add_argument("--out-dir", type=Path, default=None, help="Output directory for sealed_dump.v1")
    ap.add_argument("--stratum", action="append", default=None, help="Filter core strata to generate")
    ap.add_argument("--category", action="append", default=None, help="Category shard to evaluate from catalog_612")
    ap.add_argument("--all-authored", action="store_true", help="Evaluate all 23 authored categories and held-out probes")
    ap.add_argument("--include-core", action=argparse.BooleanOptionalAction, default=None, help="Include legacy 38 core strata")
    ap.add_argument("--include-held-out", action=argparse.BooleanOptionalAction, default=None, help="Include brepbench_held_out_probes")
    ap.add_argument("--include-per-case", action="store_true", help="Also write individual per-case .npz files for catalog cases")
    ap.add_argument("--resume", type=Path, default=None, help="Incremental JSONL cache path for resumable subprocess runs")
    ap.add_argument("--exclude-json", type=Path, default=None, help="Optional JSON of excluded case_ids/probes for stacked bundles")
    args = ap.parse_args(argv)

    if args.single_case is not None:
        print(json.dumps(_eval_one_case_blackbox(args.single_case, args.params_json, source=args.source), sort_keys=True))
        return 0
    if args.out_dir is None:
        ap.error("--out-dir is required unless --single-case is given")
    out = generate_sealed_dump(
        args.out_dir.resolve(),
        strata=args.stratum,
        categories=args.category,
        all_authored=args.all_authored,
        include_core=args.include_core,
        include_held_out=args.include_held_out,
        include_per_case=args.include_per_case,
        resume_path=args.resume.resolve() if args.resume else None,
        exclude_json=args.exclude_json.resolve() if args.exclude_json else None,
    )
    print(json.dumps(out, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
