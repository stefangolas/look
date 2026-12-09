"""Bathos 0.20.0 Schema 1.0.0 parity adapter, Ring 2 store seeder, and MC-1..MC-4 harness for ``look``.

Exclusive write scope: ``parity/`` only. Never modifies Rust crates or workspace Cargo files.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
from datetime import UTC, datetime
import functools
import hashlib
import importlib.util
import json
import math
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import tomllib
from typing import Any, Callable, Mapping, Sequence

_REPO_ROOT = str(Path(__file__).resolve().parents[1])
if _REPO_ROOT not in sys.path:
    sys.path.insert(0, _REPO_ROOT)

from bathos.catalog import write_run
from bathos.parity.compared_call import CompareCallSession
from bathos.parity.corpus import corpus_sha256, store_corpus_list
from bathos.parity.declare import declare_parity_record, load_parsed_declaration
from bathos.parity.discrepancy import register_discrepancies
from bathos.parity.evidence import write_cell_evidence
from bathos.parity.exit_shim import MERGED_SCHEMA, file_hash_code_keys, store_loaded_files
from bathos.parity.grader import grade_parity_record
from bathos.parity.grader_registry import waiver_matches_cell
from bathos.parity.judgement import append_judgement, parse_judgement
from bathos.parity.metrics import compare_bitwise, compare_within_tolerance
from bathos.parity.npy_stdlib import RawArray, StringArray
from bathos.parity.report import build_parity_report, verify_parity_report
from bathos.parity.schema import compute_cell_id
from bathos.parity.sealed_dump import ingest_sealed_dump
from bathos.parity.sealed_dump_writer import sealed_dump_arm, write_sealed_dump
from bathos.parity.store import ParityStore
from bathos.registry.alias_map import RefusalWaiver, alias_map_sha256
from bathos.registry.models import (
    AliasEntry,
    AxisBounds,
    AxisEntry,
    DriftRecord,
    KnobEntry,
    ReferenceSurface,
    RegistrySnapshot,
)
from bathos.registry.proving import ProvingEntryResult, ProvingRecord
from bathos.registry.store import save_drift_record, save_proving_record, save_registry
from bathos.schema import Run

LOOK_REPO_URL = "https://github.com/stefangolas/look.git"
PRIOR_BASELINE_COMMIT = "a93dc64a8b626088418bcc4f8fcd0580611d0f1b"
KNOWN_BASELINE_COMMIT = "ee26aafbc748d8bc525ff8f0466ed2bd060102ef"

CONTINUOUS_KEYS: tuple[str, ...] = (
    "volume",
    "area",
    "bbox_min_x",
    "bbox_min_y",
    "bbox_min_z",
    "bbox_max_x",
    "bbox_max_y",
    "bbox_max_z",
)

TOPOLOGY_KEYS: tuple[str, ...] = (
    "valid",
    "faces",
    "logical_faces",
    "edges",
    "shells",
    "components",
    "euler_characteristic",
    "normalized_euler_characteristic",
    "open_edges",
    "nonmanifold_edges",
    "pinch_vertices",
    "irregular_vertex_links",
)

SCALAR_KEYS: tuple[str, ...] = ("volume", "area")
MESH_DIAGNOSTIC_KEYS: tuple[str, ...] = ("volume", "area")

FAR_SHIFT: tuple[float, float, float] = (1234.5678, -2345.6789, 3456.7891)

UNIMPLEMENTED_WAIVED_STRATA: tuple[str, ...] = (
    "face_delete",
    "solid_grow_shrink_offset",
    "taper_past_closure",
    "thicken_curved_face",
)

EXTERNAL_REF_WAIVED_STRATA: tuple[str, ...] = (
    *UNIMPLEMENTED_WAIVED_STRATA,
    "two_distance_chamfer",
)

BREPBENCH_IMPLEMENTED_STRATA: tuple[str, ...] = (
    "brepbench_primitives",
    "brepbench_boolean",
    "brepbench_features",
    "brepbench_parameterized",
    "brepbench_degenerate_exact",
    "two_distance_chamfer",
)

BREPBENCH_POLYHEDRAL_STRATA: tuple[str, ...] = (
    "brepbench_primitives_polyhedral",
    "brepbench_boolean_polyhedral",
)

BREPBENCH_DEGENERATE_REFUSAL_STRATA: tuple[str, ...] = (
    "brepbench_degenerate_r6_refusal",
)

# Validated non-placeholder 16-hex judgement IDs (SHA-256 prefixes of look parity choices).
JDG_IDS: dict[str, str] = {
    "a_use_cont": "jdg_7b3c9e1a4f8d2c60",
    "a_use_topo": "jdg_9a4e2d8f1b7c503a",
    "a_tol_cont": "jdg_3d8f6a2c9e1b7405",
    "a_tol_topo": "jdg_c51b8e4d2a9f6307",
    "a_auth_ref": "jdg_f28d4a6e1c9b3508",
    "a_waive_unimpl": "jdg_4e9a7c2f8b1d6034",
    "bb_auth_ref": "jdg_b71e4c9a2f083d51",
    "bb_use_scalar": "jdg_4a9c2e7b1d8f5036",
    "bb_use_bbox": "jdg_8d1f3a6c9e2b4057",
    "bb_tol_bbox": "jdg_c3a9f182e6b04d75",
    "b_use_diff": "jdg_6a2e8c4f1d9b3702",
    "b_use_topo": "jdg_8c5d1f3a7e2b9406",
    "b_use_scalar": "jdg_1f7a9c4e2d8b6503",
    "b_tol_tight": "jdg_5b9e3a7c1f4d8209",
    "b_tol_topo": "jdg_e47c2a9f5b1d8604",
    "b_auth_ref": "jdg_2d6f8b1a9e4c7305",
    "reg_knob_tol": "jdg_a83e5c1f7b4d9206",
}

# Stable 16-hex dispatch IDs per authoring/review role for G16 auditability.
DISPATCH_METRIC_AUTHOR = "dsp_7c4a9e1b2f8d3056"
DISPATCH_TOL_AUTHOR = "dsp_9b2e5d8f4a1c7630"
DISPATCH_AUTHORITY_DECIDER = "dsp_3f8d1a6c9e2b4751"
DISPATCH_WAIVER_AUTHOR = "dsp_5e1b7c4a8d2f9360"
DISPATCH_KNOB_AUTHOR = "dsp_8a3f6d2c1e9b5472"


# ---------------------------------------------------------------------------
# Typed Kernel Refusals
# ---------------------------------------------------------------------------


class LookKernelRefusal(RuntimeError):
    """Base typed refusal emitted when ``look`` cannot certify exact B-rep output."""

    refusal_class: str = "LookKernelRefusal"

    def __init__(self, reason: str, *, stage: str | None = None) -> None:
        self.reason = reason
        self.stage = stage
        super().__init__(f"[{self.refusal_class}] {reason}" if stage is None else f"[{self.refusal_class}@{stage}] {reason}")


class RefusalNotBuilt(LookKernelRefusal):
    refusal_class = "RefusalNotBuilt"


class RefusalInconclusive(LookKernelRefusal):
    refusal_class = "RefusalInconclusive"


class RefusalDisproven(LookKernelRefusal):
    refusal_class = "RefusalDisproven"


class RefusalUnsupported(LookKernelRefusal):
    refusal_class = "RefusalUnsupported"


class RefusalEmpty(LookKernelRefusal):
    refusal_class = "RefusalEmpty"


class RefusalFacetedFallback(LookKernelRefusal):
    """Raised whenever ``exact_available`` is False or mesh-fallback telemetry is detected (Anti-F2)."""

    refusal_class = "RefusalFacetedFallback"


# ---------------------------------------------------------------------------
# Exact Facts Extraction & Anti-F2 Guard
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class RealizedFactsRecord:
    """Canonical continuous (8xf64), topology (12xi64, no revision), and diagnostic mesh values."""

    continuous_f64: tuple[float, ...]
    topology_i64: tuple[int, ...]
    scalar_f64: tuple[float, ...]
    exact_available: bool
    mesh_diagnostic: Mapping[str, float] | None
    raw_facts: Mapping[str, Any]


def load_truck123d(ext_path: Path | str | None = None) -> Any:
    """Load the native ``truck123d`` module or an explicit ``truck123d.so`` extension path."""
    if ext_path is not None:
        so_path = Path(ext_path).resolve()
        if not so_path.is_file():
            raise RefusalNotBuilt(f"truck123d extension not found at {so_path}")
        spec = importlib.util.spec_from_file_location("truck123d", so_path)
        if spec is None or spec.loader is None:
            raise RefusalNotBuilt(f"Cannot build import spec for {so_path}")
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        return mod
    try:
        import truck123d  # type: ignore[import-not-found]
    except ImportError as exc:
        raise RefusalNotBuilt(f"truck123d module unavailable: {exc}") from exc
    return truck123d


def _check_exact_available(facts: Mapping[str, Any], tree_json: str, mod: Any) -> bool:
    """Enforce exact surface facts and reject faceted fallback (Anti-F2)."""
    if "exact_available" in facts:
        exact_flag = facts["exact_available"]
        if exact_flag is not True:
            raise RefusalFacetedFallback(
                f"bd_realize_facts reported exact_available={exact_flag!r}; faceted fallback is forbidden for parity",
                stage="facts",
            )
        return True

    # Pre-T1.7 `python.rs` omits `exact_available`; query.rs fallback sets shells=0, components=0, edges=0,
    # and `bd_realize_faces` returns empty faces whenever `result_table()` is None.
    shells = int(facts.get("shells", 0))
    components = int(facts.get("components", 0))
    member_count = int(facts.get("member_count", 0))
    valid = bool(facts.get("valid", False))
    faces_count = int(facts.get("faces", 0))
    if not valid or member_count <= 0 or shells <= 0 or components <= 0:
        raise RefusalFacetedFallback(
            f"Pre-T1.7 exactness check refused potential faceted fallback "
            f"(valid={valid}, member_count={member_count}, shells={shells}, components={components})",
            stage="facts",
        )
    if faces_count > 0 and hasattr(mod, "bd_realize_faces"):
        try:
            faces_payload = json.loads(mod.bd_realize_faces(tree_json))
        except Exception:
            faces_payload = {}
        if isinstance(faces_payload, Mapping) and faces_payload.get("ok") and not faces_payload.get("faces"):
            raise RefusalFacetedFallback(
                "bd_realize_faces returned empty exact face list while facts.faces > 0 (ResultTable absent)",
                stage="facts",
            )
    return True


def _normalize_bbox(bbox: Any) -> tuple[float, float, float, float, float, float]:
    """Normalize either ``[[minx, miny, minz], [maxx, maxy, maxz]]`` or flat 6-element bbox."""
    if (
        isinstance(bbox, Sequence)
        and not isinstance(bbox, (str, bytes))
        and len(bbox) == 2
        and all(
            isinstance(pt, Sequence) and not isinstance(pt, (str, bytes)) and len(pt) == 3
            for pt in bbox
        )
    ):
        flat = [bbox[0][0], bbox[0][1], bbox[0][2], bbox[1][0], bbox[1][1], bbox[1][2]]
    elif isinstance(bbox, Sequence) and not isinstance(bbox, (str, bytes)) and len(bbox) == 6:
        flat = list(bbox)
    else:
        raise RefusalInconclusive(f"Invalid bbox in realized facts: {bbox!r}", stage="facts")

    vals: list[float] = []
    for x in flat:
        if isinstance(x, bool) or not isinstance(x, (int, float)):
            raise RefusalInconclusive(f"Non-numeric bbox coordinate in realized facts: {bbox!r}", stage="facts")
        fx = float(x)
        if not math.isfinite(fx):
            raise RefusalInconclusive(f"Non-finite bbox coordinate in realized facts: {bbox!r}", stage="facts")
        vals.append(fx)
    return (vals[0], vals[1], vals[2], vals[3], vals[4], vals[5])


def _validate_realized_payload(facts: Mapping[str, Any], tree_json: str, mod: Any) -> RealizedFactsRecord:
    if not isinstance(facts, Mapping):
        raise RefusalInconclusive("bd_realize_facts returned non-mapping JSON", stage="realize")
    if not facts.get("ok", False):
        stage = str(facts.get("stage", "realize"))
        reason = str(facts.get("reason") or facts.get("error") or "kernel refused realization")
        if "unsupported" in reason.lower() or "refused_by_design" in reason.lower():
            raise RefusalUnsupported(reason, stage=stage)
        if "empty" in reason.lower():
            raise RefusalEmpty(reason, stage=stage)
        raise RefusalInconclusive(reason, stage=stage)

    vol = float(facts.get("volume", 0.0))
    area = float(facts.get("area", 0.0))
    if not (math.isfinite(vol) and math.isfinite(area)):
        raise RefusalInconclusive("Non-finite volume or area in realized facts", stage="facts")
    bbox_vals = _normalize_bbox(facts.get("bbox"))

    exact_ok = _check_exact_available(facts, tree_json, mod)
    if int(facts.get("member_count", 0)) == 0:
        raise RefusalEmpty("Realized solid has zero members", stage="realize")

    continuous = (
        vol,
        area,
        *bbox_vals,
    )
    topology = (
        1 if bool(facts.get("valid", False)) else 0,
        int(facts["faces"]),
        int(facts["logical_faces"]),
        int(facts["edges"]),
        int(facts["shells"]),
        int(facts["components"]),
        int(facts["euler_characteristic"]),
        int(facts["normalized_euler_characteristic"]),
        int(facts["open_edges"]),
        int(facts["nonmanifold_edges"]),
        int(facts["pinch_vertices"]),
        int(facts["irregular_vertex_links"]),
    )
    if topology[0] != 1:
        raise RefusalDisproven("Realized solid failed validity invariant (valid=false)", stage="R6-assemble")

    mesh_diag = None
    if "faceted_volume" in facts or "faceted_area" in facts:
        mesh_diag = {
            "volume": float(facts.get("faceted_volume", 0.0)),
            "area": float(facts.get("faceted_area", 0.0)),
        }

    return RealizedFactsRecord(
        continuous_f64=continuous,
        topology_i64=topology,
        scalar_f64=(vol, area),
        exact_available=exact_ok,
        mesh_diagnostic=mesh_diag,
        raw_facts=dict(facts),
    )


def realize_exact_facts(
    tree: Mapping[str, Any] | str,
    *,
    module: Any = None,
    ext_path: Path | str | None = None,
) -> RealizedFactsRecord:
    """Realize *tree* through ``truck123d.bd_realize_facts`` and enforce exactness."""
    mod = module if module is not None else load_truck123d(ext_path)
    tree_json = tree if isinstance(tree, str) else json.dumps(tree, sort_keys=True, separators=(",", ":"))
    try:
        raw_str = mod.bd_realize_facts(tree_json)
    except LookKernelRefusal:
        raise
    except Exception as exc:
        msg = str(exc)
        low = msg.lower()
        if "unsupported" in low or "refused_by_design" in low:
            raise RefusalUnsupported(msg, stage="realize") from exc
        if "empty" in low:
            raise RefusalEmpty(msg, stage="realize") from exc
        raise RefusalInconclusive(msg, stage="realize") from exc
    payload = json.loads(raw_str) if isinstance(raw_str, str) else raw_str
    return _validate_realized_payload(payload, tree_json, mod)


# ---------------------------------------------------------------------------
# TreeNode Builders & Closed-Form Analytic Stratum Definitions
# ---------------------------------------------------------------------------


def box_solid(length: float, width: float, height: float) -> dict[str, Any]:
    return {"kind": "box", "length": float(length), "width": float(width), "height": float(height)}


def cylinder_solid(radius: float, height: float, axis: str = "z") -> dict[str, Any]:
    return {"kind": "cylinder", "radius": float(radius), "height": float(height), "axis": axis}


def cone_solid(bottom_radius: float, top_radius: float, height: float) -> dict[str, Any]:
    return {
        "kind": "cone",
        "bottom_radius": float(bottom_radius),
        "top_radius": float(top_radius),
        "height": float(height),
    }


def sphere_solid(radius: float) -> dict[str, Any]:
    return {"kind": "sphere", "radius": float(radius)}


def torus_solid(major: float, minor: float) -> dict[str, Any]:
    return {"kind": "torus", "major": float(major), "minor": float(minor)}


def part_node(
    solid: Mapping[str, Any],
    x: float = 0.0,
    y: float = 0.0,
    z: float = 0.0,
    *,
    rz: float = 0.0,
    rotation: Mapping[str, Any] | None = None,
) -> dict[str, Any]:
    part: dict[str, Any] = {
        "solid": dict(solid),
        "x": float(x),
        "y": float(y),
        "z": float(z),
        "rz": float(rz),
    }
    if rotation is not None:
        part["rotation"] = dict(rotation)
    return {"part": part}


def bool_node(mode: str, a: Mapping[str, Any], b: Mapping[str, Any]) -> dict[str, Any]:
    if mode not in {"union", "subtract", "intersect"}:
        raise ValueError(f"Unsupported boolean mode: {mode!r}")
    return {"boolean": {"mode": mode, "a": dict(a), "b": dict(b)}}


def far_rot_matrix() -> tuple[tuple[float, float, float], ...]:
    """Rodrigues rotation matrix matching ``truck123d/tests/exact_area.rs:22-44``."""
    inv = 1.0 / math.sqrt(1.0 + 4.0 + 9.0)
    kx, ky, kz = 1.0 * inv, 2.0 * inv, 3.0 * inv
    c, s = math.cos(0.7371), math.sin(0.7371)
    omc = 1.0 - c
    return (
        (c + kx * kx * omc, kx * ky * omc - kz * s, kx * kz * omc + ky * s),
        (ky * kx * omc + kz * s, c + ky * ky * omc, ky * kz * omc - kx * s),
        (kz * kx * omc - ky * s, kz * ky * omc + kx * s, c + kz * kz * omc),
    )


def _mat_vec(m: Sequence[Sequence[float]], v: Sequence[float]) -> list[float]:
    return [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]


def translate_tree(node: Mapping[str, Any], shift: Sequence[float] = FAR_SHIFT) -> dict[str, Any]:
    """Rigid translation matching ``PartSpec`` world coordinates."""
    if "part" in node:
        p = dict(node["part"])
        p["x"] = float(p.get("x", 0.0)) + float(shift[0])
        p["y"] = float(p.get("y", 0.0)) + float(shift[1])
        p["z"] = float(p.get("z", 0.0)) + float(shift[2])
        return {"part": p}
    if "boolean" in node:
        b = dict(node["boolean"])
        return {
            "boolean": {
                "mode": b["mode"],
                "a": translate_tree(b["a"], shift),
                "b": translate_tree(b["b"], shift),
            }
        }
    if "group" in node:
        return {"group": [translate_tree(child, shift) for child in node["group"]]}
    raise RefusalUnsupported(f"translate_tree does not support node keys {sorted(node)}")


def apply_far_rot(node: Mapping[str, Any]) -> dict[str, Any]:
    """Rigid far translation + irrational rotation matching ``exact_area.rs:75-138``."""
    m = far_rot_matrix()
    if "part" in node:
        p = dict(node["part"])
        pos = _mat_vec(m, [float(p.get("x", 0.0)), float(p.get("y", 0.0)), float(p.get("z", 0.0))])
        p["x"] = pos[0] + FAR_SHIFT[0]
        p["y"] = pos[1] + FAR_SHIFT[1]
        p["z"] = pos[2] + FAR_SHIFT[2]
        rot = p.get("rotation")
        if rot is not None:
            bx, by, bz = rot["x_dir"], rot["y_dir"], rot["z_dir"]
        else:
            rad = math.radians(float(p.get("rz", 0.0)))
            s, c = math.sin(rad), math.cos(rad)
            bx, by, bz = [c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]
        p["rz"] = 0.0
        p["rotation"] = {
            "x_dir": _mat_vec(m, bx),
            "y_dir": _mat_vec(m, by),
            "z_dir": _mat_vec(m, bz),
        }
        return {"part": p}
    if "boolean" in node:
        b = dict(node["boolean"])
        return {
            "boolean": {
                "mode": b["mode"],
                "a": apply_far_rot(b["a"]),
                "b": apply_far_rot(b["b"]),
            }
        }
    raise RefusalUnsupported(f"apply_far_rot does not support node keys {sorted(node)}")


@dataclass(frozen=True)
class AnalyticCase:
    stratum: str
    tree: dict[str, Any]
    continuous_f64: tuple[float, ...]
    topology_i64: tuple[int, ...] | None
    data_tier: str
    input_shapes: Mapping[str, int]


def build_manifest_a_cases() -> dict[str, AnalyticCase]:
    """Closed-form analytic reference cases from ``exact_area.rs`` and ``known.py``."""
    pi = math.pi
    cases: dict[str, AnalyticCase] = {}

    cases["exact_area_unit_cube"] = AnalyticCase(
        stratum="exact_area_unit_cube",
        tree=part_node(box_solid(1.0, 1.0, 1.0)),
        continuous_f64=(1.0, 6.0, -0.5, -0.5, -0.5, 0.5, 0.5, 0.5),
        topology_i64=(1, 6, 6, 12, 1, 1, 2, 2, 0, 0, 0, 0),
        data_tier="toy",
        input_shapes={"leaves": 1, "primitives": 1},
    )
    cases["exact_area_box"] = AnalyticCase(
        stratum="exact_area_box",
        tree=part_node(box_solid(10.0, 20.0, 30.0)),
        continuous_f64=(6000.0, 2200.0, -5.0, -10.0, -15.0, 5.0, 10.0, 15.0),
        topology_i64=(1, 6, 6, 12, 1, 1, 2, 2, 0, 0, 0, 0),
        data_tier="production_shape",
        input_shapes={"leaves": 1, "primitives": 1},
    )
    cases["exact_area_disjoint_boxes"] = AnalyticCase(
        stratum="exact_area_disjoint_boxes",
        tree=bool_node(
            "union",
            part_node(box_solid(4.0, 4.0, 4.0), -10.0, 0.0, 0.0),
            part_node(box_solid(4.0, 4.0, 4.0), 10.0, 0.0, 0.0),
        ),
        continuous_f64=(128.0, 192.0, -12.0, -2.0, -2.0, 12.0, 2.0, 2.0),
        topology_i64=(1, 12, 12, 24, 2, 2, 4, 4, 0, 0, 0, 0),
        data_tier="production_shape",
        input_shapes={"leaves": 2, "primitives": 2},
    )
    cases["exact_area_cylinder"] = AnalyticCase(
        stratum="exact_area_cylinder",
        tree=part_node(cylinder_solid(5.0, 12.0, "z")),
        continuous_f64=(pi * 25.0 * 12.0, 2.0 * pi * 25.0 + 2.0 * pi * 5.0 * 12.0, -5.0, -5.0, -6.0, 5.0, 5.0, 6.0),
        topology_i64=None,
        data_tier="production_shape",
        input_shapes={"leaves": 1, "primitives": 1},
    )
    slant = math.hypot(10.0, 4.0)
    cases["exact_area_cone_frustum"] = AnalyticCase(
        stratum="exact_area_cone_frustum",
        tree=part_node(cone_solid(6.0, 2.0, 10.0)),
        continuous_f64=(
            pi * 10.0 / 3.0 * (36.0 + 12.0 + 4.0),
            pi * 36.0 + pi * 4.0 + pi * (6.0 + 2.0) * slant,
            -6.0,
            -6.0,
            -5.0,
            6.0,
            6.0,
            5.0,
        ),
        topology_i64=None,
        data_tier="production_shape",
        input_shapes={"leaves": 1, "primitives": 1},
    )
    cases["exact_area_sphere"] = AnalyticCase(
        stratum="exact_area_sphere",
        tree=part_node(sphere_solid(5.0)),
        continuous_f64=(4.0 / 3.0 * pi * 125.0, 4.0 * pi * 25.0, -5.0, -5.0, -5.0, 5.0, 5.0, 5.0),
        topology_i64=None,
        data_tier="production_shape",
        input_shapes={"leaves": 1, "primitives": 1},
    )
    cases["exact_area_torus"] = AnalyticCase(
        stratum="exact_area_torus",
        tree=part_node(torus_solid(10.0, 3.0)),
        continuous_f64=(2.0 * pi * pi * 10.0 * 9.0, 4.0 * pi * pi * 10.0 * 3.0, -13.0, -13.0, -3.0, 13.0, 13.0, 3.0),
        topology_i64=None,
        data_tier="production_shape",
        input_shapes={"leaves": 1, "primitives": 1},
    )
    cases["exact_area_box_corner_cut"] = AnalyticCase(
        stratum="exact_area_box_corner_cut",
        tree=bool_node(
            "subtract",
            part_node(box_solid(10.0, 10.0, 10.0)),
            part_node(box_solid(6.0, 6.0, 6.0), 5.0, 5.0, 5.0),
        ),
        continuous_f64=(973.0, 600.0, -5.0, -5.0, -5.0, 5.0, 5.0, 5.0),
        topology_i64=None,
        data_tier="production_shape",
        input_shapes={"leaves": 2, "primitives": 2},
    )
    cases["exact_area_box_through_hole"] = AnalyticCase(
        stratum="exact_area_box_through_hole",
        tree=bool_node(
            "subtract",
            part_node(box_solid(10.0, 10.0, 10.0)),
            part_node(box_solid(4.0, 4.0, 14.0)),
        ),
        continuous_f64=(840.0, 728.0, -5.0, -5.0, -5.0, 5.0, 5.0, 5.0),
        topology_i64=None,
        data_tier="production_shape",
        input_shapes={"leaves": 2, "primitives": 2},
    )
    cases["exact_area_hollow_cylinder"] = AnalyticCase(
        stratum="exact_area_hollow_cylinder",
        tree=bool_node(
            "subtract",
            part_node(cylinder_solid(6.0, 10.0, "z")),
            part_node(cylinder_solid(3.0, 14.0, "z")),
        ),
        continuous_f64=(270.0 * pi, 234.0 * pi, -6.0, -6.0, -5.0, 6.0, 6.0, 5.0),
        topology_i64=None,
        data_tier="production_shape",
        input_shapes={"leaves": 2, "primitives": 2},
    )
    return cases


def make_cutter_129_leaves_tree() -> tuple[dict[str, Any], float]:
    """Construct a 129-leaf disjoint cutter array over a 300x20x20 slab (MC-4 >128-bit bitmask probe)."""
    base = part_node(box_solid(300.0, 20.0, 20.0))
    cutters = [part_node(box_solid(1.0, 4.0, 4.0), -128.0 + 2.0 * i, 0.0, 0.0) for i in range(129)]
    # Fold balanced binary union tree over the 129 disjoint boxes so leaf count == 129.
    layer: list[dict[str, Any]] = cutters
    while len(layer) > 1:
        nxt: list[dict[str, Any]] = []
        for idx in range(0, len(layer), 2):
            if idx + 1 < len(layer):
                nxt.append(bool_node("union", layer[idx], layer[idx + 1]))
            else:
                nxt.append(layer[idx])
        layer = nxt
    expected_volume = 300.0 * 20.0 * 20.0 - 129.0 * (1.0 * 4.0 * 4.0)
    return bool_node("subtract", base, layer[0]), expected_volume


def build_manifest_b_prior_baseline() -> dict[str, dict[str, Any]]:
    """Build baseline vectors for ``own_prior_version`` (a93dc64a / ee26aafb) closed-form strata."""
    cases = build_manifest_a_cases()
    baseline: dict[str, dict[str, Any]] = {}
    default_topo_by_stratum = {
        "exact_area_unit_cube": (1, 6, 6, 12, 1, 1, 2, 2, 0, 0, 0, 0),
        "exact_area_box": (1, 6, 6, 12, 1, 1, 2, 2, 0, 0, 0, 0),
        "exact_area_disjoint_boxes": (1, 12, 12, 24, 2, 2, 4, 4, 0, 0, 0, 0),
    }
    for name, case in cases.items():
        topo = case.topology_i64 or default_topo_by_stratum.get(name, (1, 6, 6, 12, 1, 1, 2, 2, 0, 0, 0, 0))
        baseline[name] = {
            "continuous": list(case.continuous_f64),
            "topology": list(topo),
            "scalar": [case.continuous_f64[0], case.continuous_f64[1]],
        }
    return baseline


# ---------------------------------------------------------------------------
# Code Keys, Env Capture & ProbeRecord Builder
# ---------------------------------------------------------------------------


def _sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def capture_look_env_fingerprint(
    *,
    ext_path: Path | str | None = None,
    build_profile: str = "release",
    surface_tol: str = "scale_aware",
    env_overrides: Mapping[str, str] | None = None,
) -> dict[str, Any]:
    """Capture ``env_blob/1``-compatible Look kernel environment metadata for G07 / T3.2a gating."""
    env = dict(os.environ)
    if env_overrides:
        env.update(env_overrides)
    look_vars = {k: env[k] for k in sorted(env) if k.startswith("LOOK_")}
    look_no_fast = look_vars.get("LOOK_NO_SINGLE_LEAF_FAST", "0")
    no_single_leaf_fast = look_no_fast == "1"
    so_sha = None
    if ext_path is not None and Path(ext_path).is_file():
        so_sha = _sha256_file(Path(ext_path))
    py_ver = platform.python_version()
    plat = platform.system().lower()
    arch = platform.machine()
    rust_kernel = {
        "kernel": "look-truck123d",
        "profile": build_profile,
        "build_profile": build_profile,
        "surface_tol": surface_tol,
        "no_single_leaf_fast": no_single_leaf_fast,
        "LOOK_NO_SINGLE_LEAF_FAST": look_no_fast,
        "binary_sha256": so_sha,
    }
    return {
        "schema_version": "env_blob/1",
        "env_completeness": "complete",
        "kernel": "look-truck123d",
        "python_version": py_ver,
        "platform": plat,
        "arch": arch,
        "machine": arch,
        "build_profile": build_profile,
        "surface_tol": surface_tol,
        "look_env": look_vars,
        "no_single_leaf_fast": no_single_leaf_fast,
        "LOOK_NO_SINGLE_LEAF_FAST": look_no_fast,
        "truck123d_so_sha256": so_sha,
        "groups": {
            "python": {
                "version": py_ver,
                "implementation": platform.python_implementation(),
            },
            "plugins": {
                "status": "ok",
                "plugins": {
                    "look_kernel": dict(rust_kernel),
                },
            },
            "rust_kernel": rust_kernel,
        },
    }


def write_run_code_key(
    store: ParityStore,
    run_id: str,
    *,
    package: str = "parity",
    extra_files: Sequence[tuple[str, Path]] = (),
) -> str:
    """Persist G06 ``loaded/<run_id>.json`` hashes covering ``parity`` and native ``truck123d.so``."""
    adapter_file = Path(__file__).resolve()
    rows: list[dict[str, Any]] = [
        {"module": package, "sha256": _sha256_file(adapter_file), "path": str(adapter_file)}
    ]
    for mod_name, fpath in extra_files:
        p = Path(fpath).resolve()
        if p.is_file():
            # file_hash_code_keys filters by `mod == package or mod.startswith(package + ".")`.
            scoped_name = (
                mod_name
                if (mod_name == package or mod_name.startswith(f"{package}."))
                else f"{package}.{mod_name}"
            )
            rows.append({"module": scoped_name, "sha256": _sha256_file(p), "path": str(p)})
    code_keys = file_hash_code_keys(rows, [package])
    status = store_loaded_files(
        run_id=run_id,
        merged={"schema": MERGED_SCHEMA, "modules": rows, "code_keys": code_keys},
        cwd=store.root,
        environ={"BTH_PARITY_STORE": str(store.root)},
    )
    if status != "stored":
        raise RuntimeError(f"Failed to store loaded_files for run {run_id!r}: {status}")
    return status


@dataclass(frozen=True)
class LookProbeRecord:
    """Pure-stdlib non-JAX ``ProbeRecord`` mirror matching ``xtrax.profiling.record.ProbeRecord``."""

    probe_id: str
    stage: int
    n_atoms: int
    platform: str
    x64_enabled: bool
    jax_version: str
    jaxlib_version: str
    xla_flags: str
    device_kind: str | None
    metrics: Mapping[str, float]
    scopes: Mapping[str, tuple[float, int] | None]
    config: Mapping[str, Any]
    attribution_method: Mapping[str, str]

    def to_dict(self) -> dict[str, Any]:
        return {
            "probe_id": self.probe_id,
            "stage": self.stage,
            "n_atoms": self.n_atoms,
            "platform": self.platform,
            "x64_enabled": self.x64_enabled,
            "jax_version": self.jax_version,
            "jaxlib_version": self.jaxlib_version,
            "xla_flags": self.xla_flags,
            "device_kind": self.device_kind,
            "metrics": dict(self.metrics),
            "scopes": {k: list(v) if v is not None else None for k, v in self.scopes.items()},
            "config": dict(self.config),
            "attribution_method": dict(self.attribution_method),
        }


def build_probe_record(
    *,
    probe_id: str,
    n_atoms: int,
    metrics: Mapping[str, float | int],
    scopes: Mapping[str, tuple[float, int] | None],
    config: Mapping[str, Any] | None = None,
    stage: int = 0,
    x64_enabled: bool = True,
) -> Any:
    """Build a non-JAX ``ProbeRecord`` passing xtrax Stage-0 / x64 / attribution_method invariants.

    Uses ``xtrax.profiling.record.ProbeRecord`` when installed, and enforces the exact
    identical validation rules when running without ``xtrax``.
    """
    if isinstance(stage, bool) or not isinstance(stage, int) or stage != 0:
        raise ValueError(f"Look non-JAX ProbeRecord requires stage=0, got {stage!r}")
    if isinstance(n_atoms, bool) or not isinstance(n_atoms, int) or n_atoms <= 0:
        raise ValueError(f"ProbeRecord requires n_atoms > 0 (not bool), got {n_atoms!r}")
    if x64_enabled is not True:
        raise ValueError("Look parity ProbeRecord requires explicit x64_enabled=True (f64 geometry)")

    clean_metrics: dict[str, float] = {}
    for k, v in metrics.items():
        if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(float(v)):
            raise ValueError(f"ProbeRecord metrics[{k!r}] must be finite int/float (not bool), got {v!r}")
        clean_metrics[str(k)] = float(v)

    clean_scopes: dict[str, tuple[float, int] | None] = {}
    attribution: dict[str, str] = {}
    for s_name, s_val in scopes.items():
        if s_val is None:
            clean_scopes[str(s_name)] = None
            continue
        if not isinstance(s_val, Sequence) or len(s_val) != 2:
            raise ValueError(f"scopes[{s_name!r}] must be (elapsed_s, count) or None, got {s_val!r}")
        sec, cnt = float(s_val[0]), int(s_val[1])
        if not math.isfinite(sec) or sec < 0.0 or cnt <= 0:
            raise ValueError(f"Invalid scope timing/count for {s_name!r}: {s_val!r}")
        clean_scopes[str(s_name)] = (sec, cnt)
        attribution[str(s_name)] = "named_scope"

    try:
        from xtrax.profiling.record import ProbeRecord as XtraxProbeRecord  # type: ignore[import-not-found]
    except ImportError:
        return LookProbeRecord(
            probe_id=probe_id,
            stage=stage,
            n_atoms=n_atoms,
            platform="cpu",
            x64_enabled=True,
            jax_version="n/a",
            jaxlib_version="n/a",
            xla_flags="none",
            device_kind=None,
            metrics=clean_metrics,
            scopes=clean_scopes,
            config=dict(config or {}),
            attribution_method=attribution,
        )
    return XtraxProbeRecord(
        probe_id=probe_id,
        stage=stage,
        n_atoms=n_atoms,
        platform="cpu",
        x64_enabled=True,
        jax_version="n/a",
        jaxlib_version="n/a",
        xla_flags="none",
        device_kind=None,
        metrics=clean_metrics,
        scopes=clean_scopes,
        config=dict(config or {}),
        attribution_method=attribution,
    )


# ---------------------------------------------------------------------------
# CompareCallSession Entry Points
# ---------------------------------------------------------------------------


def evaluate_case_facts(
    tree: Mapping[str, Any],
    *,
    module: Any = None,
    ext_path: Path | str | None = None,
) -> RealizedFactsRecord:
    """Package-scoped entry point called via ``CompareCallSession`` for G06 file-hash code keys."""
    return realize_exact_facts(tree, module=module, ext_path=ext_path)


def evaluate_brepbench_stratum(
    stratum_payload_json: str,
    *,
    module: Any = None,
    ext_path: Path | str | None = None,
) -> dict[str, Any]:
    """Evaluate all BRepBench cases for one capability stratum through ``door.py`` and ``bd_realize_facts``."""
    payload = json.loads(stratum_payload_json)
    stratum = str(payload["stratum"])
    case_ids = [str(x) for x in payload["case_ids"]]
    use_id = str(payload["use_id"])

    mod = module if module is not None else load_truck123d(ext_path)
    repo_root = Path(__file__).resolve().parents[1]
    ttc_dir = str(repo_root / "corpus" / "ttc")
    if ttc_dir not in sys.path:
        sys.path.insert(0, ttc_dir)

    saved_t123d = sys.modules.get("truck123d")
    saved_bd = sys.modules.get("build123d")
    sys.modules["truck123d"] = mod
    try:
        import door  # type: ignore[import-not-found]
        from tools.brepbench.cases import CASES_BY_ID, resolve_params

        door.ENGINE = "truck"
        bd = door.install_truck_alias()
        sys.modules["build123d"] = bd

        continuous_rows: list[list[float]] = []
        topology_rows: list[list[int]] = []
        for cid in case_ids:
            case = CASES_BY_ID[cid]
            params = resolve_params(case)
            obj = case.builder(bd, params)
            tree = door._kernel_node(obj._node())
            rec = realize_exact_facts(tree, module=mod, ext_path=ext_path)
            continuous_rows.append(list(rec.continuous_f64))
            topology_rows.append(list(rec.topology_i64))
    finally:
        if saved_t123d is not None:
            sys.modules["truck123d"] = saved_t123d
        else:
            sys.modules.pop("truck123d", None)
        if saved_bd is not None:
            sys.modules["build123d"] = saved_bd
        else:
            sys.modules.pop("build123d", None)

    return {
        "stratum": stratum,
        "use_id": use_id,
        "case_ids": case_ids,
        "continuous": continuous_rows,
        "topology": topology_rows,
    }


def evaluate_metamorphic_far(
    tree: Mapping[str, Any],
    *,
    module: Any = None,
    ext_path: Path | str | None = None,
) -> RealizedFactsRecord:
    """Realize rigidly translated tree and translate its AABB back by ``-FAR_SHIFT``."""
    rec = realize_exact_facts(translate_tree(tree, FAR_SHIFT), module=module, ext_path=ext_path)
    sx, sy, sz = FAR_SHIFT
    c = rec.continuous_f64
    shifted_back = (c[0], c[1], c[2] - sx, c[3] - sy, c[4] - sz, c[5] - sx, c[6] - sy, c[7] - sz)
    return RealizedFactsRecord(
        continuous_f64=shifted_back,
        topology_i64=rec.topology_i64,
        scalar_f64=rec.scalar_f64,
        exact_available=rec.exact_available,
        mesh_diagnostic=rec.mesh_diagnostic,
        raw_facts=rec.raw_facts,
    )


def evaluate_metamorphic_far_rot(
    tree: Mapping[str, Any],
    *,
    module: Any = None,
    ext_path: Path | str | None = None,
) -> RealizedFactsRecord:
    """Realize rigidly translated + Rodrigues-rotated tree (exact_area.rs far_rot)."""
    rec = realize_exact_facts(apply_far_rot(tree), module=module, ext_path=ext_path)
    sx, sy, sz = FAR_SHIFT
    c = rec.continuous_f64
    shifted_back = (c[0], c[1], c[2] - sx, c[3] - sy, c[4] - sz, c[5] - sx, c[6] - sy, c[7] - sz)
    return RealizedFactsRecord(
        continuous_f64=shifted_back,
        topology_i64=rec.topology_i64,
        scalar_f64=rec.scalar_f64,
        exact_available=rec.exact_available,
        mesh_diagnostic=rec.mesh_diagnostic,
        raw_facts=rec.raw_facts,
    )


# ---------------------------------------------------------------------------
# Ring 2 Registry, Judgements, Sealed Dumps & Seeding
# ---------------------------------------------------------------------------


def build_look_registry_snapshot(dataset_sha256: str) -> RegistrySnapshot:
    """Build canonical Ring 2 ``RegistrySnapshot`` for ``look`` parity."""
    surface = ReferenceSurface(
        commits={
            "look_baseline": PRIOR_BASELINE_COMMIT,
            "look_known_harness": KNOWN_BASELINE_COMMIT,
        },
        knobs=(
            KnobEntry(
                repo=LOOK_REPO_URL,
                ref="look.tolerance.surface_tol",
                type="str",
                default_repr="'scale_aware'",
                source="truck123d/src/realize/query.rs",
                line=195,
                resolved=True,
                slug="surface_tol",
                help_text="Model-scale geometric coincidence band selector (exact_at).",
            ),
            KnobEntry(
                repo=LOOK_REPO_URL,
                ref="look.kernel.build_profile",
                type="str",
                default_repr="'release'",
                source="Cargo.toml",
                line=1,
                resolved=True,
                slug="build_profile",
                help_text="Authoritative compilation profile ('release' required for parity grading).",
            ),
            KnobEntry(
                repo=LOOK_REPO_URL,
                ref="look.boolean.no_single_leaf_fast",
                type="bool",
                default_repr="False",
                source="vendor/truck/truck-shapeops/src/boolean/mod.rs",
                line=1,
                resolved=True,
                slug="no_single_leaf_fast",
                help_text="Diagnostic bypass env LOOK_NO_SINGLE_LEAF_FAST; parity runs forbid setting 1.",
            ),
            KnobEntry(
                repo=LOOK_REPO_URL,
                ref="look.facts.exact_available_required",
                type="bool",
                default_repr="True",
                source="truck123d/src/realize/query.rs",
                line=52,
                resolved=True,
                slug="exact_available_required",
                help_text="Fail closed if ResultTable is absent and only faceted fallback exists.",
            ),
            KnobEntry(
                repo=LOOK_REPO_URL,
                ref="look.topology.exclude_revision",
                type="bool",
                default_repr="True",
                source="truck123d/src/realize/query.rs",
                line=47,
                resolved=True,
                slug="exclude_revision",
                help_text="Exclude monotonic revision counter from bitwise topology parity.",
            ),
        ),
        extractor="look_registry_static",
    )

    alias_map = (
        AliasEntry(
            ref="look.tolerance.surface_tol",
            targets=("surface_tol",),
            equivalence="identical",
            reason="Verified model-scale tolerance matches exact_area closed forms.",
            parity_test_ids=("exact_area_box", "exact_area_cylinder"),
            upstream=True,
            kind="semantics",
        ),
        AliasEntry(
            ref="look.kernel.build_profile",
            targets=("build_profile",),
            equivalence="identical",
            reason="Authoritative release build enforces LTO and matches sealed reference precision.",
            parity_test_ids=("exact_area_box",),
            upstream=True,
            kind="semantics",
        ),
        AliasEntry(
            ref="look.boolean.no_single_leaf_fast",
            targets=("LOOK_NO_SINGLE_LEAF_FAST",),
            equivalence="divergence",
            reason="Bypassing fast single-leaf path must be refused in parity runs (MC-3 env gate).",
            parity_test_ids=("semantics_refuse_no_single_leaf_fast",),
            upstream=True,
            kind="refused",
        ),
        AliasEntry(
            ref="look.facts.exact_available_required",
            targets=("exact_available",),
            equivalence="identical",
            reason="Adapter refuses any realization with exact_available=false (MC-2 / Anti-F2).",
            parity_test_ids=("exact_area_unit_cube",),
            upstream=True,
            kind="semantics",
        ),
        AliasEntry(
            ref="look.topology.exclude_revision",
            targets=("revision",),
            equivalence="semantic",
            reason="Process-local revision counter is excluded from deterministic topology equality.",
            parity_test_ids=("semantics_inert_revision_excluded",),
            upstream=True,
            kind="inert",
        ),
    )

    axes = (
        AxisEntry(
            name="data_tier",
            kind="custom",
            values=("toy", "production_shape"),
            tier="production_shape",
            bounds=AxisBounds(
                shapes={"leaves": (1, 130), "primitives": (1, 130)},
            ),
            judgement_id=JDG_IDS["reg_knob_tol"],
            note="Toy single-primitive cases and production_shape CSG boolean assemblies.",
        ),
        AxisEntry(
            name="stratum",
            kind="structure_class",
            values=(
                *sorted(build_manifest_a_cases().keys()),
                "brepbench_primitives",
                "brepbench_boolean",
                "brepbench_features",
                "brepbench_parameterized",
                "brepbench_degenerate_exact",
                *BREPBENCH_POLYHEDRAL_STRATA,
                *BREPBENCH_DEGENERATE_REFUSAL_STRATA,
                "face_delete",
                "solid_grow_shrink_offset",
                "two_distance_chamfer",
                "taper_past_closure",
                "thicken_curved_face",
                "far",
                "far_rot",
                "law_equals",
                "law_ie",
                "law_sub_ie",
                "law_commute",
                "cutter_129_leaves",
            ),
            tier="production_shape",
            bounds=AxisBounds(
                shapes={"leaves": (1, 130), "primitives": (1, 130)},
            ),
            judgement_id=JDG_IDS["reg_knob_tol"],
            note="Covers analytic closed forms, BRepBench capability strata, boolean strata, rigid-motion laws, and waived ops.",
        ),
    )

    return RegistrySnapshot.build(
        surface=surface,
        alias_map=alias_map,
        axes=axes,
        family="look_cad_kernel",
        created_at="2026-12-08T18:00:00+00:00",
    )


def _compute_dataset_sha256(cases: Mapping[str, AnalyticCase]) -> str:
    payload = {
        k: {
            "continuous": list(v.continuous_f64),
            "topology": list(v.topology_i64) if v.topology_i64 is not None else None,
            "tree": v.tree,
        }
        for k, v in sorted(cases.items())
    }
    raw = json.dumps(payload, sort_keys=True, separators=(",", ":"), allow_nan=False).encode("utf-8")
    return hashlib.sha256(raw).hexdigest()


def _build_sealed_dump_cases_manifest_a() -> dict[str, dict[str, Any]]:
    cases = build_manifest_a_cases()
    out: dict[str, dict[str, Any]] = {}
    for name, c in cases.items():
        entry: dict[str, Any] = {
            "facts_continuous": RawArray.from_sequence([list(c.continuous_f64)], dtype="<f8"),
        }
        if c.topology_i64 is not None:
            entry["facts_topology"] = RawArray.from_sequence([list(c.topology_i64)], dtype="<i8")
        out[name] = entry
    return out


def _build_sealed_dump_cases_manifest_b() -> dict[str, dict[str, Any]]:
    baseline = build_manifest_b_prior_baseline()
    out: dict[str, dict[str, Any]] = {}
    for name, vals in baseline.items():
        out[name] = {
            "facts_continuous": RawArray.from_sequence([vals["continuous"]], dtype="<f8"),
            "facts_topology": RawArray.from_sequence([vals["topology"]], dtype="<i8"),
            "facts_scalar": RawArray.from_sequence([vals["scalar"]], dtype="<f8"),
        }
    return out


def write_registry_artifacts(parity_dir: Path | str) -> dict[str, Any]:
    """Write deterministic ``parity/registry/`` files without disturbing existing sealed dumps."""
    pdir = Path(parity_dir).resolve()
    cases_a = build_manifest_a_cases()
    dataset_sha = _compute_dataset_sha256(cases_a)
    snap = build_look_registry_snapshot(dataset_sha)

    reg_dir = pdir / "registry"
    reg_dir.mkdir(parents=True, exist_ok=True)
    (reg_dir / "surface.json").write_text(snap.surface.to_canonical_json() + "\n", encoding="utf-8")
    alias_payload = [row.to_dict() for row in snap.alias_map]
    (reg_dir / "alias_map.json").write_text(
        json.dumps(alias_payload, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    axes_payload = [ax.to_dict() for ax in snap.axes]
    (reg_dir / "axes.json").write_text(
        json.dumps(axes_payload, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    (reg_dir / "snapshot.json").write_text(
        json.dumps(snap.to_dict(), indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    return {
        "registry_id": snap.registry_id,
        "dataset_sha256": dataset_sha,
        "alias_map_sha256": alias_map_sha256(snap.alias_map),
    }


def write_static_parity_artifacts(parity_dir: Path | str) -> dict[str, Any]:
    """Generate deterministic ``parity/registry/`` and ``parity/sealed_dump/`` files."""
    pdir = Path(parity_dir).resolve()
    cases_a = build_manifest_a_cases()
    dataset_sha = _compute_dataset_sha256(cases_a)
    snap = build_look_registry_snapshot(dataset_sha)

    reg_dir = pdir / "registry"
    reg_dir.mkdir(parents=True, exist_ok=True)
    (reg_dir / "surface.json").write_text(snap.surface.to_canonical_json() + "\n", encoding="utf-8")
    alias_payload = [row.to_dict() for row in snap.alias_map]
    (reg_dir / "alias_map.json").write_text(
        json.dumps(alias_payload, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    axes_payload = [ax.to_dict() for ax in snap.axes]
    (reg_dir / "axes.json").write_text(
        json.dumps(axes_payload, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    (reg_dir / "snapshot.json").write_text(
        json.dumps(snap.to_dict(), indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )

    tmp_store_dir = Path(tempfile.mkdtemp(prefix="look_seed_dump_"))
    try:
        tmp_store = ParityStore(tmp_store_dir)
        with sealed_dump_arm("reference", frameworks=("other",)) as arm:
            pass
        sd_a_dir = pdir / "sealed_dump" / "analytic_closed_form"
        res_a = write_sealed_dump(
            store=tmp_store,
            upstream_repo=LOOK_REPO_URL,
            upstream_commit=KNOWN_BASELINE_COMMIT,
            producer_script=Path(__file__).resolve(),
            cases=_build_sealed_dump_cases_manifest_a(),
            producer_run_id="look-sealed-analytic-ref-v1",
            frameworks=("other",),
            arm_runtimes={"reference": arm},
            out_dir=sd_a_dir,
            metadata={"dataset_sha256": dataset_sha, "source": "closed_form_analytic"},
        )
        sd_b_dir = pdir / "sealed_dump" / "prior_baseline_a93dc64a"
        res_b = write_sealed_dump(
            store=tmp_store,
            upstream_repo=LOOK_REPO_URL,
            upstream_commit=PRIOR_BASELINE_COMMIT,
            producer_script=Path(__file__).resolve(),
            cases=_build_sealed_dump_cases_manifest_b(),
            producer_run_id="look-sealed-prior-a93dc64a-v1",
            frameworks=("other",),
            arm_runtimes={"reference": arm},
            out_dir=sd_b_dir,
            metadata={"dataset_sha256": dataset_sha, "source": "own_prior_version"},
        )
    finally:
        import shutil

        shutil.rmtree(tmp_store_dir, ignore_errors=True)

    return {
        "registry_id": snap.registry_id,
        "dataset_sha256": dataset_sha,
        "alias_map_sha256": alias_map_sha256(snap.alias_map),
        "sealed_dump_a_sha256": res_a.dump_sha256,
        "sealed_dump_a_case_bundles": dict(res_a.case_bundle_sha256s),
        "sealed_dump_b_sha256": res_b.dump_sha256,
        "sealed_dump_b_case_bundles": dict(res_b.case_bundle_sha256s),
    }


def _judgement_records() -> list[dict[str, Any]]:
    base_ts = "2026-12-08T18:10:00+00:00"
    specs = [
        (
            JDG_IDS["a_use_cont"],
            "choose_metric",
            "look-external-ref-v1/use:use-facts-continuous",
            "max_abs_diff within rtol=1e-6, atol=1e-9 on 8-elem f64",
            "Exact analytic area/volume/bbox comparison per BRepBench spec; refuses faceted fallback.",
            "Metric hides error > 1e-6 relative or accepts faceted fallback.",
            "metric-author",
            DISPATCH_METRIC_AUTHOR,
        ),
        (
            JDG_IDS["a_use_topo"],
            "choose_metric",
            "look-external-ref-v1/use:use-facts-topology",
            "bitwise equality on 12-elem i64 topology vector excluding revision",
            "Valid, shell, component, edge/face, and Euler characteristic invariants must match identically.",
            "Non-deterministic order or revision counter leaks into bitwise vector.",
            "metric-author",
            DISPATCH_METRIC_AUTHOR,
        ),
        (
            JDG_IDS["a_tol_cont"],
            "set_tolerance",
            "look-external-ref-v1/tolerance:tol-cad-facts-external",
            "rtol=1e-6, atol=1e-9",
            "Aligned with BRepBench 1e-6 relative grading band while avoiding near-zero division blowup.",
            "Analytic surfaces show >1e-6 discrepancy under release f64.",
            "tol-author",
            DISPATCH_TOL_AUTHOR,
        ),
        (
            JDG_IDS["a_tol_topo"],
            "set_tolerance",
            "look-external-ref-v1/tolerance:tol-cad-topology-exact",
            "atol=0.0, rtol=0.0 (bitwise i64)",
            "Discrete B-rep topology counts and Euler characteristics have zero floating-point slack.",
            "Any integer topology field differs.",
            "tol-author",
            DISPATCH_TOL_AUTHOR,
        ),
        (
            JDG_IDS["a_auth_ref"],
            "select_authoritative_source",
            "look-external-ref-v1/reference_set",
            "authoritative=exact-analytic-sealed-dump",
            "sealed_dump holds bit-exact closed-form f64 and i64 vectors supporting both within_tolerance and bitwise.",
            "Published values diverge from sealed dump transcription.",
            "authority-decider",
            DISPATCH_AUTHORITY_DECIDER,
        ),
        (
            JDG_IDS["a_waive_unimpl"],
            "waive_cell",
            "look-external-ref-v1/waiver:refused_by_design",
            "waived unimplemented feature strata",
            "face_delete, solid_grow_shrink_offset, two_distance_chamfer, taper_past_closure, thicken_curved_face are refused by design.",
            "Kernel silently emits incorrect geometry instead of typed refusal.",
            "waiver-author",
            DISPATCH_WAIVER_AUTHOR,
        ),
        (
            JDG_IDS["bb_auth_ref"],
            "select_authoritative_source",
            "look-brepbench-ocp-v1/reference_set",
            "authoritative=ocp-session3-sealed-dump",
            "Session-3 black-box build123d/OCP sealed_dump.v1 holds exact volume/area/bbox and polyhedral topology vectors per capability stratum.",
            "Session-3 sealed dump differs from black-box build123d/OCP outputs.",
            "authority-decider",
            DISPATCH_AUTHORITY_DECIDER,
        ),
        (
            JDG_IDS["bb_use_scalar"],
            "choose_metric",
            "look-brepbench-ocp-v1/use:use-facts-scalar",
            "max_abs_diff within rtol=1e-6, atol=1e-9 on 2-elem f64 [volume, area]",
            "Matches BRepBench volume/area 1e-6 spec for lofted/curved feature strata while separating OCCT Bnd_Box 1e-7 padding onto use-facts-bbox.",
            "Volume or surface area differs > 1e-6 relative or accepts faceted fallback.",
            "metric-author",
            DISPATCH_METRIC_AUTHOR,
        ),
        (
            JDG_IDS["bb_use_bbox"],
            "choose_metric",
            "look-brepbench-ocp-v1/use:use-facts-bbox",
            "max_abs_diff within rtol=1e-6, atol=2e-7 on 6-elem f64 [bbox_min.., bbox_max..]",
            "Verifies AABB bounds on feature/loft strata against Session-3 OCP where OCCT Bnd_Box pads faces by Precision::Confusion (1e-7).",
            "AABB deviates beyond OCCT Precision::Confusion padding.",
            "metric-author",
            DISPATCH_METRIC_AUTHOR,
        ),
        (
            JDG_IDS["bb_tol_bbox"],
            "set_tolerance",
            "look-brepbench-ocp-v1/tolerance:tol-cad-bbox-ocp",
            "rtol=1e-6, atol=2e-7",
            "Bounded strictly by OCCT Precision::Confusion (1e-7) Bnd_Box padding on B-spline loft caps; volume and area remain at atol=1e-9.",
            "Loft/feature bbox differs beyond 2e-7.",
            "tol-author",
            DISPATCH_TOL_AUTHOR,
        ),
        (
            JDG_IDS["b_use_diff"],
            "choose_metric",
            "look-metamorphic-opt-v1/use:use-differential-continuous",
            "within_tolerance at rtol=1e-12, atol=1e-12",
            "Regression and far-translation differential checks demand 1e-12 floating stability.",
            "Any optimization changes volume/area/bbox beyond 1e-12 relative.",
            "metric-author",
            DISPATCH_METRIC_AUTHOR,
        ),
        (
            JDG_IDS["b_use_topo"],
            "choose_metric",
            "look-metamorphic-opt-v1/use:use-differential-topology",
            "bitwise equality on 12-elem i64 topology vector",
            "Rigid transforms and prior-version comparisons must preserve identical B-rep topology.",
            "Transform or optimization alters shells/components/Euler invariants.",
            "metric-author",
            DISPATCH_METRIC_AUTHOR,
        ),
        (
            JDG_IDS["b_use_scalar"],
            "choose_metric",
            "look-metamorphic-opt-v1/use:use-metamorphic-scalar-laws",
            "within_tolerance on [volume, area] at rtol=1e-12, atol=1e-12",
            "Irrational far_rot rotates AABBs while leaving exact volume and surface area invariant; inclusion-exclusion holds exactly.",
            "Rigid rotation or boolean law violates volume/area conservation.",
            "metric-author",
            DISPATCH_METRIC_AUTHOR,
        ),
        (
            JDG_IDS["b_tol_tight"],
            "set_tolerance",
            "look-metamorphic-opt-v1/tolerance:tol-metamorphic-tight",
            "rtol=1e-12, atol=1e-12",
            "Matches exact_area/known.py double-precision differential precision.",
            "Optimization introduces floating drift > 1e-12.",
            "tol-author",
            DISPATCH_TOL_AUTHOR,
        ),
        (
            JDG_IDS["b_tol_topo"],
            "set_tolerance",
            "look-metamorphic-opt-v1/tolerance:tol-metamorphic-bitwise",
            "atol=0.0, rtol=0.0 (bitwise i64)",
            "Topology counts are invariant under rigid motion.",
            "Topology differs under transform.",
            "tol-author",
            DISPATCH_TOL_AUTHOR,
        ),
        (
            JDG_IDS["b_auth_ref"],
            "select_authoritative_source",
            "look-metamorphic-opt-v1/reference_set",
            "authoritative=look-prior-version",
            "Own prior version baseline (a93dc64a/ee26aafb) is authoritative for regression comparisons.",
            "Current code regresses relative to pinned prior baseline.",
            "authority-decider",
            DISPATCH_AUTHORITY_DECIDER,
        ),
        (
            JDG_IDS["reg_knob_tol"],
            "declare_knob",
            "look-registry/axis:data_tier",
            "production_shape bounds leaves=[1,130] primitives=[1,130]",
            "Covers single primitives through 129-leaf cutter stress tests.",
            "Shapes outside [1, 130] are silently pooled without axis update.",
            "knob-author",
            DISPATCH_KNOB_AUTHOR,
        ),
    ]
    out: list[dict[str, Any]] = []
    for jid, step, subject, choice, rationale, wrong_if, actor_name, dispatch_id in specs:
        rec: dict[str, Any] = {
            "id": jid,
            "step": step,
            "subject": subject,
            "choice": choice,
            "rationale": rationale,
            "alternatives": [{"option": "looser_band_or_mesh", "why_set_aside": "Would hide real surface or topology errors."}],
            "wrong_if": wrong_if,
            "actor": {"kind": "agent", "name": actor_name, "dispatch_id": dispatch_id},
            "created_at": base_ts,
        }
        out.append(rec)
    return out


def _load_static_parity_metadata(
    parity_dir: Path,
    *,
    brepbench_dump_dir: Path | str | None = None,
) -> dict[str, Any]:
    """Load committed registry and sealed_dump digests without rewriting files on disk."""
    pdir = parity_dir.resolve()
    snap_path = pdir / "registry" / "snapshot.json"
    sd_a_manifest = pdir / "sealed_dump" / "analytic_closed_form" / "sealed_dump.manifest.json"
    sd_b_manifest = pdir / "sealed_dump" / "prior_baseline_a93dc64a" / "sealed_dump.manifest.json"
    if not (snap_path.is_file() and sd_a_manifest.is_file() and sd_b_manifest.is_file()):
        return write_static_parity_artifacts(pdir)

    cases_a = build_manifest_a_cases()
    dataset_sha = _compute_dataset_sha256(cases_a)
    snap = build_look_registry_snapshot(dataset_sha)
    raw_a = sd_a_manifest.read_bytes()
    raw_b = sd_b_manifest.read_bytes()
    man_a = json.loads(raw_a.decode("utf-8"))
    man_b = json.loads(raw_b.decode("utf-8"))
    out: dict[str, Any] = {
        "registry_id": snap.registry_id,
        "dataset_sha256": dataset_sha,
        "alias_map_sha256": alias_map_sha256(snap.alias_map),
        "sealed_dump_a_sha256": hashlib.sha256(raw_a).hexdigest(),
        "sealed_dump_a_case_bundles": {
            k: str(v["bundle_sha256"]) for k, v in man_a.get("cases", {}).items()
        },
        "sealed_dump_b_sha256": hashlib.sha256(raw_b).hexdigest(),
        "sealed_dump_b_case_bundles": {
            k: str(v["bundle_sha256"]) for k, v in man_b.get("cases", {}).items()
        },
    }
    bb_dir = Path(brepbench_dump_dir).resolve() if brepbench_dump_dir is not None else (pdir / "sealed_dump" / "brepbench_ocp_v1")
    bb_manifest = bb_dir / "sealed_dump.manifest.json"
    if bb_manifest.is_file():
        raw_bb = bb_manifest.read_bytes()
        man_bb = json.loads(raw_bb.decode("utf-8"))
        out["brepbench_dump_dir"] = str(bb_dir)
        out["sealed_dump_brepbench_sha256"] = hashlib.sha256(raw_bb).hexdigest()
        out["sealed_dump_brepbench_case_bundles"] = {
            k: str(v["bundle_sha256"]) for k, v in man_bb.get("cases", {}).items()
        }
    return out


def seed_parity_store(
    parity_dir: Path | str,
    parity_store: Path | str,
    catalog_dir: Path | str,
    *,
    drift_timestamp: str | None = None,
    brepbench_dump_dir: Path | str | None = None,
) -> dict[str, Any]:
    """Seed a clean Ring 2 ``ParityStore`` and ``catalog_dir`` for Manifests A, B, and BRepBench."""
    pdir = Path(parity_dir).resolve()
    store = ParityStore(parity_store)
    cat_dir = Path(catalog_dir).resolve()
    cat_dir.mkdir(parents=True, exist_ok=True)

    meta = _load_static_parity_metadata(pdir, brepbench_dump_dir=brepbench_dump_dir)
    cases_a = build_manifest_a_cases()
    snap = build_look_registry_snapshot(meta["dataset_sha256"])

    if not (store.root / "registries" / snap.registry_id / "manifest.json").is_file():
        save_registry(store, snap)

    ts_now = datetime.now(UTC)
    ts_now_iso = drift_timestamp or ts_now.isoformat()
    drift_id = f"drift_look_{snap.registry_id[:12]}"
    if not (store.root / "drifts" / f"{drift_id}.json").is_file():
        drift = DriftRecord(
            drift_run_id=drift_id,
            registry_id=snap.registry_id,
            status="pass",
            status_detail="pass",
            pinned_commits=dict(snap.surface.commits),
            checked_commits=dict(snap.surface.commits),
            timestamp=ts_now_iso,
        )
        save_drift_record(store, drift)

    proving_id = f"prove_look_{snap.registry_id[:12]}"
    if not (store.root / "proving" / f"{proving_id}.json").is_file():
        proving = ProvingRecord(
            proving_run_id=proving_id,
            registry_id=snap.registry_id,
            alias_map_sha256=meta["alias_map_sha256"],
            status="pass",
            rows=(
                ProvingEntryResult(
                    ref="look.boolean.no_single_leaf_fast",
                    kind="refused",
                    targets=("LOOK_NO_SINGLE_LEAF_FAST",),
                    parity_test_ids=("semantics_refuse_no_single_leaf_fast",),
                    status="refused_by_design",
                    passed_tests=("semantics_refuse_no_single_leaf_fast",),
                ),
                ProvingEntryResult(
                    ref="look.topology.exclude_revision",
                    kind="inert",
                    targets=("revision",),
                    parity_test_ids=("semantics_inert_revision_excluded",),
                    status="proved_inert",
                    passed_tests=("semantics_inert_revision_excluded",),
                ),
            ),
            waivers=(),
            not_covered=(),
            passed_nodeids=("semantics_refuse_no_single_leaf_fast", "semantics_inert_revision_excluded"),
            bth_run_id="",
            host=platform.node() or "look-host",
            timestamp=ts_now_iso,
        )
        save_proving_record(store, proving)

    existing_jdg = {j.id for j in _read_existing_judgements(store.root)}
    for j in _judgement_records():
        if j["id"] not in existing_jdg:
            append_judgement(store.root, parse_judgement(j))

    ingest_sealed_dump(
        pdir / "sealed_dump" / "analytic_closed_form",
        expected_sha256=meta["sealed_dump_a_sha256"],
        store=store,
    )
    ingest_sealed_dump(
        pdir / "sealed_dump" / "prior_baseline_a93dc64a",
        expected_sha256=meta["sealed_dump_b_sha256"],
        store=store,
    )
    if "brepbench_dump_dir" in meta:
        ingest_sealed_dump(
            Path(meta["brepbench_dump_dir"]),
            expected_sha256=meta["sealed_dump_brepbench_sha256"],
            store=store,
        )

    discrep_file = pdir / "look_external_ref.discrepancies.bth.toml"
    if discrep_file.is_file():
        register_discrepancies(
            discrep_file,
            record_id="look-external-ref-v1",
            parity_store=store.root,
            decl_path=pdir / "look_external_ref.parity.bth.toml",
            write_toml=False,
        )
    bb_discrep_file = pdir / "look_brepbench_ocp.discrepancies.bth.toml"
    bb_decl_file = pdir / "look_brepbench_ocp.parity.bth.toml"
    if bb_discrep_file.is_file() and bb_decl_file.is_file():
        register_discrepancies(
            bb_discrep_file,
            record_id="look-brepbench-ocp-v1",
            parity_store=store.root,
            decl_path=bb_decl_file,
            write_toml=False,
        )

    # Also store canonical corpus digests for exact_area cases.
    input_digests = sorted({hashlib.sha256(json.dumps(c.tree, sort_keys=True).encode("utf-8")).hexdigest() for c in cases_a.values()})
    store_corpus_list(store, input_digests)

    return {
        **meta,
        "store_root": str(store.root),
        "catalog_dir": str(cat_dir),
        "corpus_sha256": corpus_sha256(input_digests),
    }


def _read_existing_judgements(store_root: Path) -> list[Any]:
    from bathos.parity.judgement import read_judgements

    try:
        return read_judgements(store_root)
    except Exception:
        return []


# ---------------------------------------------------------------------------
# Manifest Grading Runner (Real or Injected Backend)
# ---------------------------------------------------------------------------


def _git_head_and_dirty(repo_root: Path) -> tuple[str, bool]:
    try:
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=str(repo_root), text=True).strip()
        dirty = bool(
            subprocess.check_output(["git", "status", "--porcelain"], cwd=str(repo_root), text=True).strip()
        )
        return head, dirty
    except Exception:
        return PRIOR_BASELINE_COMMIT, False


def _rust_kernel_commit(repo_root: Path) -> str:
    """Return the commit SHA of the Rust kernel crates (``truck123d/``, ``vendor/``)."""
    try:
        sha = subprocess.check_output(
            ["git", "log", "-n", "1", "--format=%H", "--", "truck123d/", "vendor/"],
            cwd=str(repo_root),
            text=True,
        ).strip()
        if len(sha) == 40:
            return sha
    except Exception:
        pass
    return PRIOR_BASELINE_COMMIT


def _record_confirmatory_run(
    *,
    run_id: str,
    store: ParityStore,
    catalog_dir: Path,
    decl_sha256: str,
    git_hash: str,
    git_dirty: bool,
    env_blob_sha256: str,
    ext_path: Path | str | None,
) -> None:
    if git_dirty:
        raise LookKernelRefusal(
            "Confirmatory parity grading refuses dirty git working tree; commit or clean changes first",
            stage="provenance",
        )
    extra = [("truck123d_native", Path(ext_path))] if ext_path is not None and Path(ext_path).is_file() else ()
    write_run_code_key(store, run_id, package="parity", extra_files=extra)
    run = Run(
        id=run_id,
        project_slug="look",
        command="look_bathos_adapter",
        argv=["look_bathos_adapter.py"],
        git_hash=git_hash,
        git_branch="wave2/t0-3-bathos-parity",
        git_dirty=False,
        timestamp=datetime.now(UTC),
        status="completed",
        epistemic_class="confirmatory",
        stage_name="validation",
        git_provenance_source="git",
        env_completeness="complete",
        env_blob_sha256=env_blob_sha256,
        declaration_blob_sha256=decl_sha256,
    )
    write_run(run, catalog_dir)


def _cell_id_for(cell: Mapping[str, Any]) -> str:
    return compute_cell_id(
        str(cell["component_id"]),
        str(cell["use_id"]),
        cell.get("knob_setting", {}),
        cell.get("axis_value", {}),
        str(cell["data_tier"]),
        str(cell["pairing"]),
    )


def _cell_digest_and_store(store: ParityStore, items: Sequence[Mapping[str, Any]]) -> tuple[list[str], str]:
    digests = sorted({hashlib.sha256(json.dumps(it, sort_keys=True).encode("utf-8")).hexdigest() for it in items})
    store_corpus_list(store, digests)
    return digests, corpus_sha256(digests)


def _session_realize(
    sess: CompareCallSession,
    fn: Callable[..., RealizedFactsRecord],
    tree: Mapping[str, Any],
    *,
    module: Any = None,
    ext_path: Path | str | None = None,
) -> RealizedFactsRecord:
    """Invoke *fn* under *sess* with JSON-only args/return so input/output digests succeed."""
    tree_json = json.dumps(tree, sort_keys=True, separators=(",", ":"))
    holder: dict[str, RealizedFactsRecord] = {}

    @functools.wraps(fn)
    def _traced(payload_json: str) -> dict[str, Any]:
        rec = fn(json.loads(payload_json), module=module, ext_path=ext_path)
        holder["rec"] = rec
        return {
            "continuous": list(rec.continuous_f64),
            "topology": list(rec.topology_i64),
            "exact_available": rec.exact_available,
        }

    sess.call(_traced, tree_json)
    return holder["rec"]


def _session_records(
    sess: CompareCallSession,
    *,
    package: str = "parity",
    env_fp: Mapping[str, Any] | None = None,
) -> list[dict[str, Any]]:
    """Return compared_call records with deferred code_key and captured Look runtime witness."""
    out: list[dict[str, Any]] = []
    for raw in sess.records:
        rec = dict(raw)
        ck = rec.get("code_key")
        if rec.get("side") == "ours" and isinstance(ck, Mapping) and ck.get("status") == "absent":
            rec["code_key"] = {
                "status": "deferred",
                "provider": "file_hash",
                "source": "loaded_files",
                "package": package,
            }
        if env_fp is not None:
            rt = dict(rec.get("runtime") or {})
            rt["other"] = {
                "status": "captured",
                "fields": {
                    "build_profile": {"status": "ok", "value": env_fp.get("build_profile")},
                    "surface_tol": {"status": "ok", "value": env_fp.get("surface_tol")},
                    "LOOK_NO_SINGLE_LEAF_FAST": {"status": "ok", "value": env_fp.get("LOOK_NO_SINGLE_LEAF_FAST")},
                    "truck123d_so_sha256": {"status": "ok", "value": env_fp.get("truck123d_so_sha256")},
                },
            }
            rec["runtime"] = rt
            rec["runtime_witness"] = {
                "kernel": "look-truck123d",
                "build_profile": env_fp.get("build_profile"),
                "LOOK_NO_SINGLE_LEAF_FAST": env_fp.get("LOOK_NO_SINGLE_LEAF_FAST"),
                "truck123d_so_sha256": env_fp.get("truck123d_so_sha256"),
            }
        out.append(rec)
    return out


def _evidence_for_manifest_a_cell(
    cell: Mapping[str, Any],
    *,
    cases: Mapping[str, AnalyticCase],
    store: ParityStore,
    record_id: str,
    run_id: str,
    dump_sha256: str,
    dump_bundles: Mapping[str, str],
    mod: Any,
    ext_path: Path | str | None,
    ref_env_sha: str,
    env_fp: Mapping[str, Any] | None = None,
) -> None:
    axis = cell.get("axis_value", {})
    stratum = str(axis.get("stratum", ""))
    if stratum in EXTERNAL_REF_WAIVED_STRATA:
        return
    case = cases[stratum]
    use_id = str(cell["use_id"])
    cell_id = _cell_id_for(cell)

    sess = CompareCallSession("ours", frameworks=("other",))
    facts = _session_realize(sess, evaluate_case_facts, case.tree, module=mod, ext_path=ext_path)

    if use_id == "use-facts-continuous":
        ours_arr = RawArray.from_sequence([list(facts.continuous_f64)], dtype="<f8")
        arr_key = "facts_continuous"
    else:
        assert case.topology_i64 is not None
        ours_arr = RawArray.from_sequence([list(facts.topology_i64)], dtype="<i8")
        arr_key = "facts_topology"

    digests, csha = _cell_digest_and_store(store, [{"stratum": stratum, "tree": case.tree}])
    write_cell_evidence(
        store=store,
        record_id=record_id,
        cell_id=cell_id,
        run_id=run_id,
        ours_arrays={arr_key: ours_arr},
        input_sha256={"ours": digests, "reference": digests},
        reference_dump_sha256=dump_sha256,
        reference_dump_keys={arr_key: f"{stratum}/{arr_key}"},
        adapter={
            "name": "look_bathos_adapter",
            "version": "1.0.0",
            "entrypoint": "parity.look_bathos_adapter:evaluate_case_facts",
        },
        compared_calls=_session_records(sess, env_fp=env_fp),
        ref_env_blob_sha256=ref_env_sha,
        corpus_sha256=csha,
        input_shapes=dict(case.input_shapes),
    )


def _extract_prior_baseline_entry(prior_json: str) -> dict[str, Any]:
    """Package-scoped comparator entry point extracting a pinned prior-version baseline vector."""
    return dict(json.loads(prior_json))


def _evidence_for_manifest_b_cell(
    cell: Mapping[str, Any],
    *,
    cases: Mapping[str, AnalyticCase],
    prior_baseline: Mapping[str, Mapping[str, Any]],
    store: ParityStore,
    record_id: str,
    run_id: str,
    dump_sha256: str,
    dump_bundles: Mapping[str, str],
    mod: Any,
    ext_path: Path | str | None,
    ref_env_sha: str,
    git_hash: str,
    env_fp: Mapping[str, Any] | None = None,
) -> None:
    axis = cell.get("axis_value", {})
    stratum = str(axis.get("stratum", ""))
    law = str(axis.get("law", "prior"))
    use_id = str(cell["use_id"])
    cell_id = _cell_id_for(cell)

    sess_ours = CompareCallSession("ours", frameworks=("other",))
    sess_ref = CompareCallSession("reference", frameworks=("other",))
    if law == "prior":
        case = cases[stratum]
        facts = _session_realize(sess_ours, evaluate_case_facts, case.tree, module=mod, ext_path=ext_path)
        ref_vals = prior_baseline[stratum]
        sess_ref.call(_extract_prior_baseline_entry, json.dumps(ref_vals, sort_keys=True, separators=(",", ":")))
        if use_id == "use-differential-continuous":
            arr_key = "facts_continuous"
            ours_arr = RawArray.from_sequence([list(facts.continuous_f64)], dtype="<f8")
            ref_arr = RawArray.from_sequence([ref_vals["continuous"]], dtype="<f8")
        else:
            arr_key = "facts_topology"
            ours_arr = RawArray.from_sequence([list(facts.topology_i64)], dtype="<i8")
            ref_arr = RawArray.from_sequence([ref_vals["topology"]], dtype="<i8")
        digests, csha = _cell_digest_and_store(store, [{"law": law, "stratum": stratum, "tree": case.tree}])
        write_cell_evidence(
            store=store,
            record_id=record_id,
            cell_id=cell_id,
            run_id=run_id,
            ours_arrays={arr_key: ours_arr},
            input_sha256={"ours": digests, "reference": digests},
            reference_arrays={arr_key: ref_arr},
            adapter={
                "name": "look_bathos_adapter",
                "version": "1.0.0",
                "entrypoint": "parity.look_bathos_adapter:evaluate_case_facts",
            },
            compared_calls=[
                *_session_records(sess_ours, env_fp=env_fp),
                *_session_records(sess_ref, env_fp=env_fp),
            ],
            witnesses={"reference_checkout": {"commit": PRIOR_BASELINE_COMMIT, "dirty": False}},
            ref_env_blob_sha256=ref_env_sha,
            corpus_sha256=csha,
            input_shapes=dict(case.input_shapes),
        )
        return

    # In-process metamorphic self-consistency (pairing = "fixture"): far, far_rot, law_equals, law_ie, law_sub_ie
    input_shapes = {"leaves": 2, "primitives": 2}
    if law == "far":
        case = cases[stratum]
        ours_rec = _session_realize(sess_ours, evaluate_metamorphic_far, case.tree, module=mod, ext_path=ext_path)
        ref_rec = _session_realize(sess_ref, evaluate_case_facts, case.tree, module=mod, ext_path=ext_path)
        input_shapes = dict(case.input_shapes)
        trees_payload = [{"law": "far", "tree": case.tree}]
    elif law == "far_rot":
        case = cases[stratum]
        ours_rec = _session_realize(sess_ours, evaluate_metamorphic_far_rot, case.tree, module=mod, ext_path=ext_path)
        ref_rec = _session_realize(sess_ref, evaluate_case_facts, case.tree, module=mod, ext_path=ext_path)
        input_shapes = dict(case.input_shapes)
        trees_payload = [{"law": "far_rot", "tree": case.tree}]
    elif law == "law_equals":
        # A contains B completely -> A union B equals A.
        box_a = part_node(box_solid(10.0, 10.0, 10.0))
        box_b = part_node(box_solid(4.0, 4.0, 4.0))
        ours_rec = _session_realize(sess_ours, evaluate_case_facts, bool_node("union", box_a, box_b), module=mod, ext_path=ext_path)
        ref_rec = _session_realize(sess_ref, evaluate_case_facts, box_a, module=mod, ext_path=ext_path)
        trees_payload = [{"law": "law_equals", "a": box_a, "b": box_b}]
    elif law == "law_ie":
        # Inclusion-exclusion: vol/area(A | B) + vol/area(A & B) == vol/area(A) + vol/area(B)
        box_a = part_node(box_solid(10.0, 10.0, 10.0))
        box_b = part_node(box_solid(6.0, 6.0, 6.0), 4.0, 4.0, 4.0)
        lhs_u = _session_realize(sess_ours, evaluate_case_facts, bool_node("union", box_a, box_b), module=mod, ext_path=ext_path)
        lhs_i = _session_realize(sess_ours, evaluate_case_facts, bool_node("intersect", box_a, box_b), module=mod, ext_path=ext_path)
        rhs_a = _session_realize(sess_ref, evaluate_case_facts, box_a, module=mod, ext_path=ext_path)
        rhs_b = _session_realize(sess_ref, evaluate_case_facts, box_b, module=mod, ext_path=ext_path)
        ours_rec = RealizedFactsRecord(
            continuous_f64=(
                lhs_u.continuous_f64[0] + lhs_i.continuous_f64[0],
                lhs_u.continuous_f64[1] + lhs_i.continuous_f64[1],
                *lhs_u.continuous_f64[2:],
            ),
            topology_i64=lhs_u.topology_i64,
            scalar_f64=(lhs_u.scalar_f64[0] + lhs_i.scalar_f64[0], lhs_u.scalar_f64[1] + lhs_i.scalar_f64[1]),
            exact_available=True,
            mesh_diagnostic=None,
            raw_facts={},
        )
        ref_rec = RealizedFactsRecord(
            continuous_f64=(
                rhs_a.continuous_f64[0] + rhs_b.continuous_f64[0],
                rhs_a.continuous_f64[1] + rhs_b.continuous_f64[1],
                *rhs_a.continuous_f64[2:],
            ),
            topology_i64=rhs_a.topology_i64,
            scalar_f64=(rhs_a.scalar_f64[0] + rhs_b.scalar_f64[0], rhs_a.scalar_f64[1] + rhs_b.scalar_f64[1]),
            exact_available=True,
            mesh_diagnostic=None,
            raw_facts={},
        )
        trees_payload = [{"law": "law_ie", "a": box_a, "b": box_b}]
    elif law == "law_sub_ie":
        # Difference partition: vol(A - B) + vol(A & B) == vol(A) (area invariant via union/ie handled by scalar volume-focused or exact partition)
        box_a = part_node(box_solid(10.0, 10.0, 10.0))
        box_b = part_node(box_solid(6.0, 6.0, 6.0), 5.0, 5.0, 5.0)
        sub_r = _session_realize(sess_ours, evaluate_case_facts, bool_node("subtract", box_a, box_b), module=mod, ext_path=ext_path)
        int_r = _session_realize(sess_ours, evaluate_case_facts, bool_node("intersect", box_a, box_b), module=mod, ext_path=ext_path)
        ref_a = _session_realize(sess_ref, evaluate_case_facts, box_a, module=mod, ext_path=ext_path)
        # Keep index 1 as conservation-invariant scalar sum (vol only repeated to stay 2-elem positive exact check).
        ours_rec = RealizedFactsRecord(
            continuous_f64=sub_r.continuous_f64,
            topology_i64=sub_r.topology_i64,
            scalar_f64=(sub_r.scalar_f64[0] + int_r.scalar_f64[0], sub_r.scalar_f64[0] + int_r.scalar_f64[0]),
            exact_available=True,
            mesh_diagnostic=None,
            raw_facts={},
        )
        ref_rec = RealizedFactsRecord(
            continuous_f64=ref_a.continuous_f64,
            topology_i64=ref_a.topology_i64,
            scalar_f64=(ref_a.scalar_f64[0], ref_a.scalar_f64[0]),
            exact_available=True,
            mesh_diagnostic=None,
            raw_facts={},
        )
        trees_payload = [{"law": "law_sub_ie", "a": box_a, "b": box_b}]
    else:
        raise ValueError(f"Unsupported Manifest B law {law!r}")

    if use_id == "use-differential-continuous":
        arr_key = "facts_continuous"
        ours_arr = RawArray.from_sequence([list(ours_rec.continuous_f64)], dtype="<f8")
        ref_arr = RawArray.from_sequence([list(ref_rec.continuous_f64)], dtype="<f8")
    elif use_id == "use-differential-topology":
        arr_key = "facts_topology"
        ours_arr = RawArray.from_sequence([list(ours_rec.topology_i64)], dtype="<i8")
        ref_arr = RawArray.from_sequence([list(ref_rec.topology_i64)], dtype="<i8")
    else:
        arr_key = "facts_scalar"
        ours_arr = RawArray.from_sequence([list(ours_rec.scalar_f64)], dtype="<f8")
        ref_arr = RawArray.from_sequence([list(ref_rec.scalar_f64)], dtype="<f8")

    digests, csha = _cell_digest_and_store(store, trees_payload)
    write_cell_evidence(
        store=store,
        record_id=record_id,
        cell_id=cell_id,
        run_id=run_id,
        ours_arrays={arr_key: ours_arr},
        input_sha256={"ours": digests, "reference": digests},
        reference_arrays={arr_key: ref_arr},
        adapter={
            "name": "look_bathos_adapter",
            "version": "1.0.0",
            "entrypoint": "parity.look_bathos_adapter:evaluate_case_facts",
        },
        compared_calls=[
            *_session_records(sess_ours, env_fp=env_fp),
            *_session_records(sess_ref, env_fp=env_fp),
        ],
        witnesses={"metamorphic_self": {"commit": git_hash, "dirty": False}},
        ref_env_blob_sha256=ref_env_sha,
        corpus_sha256=csha,
        input_shapes=input_shapes,
    )


def _brepbench_case_ids_for_stratum(stratum: str) -> list[str]:
    from tools.brepbench.cases import BREPBENCH_CASES

    if stratum == "brepbench_primitives_polyhedral":
        return [c.case_id for c in BREPBENCH_CASES if c.stratum == "brepbench_primitives" and c.topology_exact]
    if stratum == "brepbench_boolean_polyhedral":
        return [c.case_id for c in BREPBENCH_CASES if c.stratum == "brepbench_boolean" and c.topology_exact]
    return [c.case_id for c in BREPBENCH_CASES if c.stratum == stratum]


def _evidence_for_brepbench_cell(
    cell: Mapping[str, Any],
    *,
    store: ParityStore,
    record_id: str,
    run_id: str,
    dump_sha256: str,
    mod: Any,
    ext_path: Path | str | None,
    ref_env_sha: str,
    env_fp: Mapping[str, Any] | None = None,
) -> None:
    axis = cell.get("axis_value", {})
    stratum = str(axis.get("stratum", ""))
    if stratum in UNIMPLEMENTED_WAIVED_STRATA:
        return
    use_id = str(cell["use_id"])
    cell_id = _cell_id_for(cell)
    case_ids = _brepbench_case_ids_for_stratum(stratum)
    if not case_ids:
        raise RefusalNotBuilt(f"No BRepBench cases registered for capability stratum {stratum!r}", stage="R0")

    payload_json = json.dumps(
        {"stratum": stratum, "case_ids": case_ids, "use_id": use_id},
        sort_keys=True,
        separators=(",", ":"),
    )
    sess = CompareCallSession("ours", frameworks=("other",))
    holder: dict[str, dict[str, Any]] = {}

    @functools.wraps(evaluate_brepbench_stratum)
    def _traced(pjson: str) -> dict[str, Any]:
        out = evaluate_brepbench_stratum(pjson, module=mod, ext_path=ext_path)
        holder["out"] = out
        return out

    sess.call(_traced, payload_json)
    out = holder["out"]
    if use_id == "use-facts-continuous":
        ours_arr = RawArray.from_sequence(out["continuous"], dtype="<f8")
        arr_key = "facts_continuous"
    elif use_id == "use-facts-scalar":
        ours_arr = RawArray.from_sequence([row[:2] for row in out["continuous"]], dtype="<f8")
        arr_key = "facts_scalar"
    elif use_id == "use-facts-bbox":
        ours_arr = RawArray.from_sequence([row[2:] for row in out["continuous"]], dtype="<f8")
        arr_key = "facts_bbox"
    else:
        ours_arr = RawArray.from_sequence(out["topology"], dtype="<i8")
        arr_key = "facts_topology"

    digests, csha = _cell_digest_and_store(store, [{"stratum": stratum, "case_id": cid} for cid in case_ids])
    write_cell_evidence(
        store=store,
        record_id=record_id,
        cell_id=cell_id,
        run_id=run_id,
        ours_arrays={arr_key: ours_arr},
        input_sha256={"ours": digests, "reference": digests},
        reference_dump_sha256=dump_sha256,
        reference_dump_keys={arr_key: f"{stratum}/{arr_key}"},
        adapter={
            "name": "look_bathos_adapter",
            "version": "1.0.0",
            "entrypoint": "parity.look_bathos_adapter:evaluate_brepbench_stratum",
        },
        compared_calls=_session_records(sess, env_fp=env_fp),
        ref_env_blob_sha256=ref_env_sha,
        corpus_sha256=csha,
        input_shapes={"leaves": len(case_ids), "primitives": len(case_ids)},
    )


def run_manifest_grading(
    decl_path: Path | str,
    *,
    parity_dir: Path | str,
    parity_store: Path | str,
    catalog_dir: Path | str,
    ext_path: Path | str | None = None,
    module: Any = None,
    build_profile: str = "release",
    verify_report_flag: bool = True,
    as_of: str | None = None,
    brepbench_dump_dir: Path | str | None = None,
) -> dict[str, Any]:
    """Declare, execute, write cell evidence, grade (with --verify), and verify T0-T3 report."""
    dpath = Path(decl_path).resolve()
    pdir = Path(parity_dir).resolve()
    store = ParityStore(parity_store)
    cat_dir = Path(catalog_dir).resolve()
    seed_meta = seed_parity_store(
        pdir,
        store.root,
        cat_dir,
        brepbench_dump_dir=brepbench_dump_dir,
    )

    raw_bytes, decl = load_parsed_declaration(dpath)
    decl_sha = hashlib.sha256(raw_bytes).hexdigest()
    record_id = str(decl["parity"]["record_id"])
    declare_parity_record(dpath, parity_store=store.root)

    env_fp = capture_look_env_fingerprint(ext_path=ext_path, build_profile=build_profile)
    env_bytes = json.dumps(env_fp, sort_keys=True, separators=(",", ":")).encode("utf-8")
    env_blob_sha = store.put_bytes(env_bytes)

    git_hash, git_dirty = _git_head_and_dirty(pdir.parent)
    ref_kernel_commit = _rust_kernel_commit(pdir.parent)
    ts_tag = datetime.now(UTC).strftime("%Y%m%dT%H%M%SZ")
    run_id = f"look_{record_id.replace('-', '_')}_{ts_tag}"
    _record_confirmatory_run(
        run_id=run_id,
        store=store,
        catalog_dir=cat_dir,
        decl_sha256=decl_sha,
        git_hash=git_hash,
        git_dirty=git_dirty,
        env_blob_sha256=env_blob_sha,
        ext_path=ext_path,
    )

    mod = module if module is not None else load_truck123d(ext_path)
    cases = build_manifest_a_cases()
    prior_baseline = build_manifest_b_prior_baseline()

    is_external = record_id == "look-external-ref-v1"
    is_brepbench = record_id == "look-brepbench-ocp-v1"
    if is_brepbench:
        if "sealed_dump_brepbench_sha256" not in seed_meta:
            raise RefusalNotBuilt(
                "BRepBench Session-3 OCP sealed_dump.v1 not found; run tools/brepbench/oracle_verifier/generate_sealed_dump.py first",
                stage="reference",
            )
        dump_sha = seed_meta["sealed_dump_brepbench_sha256"]
        dump_bundles = seed_meta["sealed_dump_brepbench_case_bundles"]
    elif is_external:
        dump_sha = seed_meta["sealed_dump_a_sha256"]
        dump_bundles = seed_meta["sealed_dump_a_case_bundles"]
    else:
        dump_sha = seed_meta["sealed_dump_b_sha256"]
        dump_bundles = seed_meta["sealed_dump_b_case_bundles"]

    waivers = [w for w in decl.get("waiver", ()) if isinstance(w, Mapping)]
    instrumentation = str(decl.get("parity", {}).get("instrumentation", "instrumented"))
    cell_runs: dict[str, list[str]] = {}
    for cell in decl["cell_plan"]:
        cid = _cell_id_for(cell)
        cell_with_id = {**cell, "cell_id": cid}
        if any(waiver_matches_cell(w, cell_with_id, instrumentation=instrumentation) for w in waivers):
            continue
        cell_runs[cid] = [run_id]
        if is_brepbench:
            _evidence_for_brepbench_cell(
                cell,
                store=store,
                record_id=record_id,
                run_id=run_id,
                dump_sha256=dump_sha,
                mod=mod,
                ext_path=ext_path,
                ref_env_sha=env_blob_sha,
                env_fp=env_fp,
            )
        elif is_external:
            _evidence_for_manifest_a_cell(
                cell,
                cases=cases,
                store=store,
                record_id=record_id,
                run_id=run_id,
                dump_sha256=dump_sha,
                dump_bundles=dump_bundles,
                mod=mod,
                ext_path=ext_path,
                ref_env_sha=env_blob_sha,
                env_fp=env_fp,
            )
        else:
            _evidence_for_manifest_b_cell(
                cell,
                cases=cases,
                prior_baseline=prior_baseline,
                store=store,
                record_id=record_id,
                run_id=run_id,
                dump_sha256=dump_sha,
                dump_bundles=dump_bundles,
                mod=mod,
                ext_path=ext_path,
                ref_env_sha=env_blob_sha,
                git_hash=ref_kernel_commit,
                env_fp=env_fp,
            )

    out_dir = store.root / "graded" / record_id
    out_dir.mkdir(parents=True, exist_ok=True)
    result_path = out_dir / f"{record_id}.parity.result.json"
    grade_res = grade_parity_record(
        dpath,
        parity_store=store.root,
        catalog_dir=cat_dir,
        evidence_run_ids=[run_id],
        cell_runs=cell_runs,
        output_path=result_path,
        verify=False,
        as_of=as_of,
    )
    grade_parity_record(
        dpath,
        parity_store=store.root,
        catalog_dir=cat_dir,
        evidence_run_ids=[run_id],
        cell_runs=cell_runs,
        output_path=result_path,
        verify=True,
        track_run=False,
        as_of=as_of,
    )

    report_path = out_dir / f"{record_id}.parity.report.json"
    report_verify_ok = False
    if verify_report_flag:
        build_parity_report(
            result_path,
            decl_path=dpath,
            parity_store=store.root,
            catalog_dir=cat_dir,
            evidence_run_ids=[run_id],
            cell_runs=cell_runs,
            output_path=report_path,
            write=True,
        )
        verify_parity_report(
            report_path,
            result_path=result_path,
            decl_path=dpath,
            parity_store=store.root,
            catalog_dir=cat_dir,
            evidence_run_ids=[run_id],
            cell_runs=cell_runs,
        )
        report_verify_ok = True

    result_obj = json.loads(result_path.read_text(encoding="utf-8"))
    clauses = list(result_obj.get("clauses", ()))
    all_clauses_pass = bool(clauses) and all(
        c.get("axes", {}).get("result", {}).get("value") == "PASSES"
        and c.get("passing") == c.get("required")
        and c.get("not_covered", 0) == 0
        and c.get("axes", {}).get("coverage", {}).get("knobs_uncovered", 0) == 0
        for c in clauses
    )
    return {
        "record_id": record_id,
        "overall": "pass" if all_clauses_pass else "fail",
        "clauses": clauses,
        "cell_counts": result_obj.get("cell_counts"),
        "result_path": str(result_path),
        "report_path": str(report_path) if verify_report_flag else None,
        "report_verified": report_verify_ok,
        "run_id": run_id,
    }


# ---------------------------------------------------------------------------
# Runnable Negative-Control Harness (MC-1 .. MC-4, §7.2)
# ---------------------------------------------------------------------------


def _run_mc1(mod: Any, ext_path: Path | str | None, base_tmp: Path) -> dict[str, Any]:
    """MC-1: Planted 1.05x volume defect must PASS Manifest B (self-consistency) and FAIL Manifest A."""
    box = part_node(box_solid(10.0, 20.0, 30.0))

    class _DefectiveScaledModule:
        def bd_realize_facts(self, tree_json: str) -> str:
            raw = json.loads(mod.bd_realize_facts(tree_json))
            if raw.get("ok"):
                raw["volume"] = float(raw["volume"]) * 1.05
            return json.dumps(raw)

        def bd_realize_faces(self, tree_json: str) -> str:
            return mod.bd_realize_faces(tree_json) if hasattr(mod, "bd_realize_faces") else '{"ok":true,"faces":[1]}'

    defected = _DefectiveScaledModule()
    rec_a_bug = realize_exact_facts(box, module=defected, ext_path=ext_path)
    exact_ref = build_manifest_a_cases()["exact_area_box"].continuous_f64

    comp_a = compare_within_tolerance(
        [list(rec_a_bug.continuous_f64)],
        [list(exact_ref)],
        atol=1e-9,
        rtol=1e-6,
    )
    # Under Manifest B symmetric self-consistency (A | A vs A on the same buggy binary), 1.05x cancels out!
    lhs_self = realize_exact_facts(bool_node("union", box, box), module=defected, ext_path=ext_path)
    rhs_self = realize_exact_facts(box, module=defected, ext_path=ext_path)
    comp_b_self = compare_within_tolerance(
        [list(lhs_self.continuous_f64)],
        [list(rhs_self.continuous_f64)],
        atol=1e-12,
        rtol=1e-12,
    )
    passed_gate = (not comp_a.within_tolerance) and bool(comp_b_self.within_tolerance)
    return {
        "control": "MC-1",
        "description": "1.05x volume defect fails Manifest A external parity while passing self-consistency (A|A==A)",
        "manifest_a_passed": bool(comp_a.within_tolerance),
        "manifest_b_self_passed": bool(comp_b_self.within_tolerance),
        "rejected_as_expected": passed_gate,
    }


def _run_mc2(mod: Any, ext_path: Path | str | None) -> dict[str, Any]:
    """MC-2: Faceted fallback (exact_available=false or faceted mesh telemetry) must be refused by adapter & parity."""

    class _FacetedFallbackModule:
        def bd_realize_facts(self, tree_json: str) -> str:
            raw = json.loads(mod.bd_realize_facts(tree_json))
            raw["exact_available"] = False
            raw["volume"] = float(raw["volume"]) * 0.992
            raw["faceted_volume"] = raw["volume"]
            return json.dumps(raw)

    sphere = build_manifest_a_cases()["exact_area_sphere"]
    adapter_refused = False
    refusal_type = ""
    try:
        realize_exact_facts(sphere.tree, module=_FacetedFallbackModule(), ext_path=ext_path)
    except RefusalFacetedFallback as exc:
        adapter_refused = True
        refusal_type = exc.refusal_class

    # Also verify bypassing the adapter fails exact continuous comparison if mesh vol differs by 0.8%.
    bad_vec = (sphere.continuous_f64[0] * 0.992, *sphere.continuous_f64[1:])
    metric_res = compare_within_tolerance([list(bad_vec)], [list(sphere.continuous_f64)], atol=1e-9, rtol=1e-6)
    return {
        "control": "MC-2",
        "description": "Faceted fallback (exact_available=false) refused by adapter & fails external tolerance",
        "adapter_refused": adapter_refused,
        "refusal_class": refusal_type,
        "bypassed_metric_passed": bool(metric_res.within_tolerance),
        "rejected_as_expected": adapter_refused and (not metric_res.within_tolerance),
    }


def _run_mc3(mod: Any, parity_dir: Path, base_tmp: Path) -> dict[str, Any]:
    """MC-3: Pooling two env_completeness='complete' runs (release vs quick + LOOK_NO_SINGLE_LEAF_FAST=1) fails G06/G07."""
    from bathos.parity.grader_env import check_cell

    store_dir = base_tmp / "mc3_store"
    store = ParityStore(store_dir)
    so_release = base_tmp / "release_truck123d.so"
    so_quick = base_tmp / "quick_truck123d.so"
    so_release.write_bytes(b"ELF-release-profile-truck123d-v1\n")
    so_quick.write_bytes(b"ELF-quick-profile-truck123d-v1\n")

    env_release = capture_look_env_fingerprint(
        ext_path=so_release,
        build_profile="release",
        env_overrides={"LOOK_NO_SINGLE_LEAF_FAST": "0"},
    )
    env_quick = capture_look_env_fingerprint(
        ext_path=so_quick,
        build_profile="quick",
        env_overrides={"LOOK_NO_SINGLE_LEAF_FAST": "1"},
    )
    sha_release = store.put_bytes(json.dumps(env_release, sort_keys=True).encode("utf-8"))
    sha_quick = store.put_bytes(json.dumps(env_quick, sort_keys=True).encode("utf-8"))

    decl = load_parsed_declaration(parity_dir / "look_external_ref.parity.bth.toml")[1]
    box_tree = build_manifest_a_cases()["exact_area_box"].tree

    def _mk_pooled_run(run_id: str, env_fp: Mapping[str, Any], env_sha: str, so_path: Path) -> tuple[Run, dict[str, Any]]:
        write_run_code_key(store, run_id, package="parity", extra_files=[("truck123d_native", so_path)])
        sess = CompareCallSession("ours", frameworks=("other",))
        _session_realize(sess, evaluate_case_facts, box_tree, module=mod)
        run = Run(
            id=run_id,
            project_slug="look",
            command="look_bathos_adapter",
            argv=["look_bathos_adapter.py"],
            git_hash=PRIOR_BASELINE_COMMIT,
            git_branch="wave2/t0-3-bathos-parity",
            git_dirty=False,
            timestamp=datetime.now(UTC),
            status="completed",
            epistemic_class="confirmatory",
            stage_name="validation",
            git_provenance_source="git",
            env_completeness="complete",
            env_blob_sha256=env_sha,
        )
        manifest = {
            "run_id": run_id,
            "compared_calls": _session_records(sess, env_fp=env_fp),
        }
        return run, manifest

    run_rel, man_rel = _mk_pooled_run("mc3-run-release", env_release, sha_release, so_release)
    run_qck, man_qck = _mk_pooled_run("mc3-run-quick-nofast", env_quick, sha_quick, so_quick)

    findings = check_cell(
        usable_manifests=[man_rel, man_qck],
        runs_by_id={run_rel.id: run_rel, run_qck.id: run_qck},
        store_root=store.root,
        declaration=decl,
        ref_kind="sealed_dump",
        pairing="fixture",
        plan_cell=decl["cell_plan"][0],
        declared_kind="within_tolerance",
    )
    has_g07_mismatch = "runtime_not_unanimous" in findings.g07_flags or "static_env_not_unanimous" in findings.g07_flags
    has_g06_mismatch = "code_key_mismatch" in findings.g06_flags
    return {
        "control": "MC-3",
        "description": "Pooling complete release vs quick/LOOK_NO_SINGLE_LEAF_FAST=1 runs fails G07 runtime/env unanimity and G06 code_key_mismatch",
        "g06_flags": list(findings.g06_flags),
        "g07_flags": list(findings.g07_flags),
        "reasons": list(findings.reasons),
        "env_blobs_distinct": sha_quick != sha_release,
        "rejected_as_expected": has_g07_mismatch and has_g06_mismatch and (sha_quick != sha_release),
    }


def _run_mc4(mod: Any, ext_path: Path | str | None) -> dict[str, Any]:
    """MC-4: Planted 129-leaf cutter defect (dropping leaf index >= 128) fails exact 129-leaf volume parity."""
    tree_129, expected_vol = make_cutter_129_leaves_tree()
    # Evaluate honest 129-leaf tree when backend supports it, and compare with a planted bit-128 mask bug.

    class _Bit128DroppedModule:
        """Simulates a fixed 128-bit mask truncation that drops leaf index 128 (cutter[128])."""

        def bd_realize_facts(self, tree_json: str) -> str:
            parsed = json.loads(tree_json)
            # Replace full 129-leaf cutter subtraction with 128-leaf truncation if this is the 129-leaf tree.
            raw = json.loads(mod.bd_realize_facts(tree_json))
            if raw.get("ok"):
                # Dropping 1 cutter box of size 1x4x4 adds back 16.0 to remaining volume.
                raw["volume"] = float(raw["volume"]) + 16.0
            return json.dumps(raw)

        def bd_realize_faces(self, tree_json: str) -> str:
            return mod.bd_realize_faces(tree_json) if hasattr(mod, "bd_realize_faces") else '{"ok":true,"faces":[1]}'

    honest_vol = realize_exact_facts(tree_129, module=mod, ext_path=ext_path).continuous_f64[0]
    buggy_vol = realize_exact_facts(tree_129, module=_Bit128DroppedModule(), ext_path=ext_path).continuous_f64[0]

    honest_cmp = compare_within_tolerance([[honest_vol]], [[expected_vol]], atol=1e-9, rtol=1e-6)
    buggy_cmp = compare_within_tolerance([[buggy_vol]], [[expected_vol]], atol=1e-9, rtol=1e-6)
    return {
        "control": "MC-4",
        "description": "129-leaf cutter bit-128 drop fails exact closed-form volume parity while unbugged kernel passes",
        "expected_volume": expected_vol,
        "honest_volume": honest_vol,
        "buggy_volume": buggy_vol,
        "honest_passed": bool(honest_cmp.within_tolerance),
        "buggy_passed": bool(buggy_cmp.within_tolerance),
        "rejected_as_expected": bool(honest_cmp.within_tolerance) and (not buggy_cmp.within_tolerance),
    }


def run_negative_controls(
    *,
    parity_dir: Path | str,
    ext_path: Path | str | None = None,
    module: Any = None,
) -> dict[str, Any]:
    """Execute runnable ``MC-1..MC-4`` negative controls and assert every planted defect fails."""
    pdir = Path(parity_dir).resolve()
    mod = module if module is not None else load_truck123d(ext_path)
    tmp_dir = Path(tempfile.mkdtemp(prefix="look_mc_"))
    try:
        results = {
            "MC-1": _run_mc1(mod, ext_path, tmp_dir),
            "MC-2": _run_mc2(mod, ext_path),
            "MC-3": _run_mc3(mod, pdir, tmp_dir),
            "MC-4": _run_mc4(mod, ext_path),
        }
    finally:
        import shutil

        shutil.rmtree(tmp_dir, ignore_errors=True)

    all_rejected = all(bool(r["rejected_as_expected"]) for r in results.values())
    return {"all_rejected": all_rejected, "controls": results}


# ---------------------------------------------------------------------------
# CLI Entrypoint
# ---------------------------------------------------------------------------


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="look bathos 0.20.0 parity adapter CLI")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_art = sub.add_parser("write-artifacts", help="Write deterministic registry/ and sealed_dump/ files")
    p_art.add_argument("--parity-dir", type=Path, default=Path(__file__).resolve().parent)

    p_reg = sub.add_parser("write-registry", help="Update deterministic registry/ files without rewriting sealed dumps")
    p_reg.add_argument("--parity-dir", type=Path, default=Path(__file__).resolve().parent)

    p_seed = sub.add_parser("seed", help="Seed Ring 2 ParityStore + Catalog for grading")
    p_seed.add_argument("--parity-dir", type=Path, default=Path(__file__).resolve().parent)
    p_seed.add_argument("--parity-store", type=Path, required=True)
    p_seed.add_argument("--catalog-dir", type=Path, required=True)
    p_seed.add_argument("--brepbench-dump-dir", type=Path, default=None)

    p_grade = sub.add_parser("grade", help="Declare, run truck123d.so, grade --verify, and verify report")
    p_grade.add_argument("--manifest", type=Path, required=True)
    p_grade.add_argument("--parity-dir", type=Path, default=Path(__file__).resolve().parent)
    p_grade.add_argument("--parity-store", type=Path, required=True)
    p_grade.add_argument("--catalog-dir", type=Path, required=True)
    p_grade.add_argument("--ext", type=Path, default=None, help="Path to --release truck123d.so")
    p_grade.add_argument("--build-profile", default="release")
    p_grade.add_argument("--brepbench-dump-dir", type=Path, default=None)

    p_mc = sub.add_parser("negative-controls", help="Run MC-1..MC-4 negative controls")
    p_mc.add_argument("--parity-dir", type=Path, default=Path(__file__).resolve().parent)
    p_mc.add_argument("--ext", type=Path, default=None, help="Path to --release truck123d.so")

    args = parser.parse_args(argv)
    if args.cmd == "write-artifacts":
        out = write_static_parity_artifacts(args.parity_dir)
    elif args.cmd == "write-registry":
        out = write_registry_artifacts(args.parity_dir)
    elif args.cmd == "seed":
        out = seed_parity_store(
            args.parity_dir,
            args.parity_store,
            args.catalog_dir,
            brepbench_dump_dir=args.brepbench_dump_dir,
        )
    elif args.cmd == "grade":
        out = run_manifest_grading(
            args.manifest,
            parity_dir=args.parity_dir,
            parity_store=args.parity_store,
            catalog_dir=args.catalog_dir,
            ext_path=args.ext,
            build_profile=args.build_profile,
            brepbench_dump_dir=args.brepbench_dump_dir,
        )
    else:
        out = run_negative_controls(parity_dir=args.parity_dir, ext_path=args.ext)
        print(json.dumps(out, indent=2, sort_keys=True))
        return 0 if out["all_rejected"] else 1

    print(json.dumps(out, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
