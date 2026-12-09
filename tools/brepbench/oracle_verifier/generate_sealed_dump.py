"""Session-3 black-box build123d/OCP sealed_dump.v1 generator for BRepBench.

Runs inside the isolated Session-3 verifier environment
(``/home/solab/.venvs/look-ocp-verifier-313`` on ``titanix``). Evaluates each
case in an isolated subprocess (one boolean per process per
``docs/CORRECTNESS_SWEEP_PROPOSAL.md`` §6.1), extracts black-box B-rep facts
(volume, area, bounding box, topological counts, validity), and emits both
per-case and capability-stratum-stacked ``sealed_dump.v1`` bundles.

Zero runtime coupling to ``look`` or ``door.py``.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from typing import Any, Mapping, Sequence

REPO_ROOT = Path(__file__).resolve().parents[3]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.brepbench.cases import (  # noqa: E402
    CAPABILITY_IMPLEMENTED_STRATA,
    CAPABILITY_POLYHEDRAL_TOPOLOGY_STRATA,
    BREPBENCH_CASES,
    CASES_BY_ID,
    resolve_params,
)


def _eval_one_case_blackbox(case_id: str, params_json: str | None = None) -> dict[str, Any]:
    """Evaluate a single case via public ``build123d`` black-box geometry queries."""
    import build123d as bd  # type: ignore[import-not-found]

    case = CASES_BY_ID[case_id]
    overrides = json.loads(params_json) if params_json else None
    params = resolve_params(case, overrides=overrides)
    try:
        shape = case.builder(bd, params)
        if not hasattr(shape, "volume") and hasattr(shape, "__iter__"):
            items = list(shape)
            if not items:
                return {
                    "status": "refused",
                    "case_id": case_id,
                    "stratum": case.stratum,
                    "error_type": "EmptyShapeList",
                    "reason": "build123d returned empty ShapeList",
                }
            shape = items[0] if len(items) == 1 else bd.Compound(items)
    except Exception as exc:  # noqa: BLE001
        return {
            "status": "refused",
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
    bb = shape.bounding_box()
    bbox = [
        float(bb.min.X),
        float(bb.min.Y),
        float(bb.min.Z),
        float(bb.max.X),
        float(bb.max.Y),
        float(bb.max.Z),
    ]
    faces = len(list(shape.faces()))
    edges = len(list(shape.edges()))
    vertices = len(list(shape.vertices())) if hasattr(shape, "vertices") else 0
    shells = len(list(shape.shells())) if hasattr(shape, "shells") else len(solids)
    components = len(solids)
    euler = int(vertices - edges + faces)
    raw_valid = getattr(shape, "is_valid", True)
    valid = bool(raw_valid() if callable(raw_valid) else raw_valid)
    return {
        "status": "ok",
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
    }


def _run_case_subprocess(case_id: str, params: Mapping[str, float] | None = None, timeout_s: float = 120.0) -> dict[str, Any]:
    cmd = [sys.executable, str(Path(__file__).resolve()), "--single-case", case_id]
    if params:
        cmd.extend(["--params-json", json.dumps(dict(params), sort_keys=True)])
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout_s, check=False)
    lines = [ln.strip() for ln in proc.stdout.splitlines() if ln.strip()]
    if proc.returncode != 0 or not lines:
        return {
            "status": "error",
            "case_id": case_id,
            "returncode": proc.returncode,
            "stderr": proc.stderr[-500:],
        }
    return json.loads(lines[-1])


def generate_sealed_dump(
    out_dir: Path,
    *,
    strata: Sequence[str] | None = None,
    producer_run_id: str = "look-sealed-brepbench-ocp-v1",
) -> dict[str, Any]:
    from bathos.parity.npy_stdlib import RawArray  # type: ignore[import-not-found]
    from bathos.parity.sealed_dump_writer import sealed_dump_arm, write_sealed_dump  # type: ignore[import-not-found]
    from bathos.parity.store import ParityStore  # type: ignore[import-not-found]

    wanted = set(strata) if strata else set(CAPABILITY_IMPLEMENTED_STRATA)
    selected = [c for c in BREPBENCH_CASES if c.stratum in wanted or c.topology_exact]

    per_case_records: dict[str, dict[str, Any]] = {}
    stratum_rows_cont: dict[str, list[list[float]]] = {}
    stratum_rows_topo: dict[str, list[list[int]]] = {}
    stratum_case_order: dict[str, list[str]] = {}

    for case in selected:
        rec = _run_case_subprocess(case.case_id)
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

    dump_cases: dict[str, dict[str, Any]] = {}
    for cid, rec in sorted(per_case_records.items()):
        if rec.get("status") != "ok":
            continue
        safe_cid = cid.replace("/", "__")
        dump_cases[safe_cid] = {
            "facts_continuous": RawArray.from_sequence([rec["continuous"]], dtype="<f8"),
            "facts_scalar": RawArray.from_sequence([rec["continuous"][:2]], dtype="<f8"),
            "facts_bbox": RawArray.from_sequence([rec["continuous"][2:]], dtype="<f8"),
            "facts_topology": RawArray.from_sequence([rec["topology"]], dtype="<i8"),
        }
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
        raise RuntimeError(f"No valid black-box oracle cases succeeded: {per_case_records}")

    out_dir.mkdir(parents=True, exist_ok=True)
    tmp_store_dir = Path(tempfile.mkdtemp(prefix="ocp_sealed_store_"))
    try:
        store = ParityStore(tmp_store_dir)
        with sealed_dump_arm("reference", frameworks=("other",)) as arm:
            pass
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
            metadata={
                "source": "session3_blackbox_ocp",
                "stratum_case_order": stratum_case_order,
            },
        )
    finally:
        shutil.rmtree(tmp_store_dir, ignore_errors=True)

    summary_path = out_dir / "session3_records.json"
    summary_path.write_text(json.dumps(per_case_records, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return {
        "dump_sha256": res.dump_sha256,
        "manifest_path": str(res.manifest_path),
        "cases_ok": sum(1 for r in per_case_records.values() if r.get("status") == "ok"),
        "cases_total": len(per_case_records),
        "stratum_case_order": stratum_case_order,
        "per_case_records": per_case_records,
    }


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Session-3 black-box OCP/build123d sealed_dump.v1 generator")
    ap.add_argument("--single-case", default=None, help="Evaluate one case_id in this process")
    ap.add_argument("--params-json", default=None, help="JSON parameter override for --single-case")
    ap.add_argument("--out-dir", type=Path, default=None, help="Output directory for sealed_dump.v1")
    ap.add_argument("--stratum", action="append", default=None, help="Filter strata to generate")
    args = ap.parse_args(argv)

    if args.single_case is not None:
        print(json.dumps(_eval_one_case_blackbox(args.single_case, args.params_json), sort_keys=True))
        return 0
    if args.out_dir is None:
        ap.error("--out-dir is required unless --single-case is given")
    out = generate_sealed_dump(args.out_dir.resolve(), strata=args.stratum)
    print(json.dumps(out, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
