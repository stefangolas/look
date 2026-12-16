"""Unit tests for W6-BB5 packet C category builders (208 cases across 8 categories)."""

from __future__ import annotations

import ast
from collections import Counter
import json
import math
from pathlib import Path
import sys
from typing import Any

import pytest

REPO_ROOT = Path(__file__).resolve().parents[3]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.brepbench import cases as bb_cases  # noqa: E402
from tools.brepbench import categories as bb_categories  # noqa: E402
from tools.brepbench.tests.test_brepbench_inventory import _install_recording_door  # noqa: E402

CATEGORIES_C: dict[str, int] = {
    "loft": 7,
    "sweep": 15,
    "swept": 98,
    "nurbs": 13,
    "spline": 7,
    "tangent": 51,
    "singular": 12,
    "cnc": 5,
}


@pytest.fixture()
def restore_modules():
    saved_t = sys.modules.get("truck123d")
    saved_bd = sys.modules.get("build123d")
    try:
        yield
    finally:
        if saved_t is not None:
            sys.modules["truck123d"] = saved_t
        else:
            sys.modules.pop("truck123d", None)
        if saved_bd is not None:
            sys.modules["build123d"] = saved_bd
        else:
            sys.modules.pop("build123d", None)


def _walk_solids(node: Any) -> list[dict[str, Any]]:
    solids: list[dict[str, Any]] = []
    if isinstance(node, dict):
        if "part" in node and isinstance(node["part"], dict):
            solid = node["part"].get("solid")
            if isinstance(solid, dict):
                solids.append(solid)
        for v in node.values():
            solids.extend(_walk_solids(v))
    elif isinstance(node, list):
        for item in node:
            solids.extend(_walk_solids(item))
    return solids


def _assert_valid_polyhedron(solid: dict[str, Any], case_id: str) -> None:
    verts = solid["vertices"]
    faces = solid["faces"]
    nets = solid.get("nets", [])
    face_nets = solid.get("face_nets", [])
    assert len(verts) >= 4 and len(faces) >= 4, case_id
    for v in verts:
        assert len(v) == 3 and all(math.isfinite(c) for c in v), case_id

    directed: Counter[tuple[int, int]] = Counter()
    used_verts: set[int] = set()
    corners: dict[int, list[tuple[int, int]]] = {}
    for fi, face in enumerate(faces):
        m = len(face)
        assert m >= 3, f"{case_id} face {fi}"
        assert len(set(face)) == m, f"{case_id} face {fi} repeats vertex"
        for k in range(m):
            a = face[k]
            b = face[(k + 1) % m]
            prev = face[(k - 1) % m]
            assert 0 <= a < len(verts), case_id
            used_verts.add(a)
            directed[(a, b)] += 1
            corners.setdefault(a, []).append((prev, b))

    assert len(used_verts) == len(verts), f"{case_id} unused vertex"
    for (a, b), cnt in directed.items():
        assert cnt == 1, f"{case_id} edge {a}->{b} used {cnt} times"
        assert directed[(b, a)] == 1, f"{case_id} edge {a}-{b} unpaired"

    for v, pairs in corners.items():
        nxt = {n: p for p, n in pairs}
        assert len(nxt) == len(pairs), f"{case_id} vertex {v} repeated link edge"
        start = pairs[0][1]
        cur = start
        steps = 0
        while True:
            cur = nxt[cur]
            steps += 1
            if cur == start or steps > len(pairs):
                break
        assert cur == start and steps == len(pairs), f"{case_id} vertex {v} link not 1 cycle"

    curved_faces: set[int] = set()
    for bind in face_nets:
        fi = bind["face"]
        ni = bind["net"]
        loop_uv = bind["loop_uv"]
        assert 0 <= fi < len(faces), case_id
        assert 0 <= ni < len(nets), case_id
        assert len(loop_uv) == len(faces[fi]), case_id
        for uv in loop_uv:
            assert len(uv) == 2 and 0.0 <= uv[0] <= 1.0 and 0.0 <= uv[1] <= 1.0, case_id
        curved_faces.add(fi)

    for fi, face in enumerate(faces):
        if fi in curved_faces:
            continue
        nx = ny = nz = 0.0
        for k in range(len(face)):
            a = verts[face[k]]
            b = verts[face[(k + 1) % len(face)]]
            nx += (a[1] - b[1]) * (a[2] + b[2])
            ny += (a[2] - b[2]) * (a[0] + b[0])
            nz += (a[0] - b[0]) * (a[1] + b[1])
        nlen = math.sqrt(nx * nx + ny * ny + nz * nz)
        assert nlen > 0.0, f"{case_id} planar face {fi} zero area"
        unit = (nx / nlen, ny / nlen, nz / nlen)
        p0 = verts[face[0]]
        for idx in face:
            p = verts[idx]
            dist = abs((p[0] - p0[0]) * unit[0] + (p[1] - p0[1]) * unit[1] + (p[2] - p0[2]) * unit[2])
            assert dist <= 1.0e-7, f"{case_id} planar face {fi} non-planar {dist}"
        for k in range(len(face)):
            a = verts[face[k]]
            b = verts[face[(k + 1) % len(face)]]
            c = verts[face[(k + 2) % len(face)]]
            ab = (b[0] - a[0], b[1] - a[1], b[2] - a[2])
            bc = (c[0] - b[0], c[1] - b[1], c[2] - b[2])
            cr = (ab[1] * bc[2] - ab[2] * bc[1], ab[2] * bc[0] - ab[0] * bc[2], ab[0] * bc[1] - ab[1] * bc[0])
            turn = cr[0] * unit[0] + cr[1] * unit[1] + cr[2] * unit[2]
            assert turn > 0.0, f"{case_id} planar face {fi} non-convex turn={turn}"

    for ni, net in enumerate(nets):
        du, dv = net["degree_u"], net["degree_v"]
        ku, kv = net["knots_u"], net["knots_v"]
        cu = len(ku) - du - 1
        cv = len(kv) - dv - 1
        assert cu >= du + 1 and cv >= dv + 1, f"{case_id} net {ni} knot count"
        assert len(net["points"]) == cu * cv, f"{case_id} net {ni} points len"
        assert len(net["weights"]) == cu * cv, f"{case_id} net {ni} weights len"
        assert ku == sorted(ku) and kv == sorted(kv), f"{case_id} net {ni} knots non-monotonic"


def test_packet_c_all_208_cases_registered_and_exact_counts() -> None:
    bb_categories.clear_registry_caches()
    total = 0
    for cat, expected_count in CATEGORIES_C.items():
        entries = bb_categories.iter_catalog_entries(category=cat)
        assert len(entries) == expected_count
        expected_ids = {row["case_id"] for row in entries}
        builders = bb_categories.get_category_builders(cat)
        assert set(builders) == expected_ids, f"Mismatch in category {cat}"
        total += len(builders)
    assert total == 208


def test_packet_c_every_case_builds_or_refuses_cleanly(restore_modules) -> None:
    bb_categories.clear_registry_caches()
    _mock, door, bd = _install_recording_door()

    built_count = 0
    refused_count = 0
    for cat in CATEGORIES_C:
        for row in bb_categories.iter_catalog_entries(category=cat):
            cid = row["case_id"]
            case = bb_cases.get_catalog_case(cid)
            params = bb_cases.resolve_params(case)
            builders = bb_categories.get_category_builders(cat)
            fn = builders[cid]
            try:
                shape = fn(bd, params)
            except NotImplementedError as exc:
                assert "(refused_by_design)" in str(exc), f"{cid}: {exc}"
                refused_count += 1
                continue

            built_count += 1
            tree = door._kernel_node(shape._node())
            assert isinstance(tree, dict), f"{cid} did not produce a TreeNode dict"
            serialized = json.dumps(tree)
            assert serialized, cid
            for solid in _walk_solids(tree):
                if solid.get("kind") == "polyhedron":
                    _assert_valid_polyhedron(solid, cid)

    assert built_count + refused_count == 208
    assert built_count > 0 and refused_count > 0


def test_packet_c_no_parameter_clamping_ast() -> None:
    cat_dir = REPO_ROOT / "tools" / "brepbench" / "categories"
    for cat in CATEGORIES_C:
        src = (cat_dir / f"{cat}.py").read_text(encoding="utf-8")
        tree = ast.parse(src)
        for node in ast.walk(tree):
            if isinstance(node, ast.FunctionDef) and node.name.startswith("_build_"):
                for sub in ast.walk(node):
                    if isinstance(sub, ast.Call) and isinstance(sub.func, ast.Name):
                        assert sub.func.id not in ("min", "max"), (
                            f"Forbidden min/max call in {cat}.py:{node.name} line {sub.lineno}"
                        )
