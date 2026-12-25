"""BRepBench runner for ``truck123d`` via ``corpus/ttc/door.py``.

Usage:
  python tools/brepbench/run.py CASE OUT.stl [OUT.step] [--ext /path/to/truck123d.so] [--verify-step]
  python tools/brepbench/run.py run CASE OUT.stl [OUT.step] [--ext /path/to/truck123d.so] [--verify-step]
  python tools/brepbench/run.py batch [--ext /path/to/truck123d.so] [--stratum ...] [--dump-dir ...] [--verify-step]

Contract:
- Aliases ``corpus/ttc/door.py`` as ``build123d`` (``ENGINE="truck"``).
- Extracts exact facts from ``truck123d.bd_realize_facts`` (refusing any
  ``exact_available != True`` faceted fallback).
- Emits mesh via ``truck123d.bd_realize_glb`` with scale-aware deflection and
  converts the GLB into binary STL at ``OUT.stl``, enforcing indexed GLB
  manifoldness, scale-relative STL closedness, and ``2e-2`` mesh volume agreement.
- Exports and validates ``OUT.step`` via ``truck123d.bd_realize_step`` when
  requested (plus round-trip checks under ``--verify-step``).
- Removes stale/partial ``OUT.stl`` and ``OUT.step`` on any refusal.
- Last stdout line is compact single-line JSON:
  ``{"status":"ok","volume":...,"area":...,...}`` or
  ``{"status":"refused","refusal_class":...,"reason":...}``.
- Arbitrary-range parameterized cases read ``BREP_BENCH_PARAMS`` and
  ``BREP_BENCH_SEED`` without hardcoding public probe values.
"""

from __future__ import annotations

import argparse
from collections import Counter
import concurrent.futures
import gzip
import importlib.util
import json
import math
import os
from pathlib import Path
import re
import resource
import struct
import subprocess
import sys
import tempfile
import time
from typing import Any, Mapping, Sequence

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.brepbench.cases import (  # noqa: E402
    ALL_BREPBENCH_STRATA,
    BREPBENCH_CASES,
    CATALOG_612,
    BRepBenchCase,
    cases_for_prefix,
    cases_for_stratum,
    get_case,
    get_catalog_case,
    resolve_params,
)
from tools.brepbench.categories.integration import (  # noqa: E402
    STEP_FIXTURE_FILES,
    StepFixture,
    resolve_step_fixture_path,
)

GLB_MAGIC = 0x46546C67
CHUNK_JSON = 0x4E4F534A
CHUNK_BIN = 0x004E4942
MESH_VOLUME_REL_TOL = 2.0e-2
STEP_SCALAR_REL_TOL = 1.0e-12
_TIMING_LINE_RE = re.compile(
    r"^TIMING\s+(\S+)\s+([0-9]+(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?)s(?:\s|$)"
)
_STEP_READER_ATTRS = (
    "bd_inspect_step",
    "bd_read_step",
    "bd_verify_step",
    "bd_step_facts",
)
_CANONICAL_GRADES: dict[str, str] = {
    "certified": "Certified",
    "snapped": "Snapped",
    "floatdecided": "FloatDecided",
    "float_decided": "FloatDecided",
}


def normalize_grade(grade: Any) -> str | None:
    if not isinstance(grade, str):
        return None
    stripped = grade.strip()
    if not stripped:
        return None
    return _CANONICAL_GRADES.get(stripped.lower(), stripped)


def _percentile(values: Sequence[float], q: float) -> float:
    if not values:
        return 0.0
    xs = sorted(float(v) for v in values)
    if len(xs) == 1:
        return xs[0]
    pos = (q / 100.0) * (len(xs) - 1)
    lo = int(math.floor(pos))
    hi = int(math.ceil(pos))
    if lo == hi:
        return xs[lo]
    frac = pos - lo
    return xs[lo] * (1.0 - frac) + xs[hi] * frac


def _peak_rss_bytes_from_ru(ru: resource.struct_rusage) -> int:
    rss_mult = 1 if sys.platform == "darwin" else 1024
    return int(ru.ru_maxrss * rss_mult)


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


def _bbox_diag(bbox: Any) -> float:
    if not isinstance(bbox, Sequence) or len(bbox) != 2:
        raise ValueError(f"Invalid bbox structure: {bbox!r}")
    lo, hi = bbox[0], bbox[1]
    if not isinstance(lo, Sequence) or not isinstance(hi, Sequence) or len(lo) < 3 or len(hi) < 3:
        raise ValueError(f"Invalid bbox bounds: {bbox!r}")
    dx = float(hi[0]) - float(lo[0])
    dy = float(hi[1]) - float(lo[1])
    dz = float(hi[2]) - float(lo[2])
    diag = math.sqrt(dx * dx + dy * dy + dz * dz)
    if not math.isfinite(diag):
        raise ValueError(f"Non-finite bbox diagonal from {bbox!r}")
    return diag


def _scale_aware_deflection(bbox_diag: float) -> float:
    return min(0.02, max(1.0e-7, 5.0e-4 * bbox_diag))


def _pack_f32_tuple(p: tuple[float, float, float]) -> tuple[float, float, float]:
    return struct.unpack("<3f", struct.pack("<3f", float(p[0]), float(p[1]), float(p[2])))


def _read_glb_mesh(
    glb_path: Path,
) -> tuple[list[tuple[tuple[float, float, float], tuple[float, float, float], tuple[float, float, float]]], bool]:
    data = glb_path.read_bytes()
    if len(data) < 12:
        raise ValueError(f"GLB too short: {glb_path}")
    magic, version, total_len = struct.unpack_from("<III", data, 0)
    if magic != GLB_MAGIC or version != 2 or total_len < 12 or total_len > len(data):
        raise ValueError(f"Invalid GLB header in {glb_path}")
    offset = 12
    gltf: dict[str, Any] | None = None
    bin_blob = b""
    while offset + 8 <= total_len:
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
        fmt_char = {5126: "f", 5125: "I", 5123: "H", 5121: "B"}[ctype]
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
    vert_id_by_f32: dict[tuple[float, float, float], int] = {}
    glb_edges: Counter[tuple[int, int]] = Counter()
    has_degenerate_tri = False

    for node_idx, node in enumerate(nodes):
        if "mesh" not in node:
            continue
        mat = world_mats.get(node_idx, ident)
        mesh = meshes[int(node["mesh"])]
        for prim in mesh.get("primitives", ()):
            pos_acc = prim["attributes"]["POSITION"]
            positions = [
                _pack_f32_tuple(_mat4_transform_point(mat, (float(p[0]), float(p[1]), float(p[2]))))
                for p in read_accessor(int(pos_acc))
            ]
            local_to_vid = [vert_id_by_f32.setdefault(pos, len(vert_id_by_f32)) for pos in positions]
            if "indices" in prim:
                indices = [int(x) for x in read_accessor(int(prim["indices"]))]
            else:
                indices = list(range(len(positions)))
            if len(indices) % 3 != 0:
                raise ValueError(f"GLB triangle index count not divisible by 3 in {glb_path}")
            for i in range(0, len(indices), 3):
                ia, ib, ic = indices[i], indices[i + 1], indices[i + 2]
                ua, ub, uc = local_to_vid[ia], local_to_vid[ib], local_to_vid[ic]
                if ua == ub or ub == uc or uc == ua:
                    has_degenerate_tri = True
                glb_edges[(ua, ub)] += 1
                glb_edges[(ub, uc)] += 1
                glb_edges[(uc, ua)] += 1
                tris.append((positions[ia], positions[ib], positions[ic]))

    glb_closed = (
        bool(tris)
        and not has_degenerate_tri
        and all(glb_edges[(u, v)] == 1 and glb_edges.get((v, u), 0) == 1 for (u, v) in glb_edges)
    )
    return tris, glb_closed


def _read_glb_triangles(
    glb_path: Path,
) -> list[tuple[tuple[float, float, float], tuple[float, float, float], tuple[float, float, float]]]:
    tris, _ = _read_glb_mesh(glb_path)
    return tris


def _tris_bbox_diag(
    tris: Sequence[tuple[tuple[float, float, float], tuple[float, float, float], tuple[float, float, float]]],
) -> float:
    if not tris:
        return 0.0
    xs = [p[0] for tri in tris for p in tri]
    ys = [p[1] for tri in tris for p in tri]
    zs = [p[2] for tri in tris for p in tri]
    dx = max(xs) - min(xs)
    dy = max(ys) - min(ys)
    dz = max(zs) - min(zs)
    return math.sqrt(dx * dx + dy * dy + dz * dz)


def _write_binary_stl(
    stl_path: Path,
    tris: Sequence[tuple[tuple[float, float, float], tuple[float, float, float], tuple[float, float, float]]],
    *,
    bbox_diag: float | None = None,
    glb_closed: bool | None = None,
) -> dict[str, Any]:
    stl_path.parent.mkdir(parents=True, exist_ok=True)
    header = b"look truck123d BRepBench binary STL".ljust(80, b"\x00")
    diag = _tris_bbox_diag(tris) if bbox_diag is None else float(bbox_diag)
    quant_scale = diag if math.isfinite(diag) and diag > 1.0e-12 else 1.0
    vol6 = 0.0
    directed_edges: Counter[tuple[tuple[float, float, float], tuple[float, float, float]]] = Counter()
    has_degenerate_stl_tri = False

    with stl_path.open("wb") as fh:
        fh.write(header)
        fh.write(struct.pack("<I", len(tris)))
        for a, b, c in tris:
            pa = _pack_f32_tuple(a)
            pb = _pack_f32_tuple(b)
            pc = _pack_f32_tuple(c)
            ux, uy, uz = pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]
            vx, vy, vz = pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]
            nx = uy * vz - uz * vy
            ny = uz * vx - ux * vz
            nz = ux * vy - uy * vx
            nlen = math.sqrt(nx * nx + ny * ny + nz * nz)
            if nlen > 0.0:
                nx, ny, nz = nx / nlen, ny / nlen, nz / nlen
            fh.write(struct.pack("<3f3f3f3fH", nx, ny, nz, *pa, *pb, *pc, 0))
            vol6 += (
                pa[0] * (pb[1] * pc[2] - pb[2] * pc[1])
                + pa[1] * (pb[2] * pc[0] - pb[0] * pc[2])
                + pa[2] * (pb[0] * pc[1] - pb[1] * pc[0])
            )
            qa = (round(pa[0] / quant_scale, 6), round(pa[1] / quant_scale, 6), round(pa[2] / quant_scale, 6))
            qb = (round(pb[0] / quant_scale, 6), round(pb[1] / quant_scale, 6), round(pb[2] / quant_scale, 6))
            qc = (round(pc[0] / quant_scale, 6), round(pc[1] / quant_scale, 6), round(pc[2] / quant_scale, 6))
            if qa == qb or qb == qc or qc == qa:
                has_degenerate_stl_tri = True
            directed_edges[(qa, qb)] += 1
            directed_edges[(qb, qc)] += 1
            directed_edges[(qc, qa)] += 1

    stl_closed = (
        bool(tris)
        and not has_degenerate_stl_tri
        and all(directed_edges[(u, v)] == 1 and directed_edges.get((v, u), 0) == 1 for (u, v) in directed_edges)
    )
    mesh_closed = stl_closed if glb_closed is None else (bool(glb_closed) and stl_closed)
    out: dict[str, Any] = {
        "mesh_triangles": len(tris),
        "mesh_closed": mesh_closed,
        "stl_closed": stl_closed,
        "mesh_volume": vol6 / 6.0,
        "quantization_scale": quant_scale,
    }
    if glb_closed is not None:
        out["glb_closed"] = bool(glb_closed)
    return out


def _cleanup_outputs(out_stl: Path | None, out_step: Path | None) -> None:
    for path in (out_stl, out_step):
        if path is not None:
            try:
                path.unlink(missing_ok=True)
            except OSError:
                pass


def _find_look_bin(look_bin: Path | str | None = None) -> Path | None:
    if look_bin is not None:
        cand = Path(look_bin)
        if not cand.is_file():
            raise FileNotFoundError(f"look binary not found at {cand}")
        return cand
    env_bin = os.environ.get("LOOK_BIN", "").strip()
    if env_bin:
        cand = Path(env_bin)
        if cand.is_file():
            return cand
    for profile in ("release", "quick", "debug"):
        for name in ("look", "look.exe"):
            cand = REPO_ROOT / "target" / profile / name
            if cand.is_file() and os.access(cand, os.X_OK):
                return cand
    return None


def _rel_err(actual: float, expected: float) -> float:
    return abs(actual - expected) / max(abs(expected), 1.0e-12)


def _validate_and_verify_step(
    *,
    mod: Any,
    step_path: Path,
    step_info: Mapping[str, Any],
    facts_volume: float,
    facts_area: float,
    verify_step: bool,
    look_bin: Path | str | None,
) -> tuple[bool, str, str, str | None]:
    """Validate STEP export metadata, Part-21 framing, scalar parity, and optional round-trip."""
    if step_info.get("ok") is not True:
        return False, "RefusalStepInvalid", str(step_info.get("reason") or "bd_realize_step returned ok != true"), None
    byte_count = step_info.get("bytes", 0)
    if not isinstance(byte_count, (int, float)) or int(byte_count) <= 0:
        return False, "RefusalStepInvalid", f"bd_realize_step reported invalid bytes={byte_count!r}", None
    if not step_path.is_file() or step_path.stat().st_size <= 0:
        return False, "RefusalStepInvalid", f"STEP file missing or empty at {step_path}", None

    text = step_path.read_text(encoding="utf-8", errors="replace").strip()
    if not (text.startswith("ISO-10303-21;") and text.endswith("END-ISO-10303-21;")):
        return False, "RefusalStepInvalid", "STEP file missing ISO-10303-21; .. END-ISO-10303-21; framing", None
    if len(text) <= len("ISO-10303-21;END-ISO-10303-21;"):
        return False, "RefusalStepInvalid", "STEP file has empty Part-21 body", None

    try:
        step_vol = float(step_info["volume"])
        step_area = float(step_info["area"])
    except (KeyError, TypeError, ValueError) as exc:
        return False, "RefusalStepInvalid", f"STEP report missing volume/area: {exc}", None
    if not (math.isfinite(step_vol) and math.isfinite(step_area)):
        return False, "RefusalStepInvalid", "STEP report has non-finite volume/area", None

    if _rel_err(step_vol, facts_volume) > STEP_SCALAR_REL_TOL:
        return (
            False,
            "RefusalStepInvalid",
            f"STEP volume {step_vol} differs from facts volume {facts_volume} beyond 1e-12 rel",
            None,
        )
    if _rel_err(step_area, facts_area) > STEP_SCALAR_REL_TOL:
        return (
            False,
            "RefusalStepInvalid",
            f"STEP area {step_area} differs from facts area {facts_area} beyond 1e-12 rel",
            None,
        )

    if not verify_step:
        return True, "", "", None

    # Round-trip structural Part-21 section check.
    header_idx = text.find("HEADER;")
    data_idx = text.find("DATA;")
    endsec_idx = text.rfind("ENDSEC;")
    if header_idx < 0 or data_idx < 0 or endsec_idx < 0 or not (header_idx < data_idx < endsec_idx):
        return False, "RefusalStepInvalid", "STEP file missing ordered HEADER;/DATA;/ENDSEC; sections", None

    # 1. Prefer native truck123d STEP reader if exposed.
    for attr in _STEP_READER_ATTRS:
        reader = getattr(mod, attr, None)
        if not callable(reader):
            continue
        try:
            raw_rep = reader(str(step_path))
            rep = json.loads(raw_rep) if isinstance(raw_rep, str) else dict(raw_rep)
        except Exception as exc:  # noqa: BLE001
            _, cls_name = _classify_exception(mod, exc)
            refusal_cls = cls_name if cls_name.startswith("Refusal") or cls_name == "Unresolved" else "RefusalStepInvalid"
            return False, refusal_cls, f"STEP round-trip reload failed ({attr}): {exc}", None
        if rep.get("ok") is False:
            return False, "RefusalStepInvalid", str(rep.get("reason") or f"{attr} returned ok=false"), None
        if "solids" in rep and int(rep["solids"]) <= 0:
            return False, "RefusalStepInvalid", f"{attr} reported {rep['solids']} solids", None
        if "faces" in rep and int(rep["faces"]) <= 0:
            return False, "RefusalStepInvalid", f"{attr} reported {rep['faces']} faces", None
        if "volume" in rep:
            rv = float(rep["volume"])
            if not math.isfinite(rv) or _rel_err(rv, facts_volume) > STEP_SCALAR_REL_TOL:
                return False, "RefusalStepInvalid", f"STEP reload volume {rv} mismatches {facts_volume}", None
        if "area" in rep:
            ra = float(rep["area"])
            if not math.isfinite(ra) or _rel_err(ra, facts_area) > STEP_SCALAR_REL_TOL:
                return False, "RefusalStepInvalid", f"STEP reload area {ra} mismatches {facts_area}", None
        if "mesh_volume" in rep:
            mv = float(rep["mesh_volume"])
            if not math.isfinite(mv) or _rel_err(mv, facts_volume) > MESH_VOLUME_REL_TOL:
                return False, "RefusalStepInvalid", f"STEP reload mesh_volume {mv} mismatches {facts_volume}", None
        return True, "", "", attr

    # 2. Fall back to `look inspect OUT.step --json` when a look binary is available.
    found_look = _find_look_bin(look_bin)
    if found_look is not None:
        proc = subprocess.run(
            [str(found_look), "inspect", str(step_path), "--json"],
            capture_output=True,
            text=True,
            check=False,
            timeout=60,
        )
        if proc.returncode != 0:
            detail = (proc.stderr or proc.stdout or f"exit={proc.returncode}").strip()
            return False, "RefusalStepInvalid", f"look inspect failed on {step_path}: {detail}", None
        try:
            insp = json.loads(proc.stdout)
        except json.JSONDecodeError as exc:
            return False, "RefusalStepInvalid", f"look inspect emitted invalid JSON: {exc}", None
        if insp.get("status") != "ok":
            return False, "RefusalStepInvalid", f"look inspect status != ok: {insp!r}", None
        stats = insp.get("statistics", {})
        if int(stats.get("triangles", 0)) <= 0:
            return False, "RefusalStepInvalid", f"look inspect reported 0 triangles for {step_path}", None
        bounds = stats.get("bounds")
        if isinstance(bounds, Mapping):
            bmin = bounds.get("min")
            bmax = bounds.get("max")
            if not (
                isinstance(bmin, Sequence)
                and isinstance(bmax, Sequence)
                and len(bmin) >= 3
                and len(bmax) >= 3
                and all(math.isfinite(float(x)) for x in (*bmin[:3], *bmax[:3]))
            ):
                return False, "RefusalStepInvalid", f"look inspect reported non-finite bounds: {bounds!r}", None
        return True, "", "", "look_inspect"

    return True, "", "", "part21_structural"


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


def _run_step_fixture_case(
    *,
    case: BRepBenchCase,
    mod: Any,
    params: dict[str, float],
    fixture_path: Path,
) -> dict[str, Any]:
    bd_import_step = getattr(mod, "bd_import_step", None)
    if not callable(bd_import_step):
        return {
            "status": "refused",
            "case": case.case_id,
            "stratum": case.stratum,
            "params": params,
            "refusal_class": "RefusalUnsupported",
            "reason": "truck123d module does not expose bd_import_step",
        }
    with tempfile.TemporaryDirectory(prefix="brepbench_step_in_") as td:
        if fixture_path.suffix == ".gz":
            step_name = fixture_path.name[:-3] or f"{case.case_id.replace('/', '_')}.step"
            step_in_path = Path(td) / step_name
            step_in_path.write_bytes(gzip.decompress(fixture_path.read_bytes()))
        else:
            step_in_path = fixture_path
        raw_report = bd_import_step(str(step_in_path))
    rep = json.loads(raw_report) if isinstance(raw_report, str) else dict(raw_report)
    if rep.get("ok") is not True:
        return {
            "status": "refused",
            "case": case.case_id,
            "stratum": case.stratum,
            "params": params,
            "refusal_class": "RefusalInconclusive",
            "reason": str(rep.get("reason") or "bd_import_step returned ok != true"),
        }
    if int(rep.get("solids", 0)) <= 0 or int(rep.get("faces", 0)) <= 0:
        return {
            "status": "refused",
            "case": case.case_id,
            "stratum": case.stratum,
            "params": params,
            "refusal_class": "RefusalInconclusive",
            "reason": f"bd_import_step reported solids={rep.get('solids')} faces={rep.get('faces')}",
        }
    volume = float(rep["volume"])
    area = float(rep["area"])
    if not (math.isfinite(volume) and math.isfinite(area)):
        return {
            "status": "refused",
            "case": case.case_id,
            "stratum": case.stratum,
            "params": params,
            "refusal_class": "RefusalInconclusive",
            "reason": f"Non-finite STEP import volume={volume!r} or area={area!r}",
        }
    out_payload: dict[str, Any] = {
        "status": "ok",
        "case": case.case_id,
        "stratum": case.stratum,
        "params": params,
        "volume": volume,
        "area": area,
        "exact_available": True,
        "grade": rep.get("grade"),
        "step_fixture": str(fixture_path),
        "step_import": rep,
        "topology": {
            "valid": True,
            "solids": int(rep.get("solids", 1)),
            "faces": int(rep.get("faces", 0)),
            "edges": int(rep.get("edges", 0)),
            "vertices": int(rep.get("vertices", 0)),
            "ignored_open_shells": int(rep.get("ignored_open_shells", 0)),
        },
    }
    raw_mesh_vol = rep.get("mesh_volume")
    if raw_mesh_vol is not None:
        mesh_volume = float(raw_mesh_vol)
        mesh_vol_rel_err = _rel_err(mesh_volume, volume)
        if not math.isfinite(mesh_volume) or mesh_vol_rel_err > MESH_VOLUME_REL_TOL:
            return {
                "status": "refused",
                "case": case.case_id,
                "stratum": case.stratum,
                "params": params,
                "refusal_class": "RefusalMeshVolumeMismatch",
                "reason": (
                    f"STEP import mesh_volume {mesh_volume} deviates from exact volume {volume} "
                    f"by {mesh_vol_rel_err:.6g} (> {MESH_VOLUME_REL_TOL:.0e})"
                ),
            }
        out_payload["mesh_volume"] = mesh_volume
        out_payload["mesh_volume_rel_err"] = mesh_vol_rel_err
    return out_payload


def _run_case_impl(
    case_id: str,
    out_stl: Path,
    *,
    out_step: Path | None = None,
    ext_path: Path | str | None = None,
    params_overrides: Mapping[str, Any] | None = None,
    env: Mapping[str, str] | None = None,
    door_ctx: tuple[Any, Any, Any] | None = None,
    verify_step: bool = False,
    look_bin: Path | str | None = None,
) -> dict[str, Any]:
    try:
        case = get_case(case_id, prefer_legacy=False)
    except KeyError:
        return {
            "status": "refused",
            "case": case_id,
            "refusal_class": "RefusalUnsupported",
            "reason": f"No BRepBench case implementation for {case_id!r}",
        }
    mod, door, bd = door_ctx if door_ctx is not None else _install_door(ext_path)
    try:
        params = resolve_params(case, overrides=params_overrides, env=env)
        for pname, pval in params.items():
            if not math.isfinite(float(pval)):
                raise ValueError(f"Non-finite parameter {pname}={pval!r}")
    except (ValueError, TypeError) as exc:
        return {
            "status": "refused",
            "case": case.case_id,
            "stratum": case.stratum,
            "refusal_class": "RefusalInvalidParams",
            "reason": str(exc),
        }

    try:
        if case.case_id in STEP_FIXTURE_FILES:
            fixture_path = resolve_step_fixture_path(case.case_id, env=env)
            if fixture_path is None:
                raise NotImplementedError(
                    f"reference_step_only (refused_by_design): {case.case_id} "
                    f"({STEP_FIXTURE_FILES[case.case_id]} not found in BREP_BENCH_SPECS_DIR or default specs dir)"
                )
            return _run_step_fixture_case(
                case=case,
                mod=mod,
                params=params,
                fixture_path=fixture_path,
            )
        obj = case.builder(bd, params)
        if isinstance(obj, StepFixture):
            return _run_step_fixture_case(
                case=case,
                mod=mod,
                params=params,
                fixture_path=obj.step_gz_path,
            )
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
                "params": params,
                "refusal_class": "RefusalInconclusive",
                "reason": str(facts.get("reason") or "bd_realize_facts returned ok=false"),
            }
        if facts.get("exact_available") is not True:
            return {
                "status": "refused",
                "case": case.case_id,
                "stratum": case.stratum,
                "params": params,
                "refusal_class": "RefusalFacetedFallback",
                "reason": "exact_available is not True; faceted fallback forbidden",
            }

        volume = float(facts["volume"])
        area = float(facts["area"])
        if not (math.isfinite(volume) and math.isfinite(area)):
            return {
                "status": "refused",
                "case": case.case_id,
                "stratum": case.stratum,
                "params": params,
                "refusal_class": "RefusalInconclusive",
                "reason": f"Non-finite facts volume={volume!r} or area={area!r}",
            }

        bbox_diag = _bbox_diag(facts["bbox"])
        deflection = _scale_aware_deflection(bbox_diag)

        with tempfile.TemporaryDirectory(prefix="brepbench_glb_") as td:
            glb_path = Path(td) / "out.glb"
            mod.bd_realize_glb(tree_json, str(glb_path), deflection=deflection)
            tris, glb_closed = _read_glb_mesh(glb_path)

        mesh_info = _write_binary_stl(out_stl, tris, bbox_diag=bbox_diag, glb_closed=glb_closed)
        if mesh_info["mesh_triangles"] == 0 or not mesh_info["mesh_closed"]:
            return {
                "status": "refused",
                "case": case.case_id,
                "stratum": case.stratum,
                "params": params,
                "refusal_class": "RefusalMeshOpen",
                "reason": (
                    f"Tessellated mesh is not a closed manifold "
                    f"(triangles={mesh_info['mesh_triangles']}, "
                    f"glb_closed={mesh_info.get('glb_closed')}, "
                    f"stl_closed={mesh_info.get('stl_closed')})"
                ),
            }

        mesh_volume = float(mesh_info["mesh_volume"])
        mesh_vol_rel_err = _rel_err(mesh_volume, volume)
        if not math.isfinite(mesh_volume) or mesh_vol_rel_err > MESH_VOLUME_REL_TOL:
            return {
                "status": "refused",
                "case": case.case_id,
                "stratum": case.stratum,
                "params": params,
                "refusal_class": "RefusalMeshVolumeMismatch",
                "reason": (
                    f"Mesh volume {mesh_volume} deviates from exact volume {volume} "
                    f"by {mesh_vol_rel_err:.6g} (> {MESH_VOLUME_REL_TOL:.0e})"
                ),
            }

        step_info: dict[str, Any] | None = None
        step_verified = False
        roundtrip_method: str | None = None
        if out_step is not None or verify_step:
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
            if out_step is not None:
                out_step.parent.mkdir(parents=True, exist_ok=True)
                step_info = json.loads(bd_realize_step(tree_json, str(out_step)))
                ok_step, step_refusal_cls, step_reason, roundtrip_method = _validate_and_verify_step(
                    mod=mod,
                    step_path=out_step,
                    step_info=step_info,
                    facts_volume=volume,
                    facts_area=area,
                    verify_step=verify_step,
                    look_bin=look_bin,
                )
            else:
                with tempfile.TemporaryDirectory(prefix="brepbench_step_") as step_td:
                    tmp_step = Path(step_td) / "verify.step"
                    step_info = json.loads(bd_realize_step(tree_json, str(tmp_step)))
                    ok_step, step_refusal_cls, step_reason, roundtrip_method = _validate_and_verify_step(
                        mod=mod,
                        step_path=tmp_step,
                        step_info=step_info,
                        facts_volume=volume,
                        facts_area=area,
                        verify_step=True,
                        look_bin=look_bin,
                    )
            if not ok_step:
                return {
                    "status": "refused",
                    "case": case.case_id,
                    "stratum": case.stratum,
                    "params": params,
                    "refusal_class": step_refusal_cls,
                    "reason": step_reason,
                }
            step_verified = True

        out_payload: dict[str, Any] = {
            "status": "ok",
            "case": case.case_id,
            "stratum": case.stratum,
            "params": params,
            "volume": volume,
            "area": area,
            "bbox": facts["bbox"],
            "bbox_diag": bbox_diag,
            "deflection": deflection,
            "exact_available": True,
            "grade": facts.get("grade"),
            "mesh_volume_rel_err": mesh_vol_rel_err,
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
        if step_info is not None:
            out_payload["step_verified"] = step_verified
            out_payload["step"] = step_info
            if out_step is not None:
                out_payload["step_path"] = str(out_step)
            if roundtrip_method is not None:
                out_payload["step_roundtrip_method"] = roundtrip_method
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


def _parse_stage_timings_ms(stderr: str) -> dict[str, float]:
    totals_ms: dict[str, float] = {}
    for line in stderr.splitlines():
        match = _TIMING_LINE_RE.match(line.strip())
        if match is None:
            continue
        label = match.group(1)
        secs = float(match.group(2))
        if math.isfinite(secs):
            totals_ms[label] = totals_ms.get(label, 0.0) + secs * 1000.0
    return {label: round(ms, 3) for label, ms in totals_ms.items()}


def run_case(
    case_id: str,
    out_stl: Path,
    *,
    out_step: Path | None = None,
    ext_path: Path | str | None = None,
    params_overrides: Mapping[str, Any] | None = None,
    env: Mapping[str, str] | None = None,
    door_ctx: tuple[Any, Any, Any] | None = None,
    verify_step: bool = False,
    look_bin: Path | str | None = None,
) -> dict[str, Any]:
    out_stl_path = Path(out_stl)
    out_step_path = Path(out_step) if out_step is not None else None
    ru_before = resource.getrusage(resource.RUSAGE_SELF)
    t0 = time.perf_counter()
    result = _run_case_impl(
        case_id,
        out_stl_path,
        out_step=out_step_path,
        ext_path=ext_path,
        params_overrides=params_overrides,
        env=env,
        door_ctx=door_ctx,
        verify_step=verify_step,
        look_bin=look_bin,
    )
    elapsed_s = time.perf_counter() - t0
    ru_after = resource.getrusage(resource.RUSAGE_SELF)
    result["elapsed_s"] = elapsed_s
    result["cpu_user_ms"] = max(0.0, (ru_after.ru_utime - ru_before.ru_utime) * 1000.0)
    result["cpu_sys_ms"] = max(0.0, (ru_after.ru_stime - ru_before.ru_stime) * 1000.0)
    result["peak_rss_bytes"] = _peak_rss_bytes_from_ru(ru_after)
    if result.get("status") != "ok":
        _cleanup_outputs(out_stl_path, out_step_path)
    return result


def _run_case_subprocess(
    case_id: str,
    stratum: str,
    out_stl: Path,
    *,
    out_step: Path | None = None,
    ext_path: Path | str | None = None,
    verify_step: bool = False,
    look_bin: Path | str | None = None,
    case_timeout: float | None = None,
    stage_timing: bool | None = None,
) -> dict[str, Any]:
    cmd = [
        sys.executable,
        str(Path(__file__).resolve()),
        "run",
        case_id,
        str(out_stl),
    ]
    if out_step is not None:
        cmd.append(str(out_step))
    if ext_path is not None:
        cmd.extend(["--ext", str(ext_path)])
    if verify_step:
        cmd.append("--verify-step")
    if look_bin is not None:
        cmd.extend(["--look-bin", str(look_bin)])
    collect_stages = (os.environ.get("LOOK_STAGE_TIMING") == "1") if stage_timing is None else bool(stage_timing)
    run_kwargs: dict[str, Any] = {
        "capture_output": True,
        "text": True,
        "check": False,
        "timeout": case_timeout,
    }
    if stage_timing is True:
        run_kwargs["env"] = {**os.environ, "LOOK_STAGE_TIMING": "1"}
    elif stage_timing is False and "LOOK_STAGE_TIMING" in os.environ:
        child_env = dict(os.environ)
        child_env.pop("LOOK_STAGE_TIMING", None)
        run_kwargs["env"] = child_env
    t0 = time.perf_counter()
    try:
        proc = subprocess.run(cmd, **run_kwargs)
    except subprocess.TimeoutExpired as exc:
        elapsed_s = time.perf_counter() - t0
        _cleanup_outputs(out_stl, out_step)
        payload: dict[str, Any] = {
            "status": "error",
            "case": case_id,
            "stratum": stratum,
            "refusal_class": "TimeoutExpired",
            "reason": f"timed out after {case_timeout}s",
            "elapsed_s": elapsed_s,
            "cpu_user_ms": 0.0,
            "cpu_sys_ms": 0.0,
            "peak_rss_bytes": 0,
        }
        if collect_stages:
            raw_err = exc.stderr or ""
            err_text = (
                raw_err.decode("utf-8", errors="replace")
                if isinstance(raw_err, bytes)
                else str(raw_err)
            )
            payload["stages_ms"] = _parse_stage_timings_ms(err_text)
        return payload
    elapsed_s = time.perf_counter() - t0
    lines = [ln.strip() for ln in (proc.stdout or "").splitlines() if ln.strip()]
    if lines:
        try:
            payload = json.loads(lines[-1])
            if isinstance(payload, dict):
                payload.setdefault("elapsed_s", elapsed_s)
                payload.setdefault("cpu_user_ms", 0.0)
                payload.setdefault("cpu_sys_ms", 0.0)
                payload.setdefault("peak_rss_bytes", 0)
                if collect_stages:
                    payload["stages_ms"] = _parse_stage_timings_ms(proc.stderr or "")
                return payload
        except json.JSONDecodeError:
            pass
    _cleanup_outputs(out_stl, out_step)
    detail = (proc.stderr or proc.stdout or f"exit={proc.returncode}").strip()
    payload = {
        "status": "error",
        "case": case_id,
        "stratum": stratum,
        "refusal_class": "SubprocessError",
        "reason": f"exit={proc.returncode}: {detail[-400:]}",
        "elapsed_s": elapsed_s,
        "cpu_user_ms": 0.0,
        "cpu_sys_ms": 0.0,
        "peak_rss_bytes": 0,
    }
    if collect_stages:
        payload["stages_ms"] = _parse_stage_timings_ms(proc.stderr or "")
    return payload


def summarize_batch_results(rows: Sequence[Mapping[str, Any]]) -> dict[str, Any]:
    """Summarize status, epistemic grades, wall/CPU time, peak RSS, and stage timings."""
    status_counts = {"ok": 0, "refused": 0, "error": 0}
    by_grade: dict[str, int] = {"Certified": 0, "Snapped": 0, "FloatDecided": 0, "ungraded": 0}
    elapsed_vals: list[float] = []
    rss_vals: list[float] = []
    cpu_user_total = 0.0
    cpu_sys_total = 0.0
    stage_buckets: dict[str, list[float]] = {}
    stage_timing_cases = 0

    for row in rows:
        st = str(row.get("status") or "error")
        status_counts[st] = status_counts.get(st, 0) + 1

        grade = normalize_grade(row.get("grade"))
        if grade is None:
            by_grade["ungraded"] += 1
        else:
            by_grade[grade] = by_grade.get(grade, 0) + 1

        raw_elapsed = row.get("elapsed_s")
        if isinstance(raw_elapsed, (int, float)) and not isinstance(raw_elapsed, bool) and math.isfinite(float(raw_elapsed)):
            elapsed_vals.append(max(0.0, float(raw_elapsed)))

        raw_rss = row.get("peak_rss_bytes")
        if isinstance(raw_rss, (int, float)) and not isinstance(raw_rss, bool) and int(raw_rss) > 0:
            rss_vals.append(float(int(raw_rss)))

        raw_cu = row.get("cpu_user_ms")
        if isinstance(raw_cu, (int, float)) and not isinstance(raw_cu, bool) and math.isfinite(float(raw_cu)):
            cpu_user_total += max(0.0, float(raw_cu))
        raw_cs = row.get("cpu_sys_ms")
        if isinstance(raw_cs, (int, float)) and not isinstance(raw_cs, bool) and math.isfinite(float(raw_cs)):
            cpu_sys_total += max(0.0, float(raw_cs))

        stages = row.get("stages_ms")
        if isinstance(stages, Mapping) and stages:
            stage_timing_cases += 1
            for label, val in stages.items():
                if isinstance(val, (int, float)) and not isinstance(val, bool) and math.isfinite(float(val)):
                    stage_buckets.setdefault(str(label), []).append(max(0.0, float(val)))

    stages_summary: dict[str, dict[str, Any]] = {}
    for label, vals in sorted(
        stage_buckets.items(),
        key=lambda kv: (-sum(kv[1]), kv[0]),
    ):
        stages_summary[label] = {
            "count": len(vals),
            "total_ms": round(sum(vals), 3),
            "p50_ms": round(_percentile(vals, 50.0), 3),
            "p95_ms": round(_percentile(vals, 95.0), 3),
            "max_ms": round(max(vals), 3),
        }

    return {
        "total": len(rows),
        "status_counts": status_counts,
        "by_grade": by_grade,
        "elapsed_s": {
            "total_s": round(sum(elapsed_vals), 6),
            "p50_s": round(_percentile(elapsed_vals, 50.0), 6),
            "p95_s": round(_percentile(elapsed_vals, 95.0), 6),
            "max_s": round(max(elapsed_vals) if elapsed_vals else 0.0, 6),
        },
        "memory": {
            "max_peak_rss_bytes": int(max(rss_vals)) if rss_vals else 0,
            "p50_peak_rss_bytes": int(round(_percentile(rss_vals, 50.0))) if rss_vals else 0,
            "p95_peak_rss_bytes": int(round(_percentile(rss_vals, 95.0))) if rss_vals else 0,
        },
        "cpu": {
            "total_user_ms": round(cpu_user_total, 3),
            "total_sys_ms": round(cpu_sys_total, 3),
        },
        "stage_timing_cases": stage_timing_cases,
        "stages_ms": stages_summary,
    }


def run_batch(
    *,
    ext_path: Path | str | None = None,
    strata: Sequence[str] | None = None,
    prefix: str | None = None,
    catalog: bool = False,
    dump_dir: Path | None = None,
    verify_step: bool = False,
    look_bin: Path | str | None = None,
    jobs: int = 1,
    case_timeout: float | None = None,
    stage_timing: bool = False,
) -> dict[str, Any]:
    max_workers = max(1, int(jobs))
    use_subproc = max_workers > 1 or case_timeout is not None or stage_timing
    ctx = None if use_subproc else _install_door(ext_path)
    selected: list[BRepBenchCase]
    if catalog:
        cids = sorted(CATALOG_612)
        if prefix:
            cids = [cid for cid in cids if cid.startswith(prefix)]
        selected = [get_catalog_case(cid) for cid in cids]
        if strata:
            wanted = set(strata)
            selected = [c for c in selected if c.stratum in wanted]
    elif strata:
        wanted = set(strata)
        selected = [c for c in BREPBENCH_CASES if c.stratum in wanted]
    elif prefix:
        selected = cases_for_prefix(prefix)
        if not selected:
            selected = [get_catalog_case(cid) for cid in sorted(CATALOG_612) if cid.startswith(prefix)]
    else:
        selected = list(BREPBENCH_CASES)

    dump_arrays: dict[str, Any] | None = None
    dump_meta: dict[str, Any] | None = None
    if dump_dir is not None:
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
        if use_subproc:
            with concurrent.futures.ThreadPoolExecutor(max_workers=max_workers) as pool:
                futures = [
                    pool.submit(
                        _run_case_subprocess,
                        case.case_id,
                        case.stratum,
                        td_path / f"case_{idx}.stl",
                        out_step=(td_path / f"case_{idx}.step") if verify_step else None,
                        ext_path=ext_path,
                        verify_step=verify_step,
                        look_bin=look_bin,
                        case_timeout=case_timeout,
                        stage_timing=True if stage_timing else None,
                    )
                    for idx, case in enumerate(selected)
                ]
                raw_results = [fut.result() for fut in futures]
        else:
            raw_results = [
                run_case(
                    case.case_id,
                    td_path / f"case_{idx}.stl",
                    out_step=(td_path / f"case_{idx}.step") if verify_step else None,
                    ext_path=ext_path,
                    door_ctx=ctx,
                    verify_step=verify_step,
                    look_bin=look_bin,
                )
                for idx, case in enumerate(selected)
            ]

        for case, res in zip(selected, raw_results):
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
        "summary": summarize_batch_results(rows),
        "results": rows,
    }


def main(argv: Sequence[str] | None = None) -> int:
    raw_argv = list(sys.argv[1:] if argv is None else argv)
    if raw_argv and raw_argv[0] not in ("run", "batch", "-h", "--help"):
        raw_argv = ["run", *raw_argv]

    ap = argparse.ArgumentParser(
        description="truck123d BRepBench runner (supports `run CASE OUT.stl [OUT.step]` or positional `CASE OUT.stl [OUT.step]`)"
    )
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_run = sub.add_parser("run", help="Run one BRepBench case: [run] CASE OUT.stl [OUT.step]")
    p_run.add_argument("case")
    p_run.add_argument("out_stl", type=Path)
    p_run.add_argument("out_step", type=Path, nargs="?", default=None)
    p_run.add_argument("--ext", type=Path, default=None)
    p_run.add_argument("--verify-step", action="store_true", help="Verify exported STEP framing and round-trip validity")
    p_run.add_argument("--look-bin", type=Path, default=None, help="Optional look binary for `look inspect` STEP verification")

    p_batch = sub.add_parser("batch", help="Run all or filtered BRepBench capability strata")
    p_batch.add_argument("--ext", type=Path, default=None)
    p_batch.add_argument("--stratum", action="append", default=None)
    p_batch.add_argument("--prefix", default=None)
    p_batch.add_argument(
        "--catalog",
        action="store_true",
        help="Sweep the full 612-case CATALOG_612 corpus instead of legacy BREPBENCH_CASES",
    )
    p_batch.add_argument("--dump-dir", type=Path, default=None)
    p_batch.add_argument("--verify-step", action="store_true", help="Export and verify STEP for every batch case")
    p_batch.add_argument("--look-bin", type=Path, default=None, help="Optional look binary for `look inspect` STEP verification")
    p_batch.add_argument("--jobs", type=int, default=1, help="Parallel worker processes for batch cases")
    p_batch.add_argument(
        "--case-timeout",
        type=float,
        default=None,
        help="Per-case wall-clock timeout in seconds (runs each case in an isolated subprocess)",
    )
    p_batch.add_argument(
        "--timing",
        action="store_true",
        help="Enable LOOK_STAGE_TIMING=1 subprocess capture for per-stage timing breakdown",
    )

    args = ap.parse_args(raw_argv)
    if args.cmd == "run":
        out = run_case(
            args.case,
            args.out_stl,
            out_step=args.out_step,
            ext_path=args.ext,
            verify_step=args.verify_step,
            look_bin=args.look_bin,
        )
        print(json.dumps(out, sort_keys=True, separators=(",", ":")))
        return 0 if out["status"] in ("ok", "refused") else 2
    out = run_batch(
        ext_path=args.ext,
        strata=args.stratum,
        prefix=args.prefix,
        catalog=args.catalog,
        dump_dir=args.dump_dir,
        verify_step=args.verify_step,
        look_bin=args.look_bin,
        jobs=args.jobs,
        case_timeout=args.case_timeout,
        stage_timing=args.timing,
    )
    print(json.dumps(out, indent=2, sort_keys=True))
    has_errors = any(r["status"] == "error" for r in out["results"])
    return 1 if has_errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
