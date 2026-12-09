"""BRepBench runner for ``truck123d`` via ``corpus/ttc/door.py``.

Usage:
  python tools/brepbench/run.py run CASE OUT.stl [OUT.step] [--ext /path/to/truck123d.so]
  python tools/brepbench/run.py batch [--ext /path/to/truck123d.so] [--stratum ...] [--dump-dir ...]

Contract:
- Aliases ``corpus/ttc/door.py`` as ``build123d`` (``ENGINE="truck"``).
- Extracts exact facts from ``truck123d.bd_realize_facts`` (refusing any
  ``exact_available != True`` faceted fallback).
- Emits mesh via ``truck123d.bd_realize_glb`` and converts the GLB triangle
  soup into binary STL at ``OUT.stl``, checking closedness and mesh volume.
- Last stdout line is compact JSON:
  ``{"status":"ok","volume":...,"area":...,...}`` or
  ``{"status":"refused","refusal_class":...,"reason":...}``.
- Arbitrary-range parameterized cases read ``BREP_BENCH_PARAMS`` and
  ``BREP_BENCH_SEED`` without hardcoding public probe values.
"""

from __future__ import annotations

import argparse
from collections import Counter
import importlib.util
import json
import math
import os
from pathlib import Path
import struct
import sys
import tempfile
from typing import Any, Mapping, Sequence

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.brepbench.cases import (  # noqa: E402
    ALL_BREPBENCH_STRATA,
    BREPBENCH_CASES,
    CASES_BY_ID,
    BRepBenchCase,
    cases_for_prefix,
    cases_for_stratum,
    resolve_params,
)

GLB_MAGIC = 0x46546C67
CHUNK_JSON = 0x4E4F534A
CHUNK_BIN = 0x004E4942


def _load_truck123d(ext_path: Path | str | None = None) -> Any:
    if ext_path is not None:
        so_path = Path(ext_path).resolve()
        if not so_path.is_file():
            raise FileNotFoundError(f"truck123d extension not found at {so_path}")
        spec = importlib.util.spec_from_file_location("truck123d", so_path)
        if spec is None or spec.loader is None:
            raise ImportError(f"Cannot build import spec for {so_path}")
        mod = importlib.util.module_from_spec(spec)
        sys.modules["truck123d"] = mod
        spec.loader.exec_module(mod)
        return mod
    import truck123d  # type: ignore[import-not-found]

    return truck123d


def _install_door(ext_path: Path | str | None = None) -> tuple[Any, Any, Any]:
    mod = _load_truck123d(ext_path)
    ttc_dir = str(REPO_ROOT / "corpus" / "ttc")
    if ttc_dir not in sys.path:
        sys.path.insert(0, ttc_dir)
    import door  # type: ignore[import-not-found]

    door.ENGINE = "truck"
    bd = door.install_truck_alias()
    sys.modules["build123d"] = bd
    return mod, door, bd


def _mat4_transform_point(m: Sequence[float], p: tuple[float, float, float]) -> tuple[float, float, float]:
    # glTF node matrices are column-major 4x4.
    x, y, z = p
    return (
        m[0] * x + m[4] * y + m[8] * z + m[12],
        m[1] * x + m[5] * y + m[9] * z + m[13],
        m[2] * x + m[6] * y + m[10] * z + m[14],
    )


def _mat4_mul(a: Sequence[float], b: Sequence[float]) -> list[float]:
    out = [0.0] * 16
    for col in range(4):
        for row in range(4):
            out[col * 4 + row] = sum(a[k * 4 + row] * b[col * 4 + k] for k in range(4))
    return out


def _read_glb_triangles(glb_path: Path) -> list[tuple[tuple[float, float, float], tuple[float, float, float], tuple[float, float, float]]]:
    data = glb_path.read_bytes()
    if len(data) < 12:
        raise ValueError(f"GLB too short: {glb_path}")
    magic, version, total_len = struct.unpack_from("<III", data, 0)
    if magic != GLB_MAGIC or version != 2 or total_len > len(data):
        raise ValueError(f"Invalid GLB header in {glb_path}")
    offset = 12
    gltf: dict[str, Any] | None = None
    bin_blob = b""
    while offset + 8 <= len(data):
        chunk_len, chunk_type = struct.unpack_from("<II", data, offset)
        offset += 8
        chunk = data[offset : offset + chunk_len]
        offset += chunk_len
        if chunk_type == CHUNK_JSON:
            gltf = json.loads(chunk.decode("utf-8"))
        elif chunk_type == CHUNK_BIN:
            bin_blob = chunk
    if gltf is None:
        raise ValueError(f"GLB missing JSON chunk: {glb_path}")

    buffer_views = gltf.get("bufferViews", [])
    accessors = gltf.get("accessors", [])
    meshes = gltf.get("meshes", [])
    nodes = gltf.get("nodes", [])

    def read_accessor(acc_idx: int) -> list[Any]:
        acc = accessors[acc_idx]
        bv = buffer_views[acc["bufferView"]]
        base = int(bv.get("byteOffset", 0)) + int(acc.get("byteOffset", 0))
        count = int(acc["count"])
        ctype = int(acc["componentType"])
        atype = acc["type"]
        ncomp = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[atype]
        fmt_char = {5126: "f", 5125: "I", 5123: "H"}[ctype]
        elem_size = struct.calcsize(f"<{ncomp}{fmt_char}")
        stride = int(bv.get("byteStride") or elem_size)
        vals = []
        for i in range(count):
            tup = struct.unpack_from(f"<{ncomp}{fmt_char}", bin_blob, base + i * stride)
            vals.append(tup[0] if ncomp == 1 else tup)
        return vals

    ident = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
    world_mats: dict[int, list[float]] = {}

    def walk(node_idx: int, parent_mat: list[float]) -> None:
        node = nodes[node_idx]
        local = node.get("matrix", ident)
        cur = _mat4_mul(parent_mat, local)
        world_mats[node_idx] = cur
        for child_idx in node.get("children", ()):
            walk(int(child_idx), cur)

    scenes = gltf.get("scenes", [])
    if scenes:
        for root_idx in scenes[gltf.get("scene", 0)].get("nodes", ()):
            walk(int(root_idx), ident)
    else:
        for idx in range(len(nodes)):
            if idx not in world_mats:
                walk(idx, ident)

    tris: list[tuple[tuple[float, float, float], tuple[float, float, float], tuple[float, float, float]]] = []
    for node_idx, node in enumerate(nodes):
        if "mesh" not in node:
            continue
        mat = world_mats.get(node_idx, ident)
        mesh = meshes[int(node["mesh"])]
        for prim in mesh.get("primitives", ()):
            pos_acc = prim["attributes"]["POSITION"]
            positions = [
                _mat4_transform_point(mat, (float(p[0]), float(p[1]), float(p[2])))
                for p in read_accessor(int(pos_acc))
            ]
            if "indices" in prim:
                indices = [int(x) for x in read_accessor(int(prim["indices"]))]
            else:
                indices = list(range(len(positions)))
            for i in range(0, len(indices), 3):
                tris.append((positions[indices[i]], positions[indices[i + 1]], positions[indices[i + 2]]))
    return tris


def _write_binary_stl(
    stl_path: Path,
    tris: Sequence[tuple[tuple[float, float, float], tuple[float, float, float], tuple[float, float, float]]],
) -> dict[str, Any]:
    stl_path.parent.mkdir(parents=True, exist_ok=True)
    header = b"look truck123d BRepBench binary STL".ljust(80, b"\x00")
    vol6 = 0.0
    directed_edges: Counter[tuple[tuple[float, float, float], tuple[float, float, float]]] = Counter()
    with stl_path.open("wb") as fh:
        fh.write(header)
        fh.write(struct.pack("<I", len(tris)))
        for a, b, c in tris:
            ux, uy, uz = b[0] - a[0], b[1] - a[1], b[2] - a[2]
            vx, vy, vz = c[0] - a[0], c[1] - a[1], c[2] - a[2]
            nx = uy * vz - uz * vy
            ny = uz * vx - ux * vz
            nz = ux * vy - uy * vx
            nlen = math.sqrt(nx * nx + ny * ny + nz * nz)
            if nlen > 0.0:
                nx, ny, nz = nx / nlen, ny / nlen, nz / nlen
            fh.write(struct.pack("<3f3f3f3fH", nx, ny, nz, *a, *b, *c, 0))
            vol6 += (
                a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
            )
            qa = (round(a[0], 6), round(a[1], 6), round(a[2], 6))
            qb = (round(b[0], 6), round(b[1], 6), round(b[2], 6))
            qc = (round(c[0], 6), round(c[1], 6), round(c[2], 6))
            directed_edges[(qa, qb)] += 1
            directed_edges[(qb, qc)] += 1
            directed_edges[(qc, qa)] += 1
    closed = bool(tris) and all(directed_edges[(u, v)] == directed_edges[(v, u)] == 1 for (u, v) in directed_edges)
    return {
        "mesh_triangles": len(tris),
        "mesh_closed": closed,
        "mesh_volume": vol6 / 6.0,
    }


def _classify_exception(mod: Any, exc: BaseException) -> tuple[str, str]:
    refused_cls = getattr(mod, "Refused", None)
    unresolved_cls = getattr(mod, "Unresolved", None)
    if (refused_cls is not None and isinstance(exc, refused_cls)) or (
        unresolved_cls is not None and isinstance(exc, unresolved_cls)
    ):
        return "refused", type(exc).__name__
    if isinstance(exc, NotImplementedError):
        return "refused", "RefusalUnsupported"
    return "error", type(exc).__name__


def run_case(
    case_id: str,
    out_stl: Path,
    *,
    out_step: Path | None = None,
    ext_path: Path | str | None = None,
    params_overrides: Mapping[str, Any] | None = None,
    env: Mapping[str, str] | None = None,
    door_ctx: tuple[Any, Any, Any] | None = None,
) -> dict[str, Any]:
    if case_id not in CASES_BY_ID:
        return {
            "status": "refused",
            "case": case_id,
            "refusal_class": "RefusalUnsupported",
            "reason": f"No BRepBench case implementation for {case_id!r}",
        }
    case = CASES_BY_ID[case_id]
    mod, door, bd = door_ctx if door_ctx is not None else _install_door(ext_path)
    params = resolve_params(case, overrides=params_overrides, env=env)
    try:
        obj = case.builder(bd, params)
        if case.is_solid_grow_shrink:
            return {
                "status": "refused",
                "case": case.case_id,
                "stratum": case.stratum,
                "params": params,
                "refusal_class": "RefusalUnsupported",
                "reason": "solid_grow_shrink_offset is refused_by_design (shell_rewrite computes hollow shell, not solid grow/shrink)",
            }
        tree_json = json.dumps(door._kernel_node(obj._node()), sort_keys=True, separators=(",", ":"))
        facts = json.loads(mod.bd_realize_facts(tree_json))
        if not facts.get("ok", False):
            return {
                "status": "refused",
                "case": case.case_id,
                "stratum": case.stratum,
                "refusal_class": "RefusalInconclusive",
                "reason": str(facts.get("reason") or "bd_realize_facts returned ok=false"),
            }
        if facts.get("exact_available") is not True:
            return {
                "status": "refused",
                "case": case.case_id,
                "stratum": case.stratum,
                "refusal_class": "RefusalFacetedFallback",
                "reason": "exact_available is not True; faceted fallback forbidden",
            }
        with tempfile.TemporaryDirectory(prefix="brepbench_glb_") as td:
            glb_path = Path(td) / "out.glb"
            mod.bd_realize_glb(tree_json, str(glb_path))
            tris = _read_glb_triangles(glb_path)
        mesh_info = _write_binary_stl(out_stl, tris)
        step_info: dict[str, Any] | None = None
        if out_step is not None:
            bd_realize_step = getattr(mod, "bd_realize_step", None)
            if bd_realize_step is None:
                return {
                    "status": "refused",
                    "case": case.case_id,
                    "stratum": case.stratum,
                    "params": params,
                    "refusal_class": "RefusalUnsupported",
                    "reason": "truck123d module does not expose bd_realize_step",
                }
            out_step.parent.mkdir(parents=True, exist_ok=True)
            step_info = json.loads(bd_realize_step(tree_json, str(out_step)))
        out_payload: dict[str, Any] = {
            "status": "ok",
            "case": case.case_id,
            "stratum": case.stratum,
            "params": params,
            "volume": float(facts["volume"]),
            "area": float(facts["area"]),
            "bbox": facts["bbox"],
            "exact_available": True,
            "topology": {
                "valid": bool(facts["valid"]),
                "faces": int(facts["faces"]),
                "logical_faces": int(facts["logical_faces"]),
                "edges": int(facts["edges"]),
                "shells": int(facts["shells"]),
                "components": int(facts["components"]),
                "euler_characteristic": int(facts["euler_characteristic"]),
                "normalized_euler_characteristic": int(facts["normalized_euler_characteristic"]),
                "open_edges": int(facts["open_edges"]),
                "nonmanifold_edges": int(facts["nonmanifold_edges"]),
                "pinch_vertices": int(facts["pinch_vertices"]),
                "irregular_vertex_links": int(facts["irregular_vertex_links"]),
            },
            **mesh_info,
        }
        if step_info is not None and out_step is not None:
            out_payload["step_path"] = str(out_step)
            out_payload["step"] = step_info
        return out_payload
    except Exception as exc:  # noqa: BLE001
        status, cls_name = _classify_exception(mod, exc)
        return {
            "status": status,
            "case": case.case_id,
            "stratum": case.stratum,
            "params": params,
            "refusal_class": cls_name,
            "reason": str(exc),
        }


def run_batch(
    *,
    ext_path: Path | str | None = None,
    strata: Sequence[str] | None = None,
    prefix: str | None = None,
    dump_dir: Path | None = None,
) -> dict[str, Any]:
    ctx = _install_door(ext_path)
    selected: list[BRepBenchCase]
    if strata:
        wanted = set(strata)
        selected = [c for c in BREPBENCH_CASES if c.stratum in wanted]
    elif prefix:
        selected = cases_for_prefix(prefix)
    else:
        selected = list(BREPBENCH_CASES)

    dump_arrays: dict[str, Any] | None = None
    dump_meta: dict[str, Any] | None = None
    if dump_dir is not None:
        from bathos.parity.sealed_dump import load_sealed_dump_arrays  # type: ignore[import-not-found]
        from bathos.parity.store import ParityStore  # type: ignore[import-not-found]

        # Support direct directory containing sealed_dump.manifest.json + *.npz
        manifest_file = dump_dir / "sealed_dump.manifest.json"
        if manifest_file.is_file():
            import numpy as np  # type: ignore[import-not-found]

            dump_meta = json.loads(manifest_file.read_text(encoding="utf-8"))
            dump_arrays = {}
            for cname, cinfo in dump_meta.get("cases", {}).items():
                npz_path = dump_dir / cinfo["bundle_filename"]
                with np.load(npz_path) as zf:
                    for mname in cinfo.get("members", {}):
                        dump_arrays[f"{cname}/{mname}"] = zf[f"{mname}.npy"]

    rows: list[dict[str, Any]] = []
    by_stratum: dict[str, dict[str, int]] = {}
    with tempfile.TemporaryDirectory(prefix="brepbench_batch_") as td:
        td_path = Path(td)
        for idx, case in enumerate(selected):
            res = run_case(case.case_id, td_path / f"case_{idx}.stl", ext_path=ext_path, door_ctx=ctx)
            res["expected_outcome"] = case.expected_outcome
            if dump_arrays is not None and res["status"] == "ok":
                ref_key = f"{case.case_id.replace('/', '__')}/facts_continuous"
                if ref_key in dump_arrays:
                    ref_vec = dump_arrays[ref_key][0]
                    ref_vol, ref_area = float(ref_vec[0]), float(ref_vec[1])
                    vol_rel = abs(res["volume"] - ref_vol) / max(abs(ref_vol), 1e-12)
                    area_rel = abs(res["area"] - ref_area) / max(abs(ref_area), 1e-12)
                    res["ref_volume"] = ref_vol
                    res["ref_area"] = ref_area
                    res["vol_rel_err"] = vol_rel
                    res["area_rel_err"] = area_rel
                    res["within_1e6"] = vol_rel <= 1e-6 and area_rel <= 1e-6
            rows.append(res)
            bucket = by_stratum.setdefault(case.stratum, {"total": 0, "ok": 0, "refused": 0, "error": 0})
            bucket["total"] += 1
            bucket[res["status"]] = bucket.get(res["status"], 0) + 1

    return {
        "total": len(rows),
        "by_stratum": by_stratum,
        "results": rows,
    }


def main(argv: Sequence[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="truck123d BRepBench runner")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_run = sub.add_parser("run", help="Run one BRepBench case: run CASE OUT.stl [OUT.step]")
    p_run.add_argument("case")
    p_run.add_argument("out_stl", type=Path)
    p_run.add_argument("out_step", type=Path, nargs="?", default=None)
    p_run.add_argument("--ext", type=Path, default=None)

    p_batch = sub.add_parser("batch", help="Run all or filtered BRepBench capability strata")
    p_batch.add_argument("--ext", type=Path, default=None)
    p_batch.add_argument("--stratum", action="append", default=None)
    p_batch.add_argument("--prefix", default=None)
    p_batch.add_argument("--dump-dir", type=Path, default=None)

    args = ap.parse_args(argv)
    if args.cmd == "run":
        out = run_case(args.case, args.out_stl, out_step=args.out_step, ext_path=args.ext)
        print(json.dumps(out, sort_keys=True))
        return 0 if out["status"] in ("ok", "refused") else 2
    out = run_batch(ext_path=args.ext, strata=args.stratum, prefix=args.prefix, dump_dir=args.dump_dir)
    print(json.dumps(out, indent=2, sort_keys=True))
    has_errors = any(r["status"] == "error" for r in out["results"])
    return 1 if has_errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
