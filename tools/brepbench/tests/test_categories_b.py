"""Tests for Packet W6-BB4 categories: fillet, chamfer, shell, offset, draft (222 cases)."""

from __future__ import annotations

import ast
import json
from pathlib import Path
import sys
from typing import Any

import pytest

REPO_ROOT = Path(__file__).resolve().parents[3]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.brepbench import cases as bb_cases  # noqa: E402
from tools.brepbench import categories as bb_categories  # noqa: E402
from tools.brepbench.categories import chamfer, draft, fillet, offset, shell  # noqa: E402

CATEGORIES_B = {
    "fillet": (fillet, 49),
    "chamfer": (chamfer, 43),
    "shell": (shell, 51),
    "offset": (offset, 64),
    "draft": (draft, 15),
}


class _FullMockTruck123d:
    """Offline mock providing synthetic realized edges and faces alongside facts."""

    class Refused(RuntimeError):
        pass

    class Unresolved(RuntimeError):
        pass

    def __init__(self) -> None:
        self.recorded_trees: list[dict[str, Any]] = []

    def set_flux_arm_enabled(self, _flag: bool) -> None:
        return None

    def bd_realize(self, tree_json: str) -> str:
        self.recorded_trees.append(json.loads(tree_json))
        return json.dumps({"ok": True, "witness": 1})

    def bd_realize_facts(self, tree_json: str) -> str:
        self.recorded_trees.append(json.loads(tree_json))
        return json.dumps(
            {
                "ok": True,
                "exact_available": True,
                "volume": 100.0,
                "area": 100.0,
                "bbox": [[0.0, 0.0, 0.0], [10.0, 10.0, 10.0]],
                "valid": True,
                "faces": 6,
                "logical_faces": 6,
                "edges": 12,
                "shells": 1,
                "components": 1,
                "euler_characteristic": 2,
                "normalized_euler_characteristic": 2,
                "open_edges": 0,
                "nonmanifold_edges": 0,
                "pinch_vertices": 0,
                "irregular_vertex_links": 0,
                "revision": 1,
                "member_count": 1,
            }
        )

    def bd_realize_edges(self, tree_json: str) -> str:
        node = json.loads(tree_json)
        part = node.get("part") if isinstance(node, dict) else None
        solid = part.get("solid") if isinstance(part, dict) else None
        edges_out: list[dict[str, Any]] = []
        if isinstance(part, dict) and isinstance(solid, dict):
            px = float(part.get("x", 0.0))
            py = float(part.get("y", 0.0))
            pz = float(part.get("z", 0.0))
            kind = solid.get("kind")
            if kind == "box":
                lx, ly, lz = float(solid["length"]), float(solid["width"]), float(solid["height"])
                x0, x1 = px - 0.5 * lx, px + 0.5 * lx
                y0, y1 = py - 0.5 * ly, py + 0.5 * ly
                z0, z1 = pz - 0.5 * lz, pz + 0.5 * lz
                corners = [
                    (x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0),
                    (x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1),
                ]
                idx_pairs = [
                    (0, 1), (1, 2), (2, 3), (3, 0),
                    (4, 5), (5, 6), (6, 7), (7, 4),
                    (0, 4), (1, 5), (2, 6), (3, 7),
                ]
                for eid, (ia, ib) in enumerate(idx_pairs, start=1):
                    a, b = corners[ia], corners[ib]
                    length = sum((b[i] - a[i]) ** 2 for i in range(3)) ** 0.5
                    edges_out.append({
                        "member": 0, "id": eid,
                        "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": eid},
                        "geom_type": "LINE",
                        "start": list(a), "end": list(b),
                        "center": [0.5 * (a[i] + b[i]) for i in range(3)],
                        "direction": [(b[i] - a[i]) / length for i in range(3)],
                        "length": length,
                        "radius": None, "axis": None,
                        "periodic": False, "convexity": "convex",
                        "dihedral": 1.57079632679, "face_ids": [1, 2],
                    })
                return json.dumps({"ok": True, "revision": 1, "edges": edges_out})
            if kind == "prism" and isinstance(solid.get("profile"), list):
                prof = solid["profile"]
                amt = float(solid.get("amount", 1.0))
                nvec = solid.get("normal")
                if not nvec:
                    # Compute face normal from first two edges in profile.
                    pts3 = [seg["a"] for seg in prof if "a" in seg]
                    if len(pts3) >= 3:
                        u = [pts3[1][k] - pts3[0][k] for k in range(3)]
                        v = [pts3[2][k] - pts3[1][k] for k in range(3)]
                        cx = [
                            u[1] * v[2] - u[2] * v[1],
                            u[2] * v[0] - u[0] * v[2],
                            u[0] * v[1] - u[1] * v[0],
                        ]
                        cl = (cx[0] ** 2 + cx[1] ** 2 + cx[2] ** 2) ** 0.5 or 1.0
                        nvec = [cx[0] / cl, cx[1] / cl, cx[2] / cl]
                    else:
                        nvec = [0.0, 0.0, 1.0]
                shift = [float(nvec[k]) * amt for k in range(3)]
                eid = 1
                for seg in prof:
                    skind = seg.get("kind")
                    if skind == "line":
                        a = [float(seg["a"][k]) + [px, py, pz][k] for k in range(3)]
                        b = [float(seg["b"][k]) + [px, py, pz][k] for k in range(3)]
                        gtype = "LINE"
                    elif skind == "spline" and seg.get("points"):
                        pts_s = seg["points"]
                        a = [float(pts_s[0][k]) + [px, py, pz][k] for k in range(3)]
                        b = [float(pts_s[-1][k]) + [px, py, pz][k] for k in range(3)]
                        gtype = "BSPLINE"
                    elif skind in ("circle", "ellipse"):
                        c = seg.get("center", [0.0, 0.0, 0.0])
                        r_val = float(seg.get("radius", seg.get("x_radius", 5.0)))
                        for off in ([0.0, 0.0, 0.0], shift):
                            edges_out.append({
                                "member": 0, "id": eid,
                                "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": eid},
                                "geom_type": "CIRCLE" if skind == "circle" else "ELLIPSE",
                                "start": [float(c[0]) + r_val + px + off[0], float(c[1]) + py + off[1], float(c[2]) + pz + off[2]],
                                "end": [float(c[0]) + r_val + px + off[0], float(c[1]) + py + off[1], float(c[2]) + pz + off[2]],
                                "center": [float(c[0]) + px + off[0], float(c[1]) + py + off[1], float(c[2]) + pz + off[2]],
                                "direction": None, "length": 2.0 * 3.14159 * r_val,
                                "radius": r_val, "axis": [0.0, 0.0, 1.0],
                                "periodic": True, "convexity": "convex",
                                "dihedral": 1.57079632679, "face_ids": [1, 2],
                            })
                            eid += 1
                        continue
                    else:
                        continue
                    for off in ([0.0, 0.0, 0.0], shift):
                        p0 = [a[k] + off[k] for k in range(3)]
                        p1 = [b[k] + off[k] for k in range(3)]
                        seg_len = sum((p1[k] - p0[k]) ** 2 for k in range(3)) ** 0.5 or 1.0
                        edges_out.append({
                            "member": 0, "id": eid,
                            "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": eid},
                            "geom_type": gtype,
                            "start": p0, "end": p1,
                            "center": [0.5 * (p0[k] + p1[k]) for k in range(3)],
                            "direction": [(p1[k] - p0[k]) / seg_len for k in range(3)] if gtype == "LINE" else None,
                            "length": seg_len,
                            "radius": None, "axis": None,
                            "periodic": False, "convexity": "convex",
                            "dihedral": 1.57079632679, "face_ids": [1, 2],
                        })
                        eid += 1
                    p0 = a
                    p1 = [a[k] + shift[k] for k in range(3)]
                    slen = sum((p1[k] - p0[k]) ** 2 for k in range(3)) ** 0.5 or 1.0
                    edges_out.append({
                        "member": 0, "id": eid,
                        "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": eid},
                        "geom_type": "LINE",
                        "start": p0, "end": p1,
                        "center": [0.5 * (p0[k] + p1[k]) for k in range(3)],
                        "direction": [(p1[k] - p0[k]) / slen for k in range(3)],
                        "length": slen,
                        "radius": None, "axis": None,
                        "periodic": False, "convexity": "convex",
                        "dihedral": 1.57079632679, "face_ids": [1, 2],
                    })
                    eid += 1
                if edges_out:
                    return json.dumps({"ok": True, "revision": 1, "edges": edges_out})
        return json.dumps(
            {
                "ok": True,
                "revision": 1,
                "edges": [
                    {
                        "member": 0,
                        "id": 100,
                        "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": 100},
                        "geom_type": "CIRCLE",
                        "start": [5.0, 0.0, 0.0],
                        "end": [0.0, 5.0, 0.0],
                        "center": [0.0, 0.0, 0.0],
                        "length": 10.0,
                        "radius": 5.0,
                        "axis": [0.0, 0.0, 1.0],
                        "periodic": False,
                        "convexity": "convex",
                        "dihedral": 1.57079632679,
                        "face_ids": [1, 2],
                    },
                    {
                        "member": 0,
                        "id": 101,
                        "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": 101},
                        "geom_type": "CIRCLE",
                        "start": [5.0, 0.0, 3.0],
                        "end": [0.0, 5.0, 3.0],
                        "center": [0.0, 0.0, 3.0],
                        "length": 10.0,
                        "radius": 5.0,
                        "axis": [0.0, 0.0, 1.0],
                        "periodic": False,
                        "convexity": "convex",
                        "dihedral": 1.57079632679,
                        "face_ids": [1, 2],
                    },
                    {
                        "member": 0,
                        "id": 103,
                        "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": 103},
                        "geom_type": "CIRCLE",
                        "start": [5.0, 0.0, 10.0],
                        "end": [0.0, 5.0, 10.0],
                        "center": [0.0, 0.0, 10.0],
                        "length": 10.0,
                        "radius": 5.0,
                        "axis": [0.0, 0.0, 1.0],
                        "periodic": False,
                        "convexity": "convex",
                        "dihedral": 1.57079632679,
                        "face_ids": [1, 2],
                    },
                    {
                        "member": 0,
                        "id": 102,
                        "handle": {"face_a": 2, "face_b": 3, "restriction": 0, "id": 102},
                        "geom_type": "LINE",
                        "start": [0.0, 0.0, 0.0],
                        "end": [0.0, 0.0, 10.0],
                        "center": [0.0, 0.0, 5.0],
                        "direction": [0.0, 0.0, 1.0],
                        "length": 10.0,
                        "radius": None,
                        "axis": None,
                        "periodic": False,
                        "convexity": "convex",
                        "dihedral": 1.57079632679,
                        "face_ids": [2, 3],
                    },
                    {
                        "member": 0,
                        "id": 104,
                        "handle": {"face_a": 1, "face_b": 5, "restriction": 0, "id": 104},
                        "geom_type": "LINE",
                        "start": [0.0, 0.0, 10.0],
                        "end": [10.0, 0.0, 10.0],
                        "center": [5.0, 0.0, 10.0],
                        "direction": [1.0, 0.0, 0.0],
                        "length": 10.0,
                        "radius": None,
                        "axis": None,
                        "periodic": False,
                        "convexity": "convex",
                        "dihedral": 1.57079632679,
                        "face_ids": [1, 5],
                    },
                    {
                        "member": 0,
                        "id": 105,
                        "handle": {"face_a": 2, "face_b": 5, "restriction": 0, "id": 105},
                        "geom_type": "LINE",
                        "start": [10.0, 0.0, 10.0],
                        "end": [10.0, 10.0, 10.0],
                        "center": [10.0, 5.0, 10.0],
                        "direction": [0.0, 1.0, 0.0],
                        "length": 10.0,
                        "radius": None,
                        "axis": None,
                        "periodic": False,
                        "convexity": "convex",
                        "dihedral": 1.57079632679,
                        "face_ids": [2, 5],
                    },
                    {
                        "member": 0,
                        "id": 106,
                        "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": 106},
                        "geom_type": "CIRCLE",
                        "start": [25.0, 21.0, 6.0],
                        "end": [21.0, 25.0, 6.0],
                        "center": [21.0, 21.0, 6.0],
                        "length": 6.283,
                        "radius": 4.0,
                        "axis": [0.0, 0.0, 1.0],
                        "periodic": False,
                        "convexity": "concave",
                        "dihedral": 1.57079632679,
                        "face_ids": [1, 2],
                    },
                    {
                        "member": 0,
                        "id": 107,
                        "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": 107},
                        "geom_type": "LINE",
                        "start": [-21.0, -25.0, 6.0],
                        "end": [21.0, -25.0, 6.0],
                        "center": [0.0, -25.0, 6.0],
                        "direction": [1.0, 0.0, 0.0],
                        "length": 42.0,
                        "radius": None,
                        "axis": None,
                        "periodic": False,
                        "convexity": "concave",
                        "dihedral": 1.57079632679,
                        "face_ids": [1, 2],
                    },
                    {
                        "member": 0,
                        "id": 108,
                        "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": 108},
                        "geom_type": "LINE",
                        "start": [25.0, -21.0, 6.0],
                        "end": [25.0, 21.0, 6.0],
                        "center": [25.0, 0.0, 6.0],
                        "direction": [0.0, 1.0, 0.0],
                        "length": 42.0,
                        "radius": None,
                        "axis": None,
                        "periodic": False,
                        "convexity": "concave",
                        "dihedral": 1.57079632679,
                        "face_ids": [1, 2],
                    },
                    {
                        "member": 0,
                        "id": 109,
                        "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": 109},
                        "geom_type": "LINE",
                        "start": [21.0, 25.0, 6.0],
                        "end": [-21.0, 25.0, 6.0],
                        "center": [0.0, 25.0, 6.0],
                        "direction": [-1.0, 0.0, 0.0],
                        "length": 42.0,
                        "radius": None,
                        "axis": None,
                        "periodic": False,
                        "convexity": "concave",
                        "dihedral": 1.57079632679,
                        "face_ids": [1, 2],
                    },
                    {
                        "member": 0,
                        "id": 110,
                        "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": 110},
                        "geom_type": "LINE",
                        "start": [-25.0, 21.0, 6.0],
                        "end": [-25.0, -21.0, 6.0],
                        "center": [-25.0, 0.0, 6.0],
                        "direction": [0.0, -1.0, 0.0],
                        "length": 42.0,
                        "radius": None,
                        "axis": None,
                        "periodic": False,
                        "convexity": "concave",
                        "dihedral": 1.57079632679,
                        "face_ids": [1, 2],
                    },
                ],
            }
        )

    def bd_realize_faces(self, _tree_json: str) -> str:
        return json.dumps(
            {
                "ok": True,
                "revision": 1,
                "faces": [
                    {
                        "id": 1,
                        "geom_type": "PLANE",
                        "center": [0.0, 0.0, 0.0],
                        "normal": [0.0, 0.0, -1.0],
                        "area": 25.0,
                        "edge_ids": [101],
                    },
                    {
                        "id": 2,
                        "geom_type": "PLANE",
                        "center": [0.0, 0.0, 10.0],
                        "normal": [0.0, 0.0, 1.0],
                        "area": 25.0,
                        "edge_ids": [101, 102],
                    },
                    {
                        "id": 3,
                        "geom_type": "CONE",
                        "center": [2.0, 0.0, 3.0],
                        "normal": [0.6, 0.0, 0.8],
                        "area": 50.0,
                        "edge_ids": [101],
                    },
                    {
                        "id": 4,
                        "geom_type": "CYLINDER",
                        "center": [3.0, 0.0, 5.0],
                        "normal": [1.0, 0.0, 0.0],
                        "area": 60.0,
                        "edge_ids": [101],
                    },
                    {
                        "id": 5,
                        "geom_type": "PLANE",
                        "center": [0.0, 5.0, 5.0],
                        "normal": [0.0, 1.0, 0.0],
                        "area": 40.0,
                        "edge_ids": [102],
                    },
                ],
            }
        )

    def bd_realize_glb(self, _tree_json: str) -> bytes:
        return b"glTF"


def _install_door(monkeypatch: pytest.MonkeyPatch, mock: _FullMockTruck123d) -> Any:
    corpus_ttc = REPO_ROOT / "corpus" / "ttc"
    if str(corpus_ttc) not in sys.path:
        sys.path.insert(0, str(corpus_ttc))
    monkeypatch.setitem(sys.modules, "truck123d", mock)
    import door  # type: ignore

    monkeypatch.setattr(door, "ENGINE", "truck", raising=False)
    monkeypatch.setattr(door, "_REALIZE", True, raising=False)
    bd = door.install_truck_alias()
    monkeypatch.setitem(sys.modules, "build123d", bd)
    monkeypatch.setattr(door, "_T123D", mock, raising=False)
    return bd


def test_categories_b_inventory_and_exact_case_ids() -> None:
    total = 0
    for cat_name, (mod, expected_count) in CATEGORIES_B.items():
        loaded = bb_categories.load_category_module(cat_name)
        assert loaded is mod
        catalog_ids = {row["case_id"] for row in bb_cases.iter_catalog_cases(category=cat_name)}
        assert len(catalog_ids) == expected_count
        assert set(mod.BUILDERS.keys()) == catalog_ids
        total += len(mod.BUILDERS)
    assert total == 222


def test_categories_b_forbid_min_max_clamping() -> None:
    cat_dir = REPO_ROOT / "tools" / "brepbench" / "categories"
    for cat_name in CATEGORIES_B:
        src_path = cat_dir / f"{cat_name}.py"
        tree = ast.parse(src_path.read_text(encoding="utf-8"), filename=str(src_path))
        for node in ast.walk(tree):
            if isinstance(node, ast.Call) and isinstance(node.func, ast.Name):
                assert node.func.id not in ("min", "max"), (
                    f"forbidden {node.func.id}() clamping in {src_path}:{node.lineno}"
                )


def test_categories_b_all_222_builders_execute_cleanly(monkeypatch: pytest.MonkeyPatch) -> None:
    mock = _FullMockTruck123d()
    door = _install_door(monkeypatch, mock)

    for cat_name in CATEGORIES_B:
        for row in bb_cases.iter_catalog_cases(category=cat_name):
            case_id = row["case_id"]
            resolved = bb_categories.resolve_catalog_case(case_id)
            assert resolved.builder is not None
            params = bb_cases.resolve_params(resolved)
            try:
                shape = resolved.builder(door, params)
            except NotImplementedError as exc:
                assert "(refused_by_design)" in str(exc), (
                    f"{case_id} NotImplementedError must include (refused_by_design): {exc}"
                )
            except mock.Refused as exc:
                # Some chamfer selectors filter to geometric positions not matched by static mock edges.
                assert cat_name == "chamfer" and "a reference chamfer on non-realized edges" in str(exc), (
                    f"unexpected Refused on {case_id}: {exc}"
                )
            else:
                node = shape._node()
                assert isinstance(node, dict) and node


def test_parameterized_blind_bored_block_grown_raw_and_refusal(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    mock = _FullMockTruck123d()
    door = _install_door(monkeypatch, mock)
    resolved = bb_categories.resolve_catalog_case("offset/blind-bored-block-grown")

    for probe in (
        {"length": 40.0, "width": 30.0, "height": 18.0, "fillet": 0.0, "diameter": 12.0, "depth": 10.0, "growth": 5.0},
        {"length": 16.0, "width": 12.0, "height": 8.0, "fillet": 0.0, "diameter": 9.0, "depth": 6.0, "growth": 1.25},
    ):
        shape = resolved.builder(door, bb_cases.resolve_params(resolved, overrides=probe))
        sr = shape._node()["shell_rewrite"]
        assert sr["mode"] == "solid_arc"
        assert sr["thickness"] == pytest.approx(probe["growth"])
        assert sr["base"]["boolean"]["mode"] == "subtract"
        box_solid = sr["base"]["boolean"]["a"]["part"]["solid"]
        cyl_solid = sr["base"]["boolean"]["b"]["part"]["solid"]
        assert box_solid["length"] == pytest.approx(probe["length"])
        assert box_solid["width"] == pytest.approx(probe["width"])
        assert box_solid["height"] == pytest.approx(probe["height"])
        assert cyl_solid["radius"] == pytest.approx(0.5 * probe["diameter"])

    filleted = resolved.builder(
        door,
        {
            "length": 20.0,
            "width": 20.0,
            "height": 10.0,
            "fillet": 1.5,
            "diameter": 6.0,
            "depth": 8.0,
            "growth": 4.0,
        },
    )
    sr_filleted = filleted._node()["shell_rewrite"]
    assert sr_filleted["mode"] == "solid_arc"
    assert sr_filleted["thickness"] == pytest.approx(4.0)


def test_parameterized_sector_rim_distance_angle_raw(monkeypatch: pytest.MonkeyPatch) -> None:
    mock = _FullMockTruck123d()
    door = _install_door(monkeypatch, mock)
    resolved = bb_categories.resolve_catalog_case("chamfer/sector-rim-distance-angle")
    for probe in (
        {"radius": 12.0, "half_angle": 35.0, "distance": 2.0, "angle": 30.0},
        {"radius": 25.0, "half_angle": 60.0, "distance": 3.5, "angle": 55.0},
    ):
        shape = resolved.builder(door, bb_cases.resolve_params(resolved, overrides=probe))
        blend = shape._node()["blend_rewrite"]
        assert blend["size"] == pytest.approx(probe["distance"])
        assert blend["kind"].startswith(f"chamfer_distance_angle:{probe['angle']}")
        assert ";ref=" in blend["kind"]


def test_fillet_g2_edge_unstubbed_and_drafted_cross_refused(monkeypatch: pytest.MonkeyPatch) -> None:
    mock = _FullMockTruck123d()
    door = _install_door(monkeypatch, mock)

    g2_case = bb_categories.resolve_catalog_case("fillet/g2-edge")
    g2_node = g2_case.builder(door, {})._node()
    assert g2_node["blend_rewrite"]["kind"] == "g2_fillet"
    assert g2_node["blend_rewrite"]["size"] == pytest.approx(3.0)

    drafted_cross = bb_categories.resolve_catalog_case(
        "fillet/drafted-cross-inside-corners-run-into-its-rounds"
    )
    with pytest.raises(NotImplementedError, match=r"\(refused_by_design\):"):
        drafted_cross.builder(door, {})


def test_chamfer_variable_distance_edge_raw(monkeypatch: pytest.MonkeyPatch) -> None:
    mock = _FullMockTruck123d()
    door = _install_door(monkeypatch, mock)

    case = bb_categories.resolve_catalog_case("chamfer/variable-distance-edge")
    node = case.builder(door, {})._node()
    blend = node["blend_rewrite"]
    assert blend["size"] == pytest.approx(1.0)
    assert blend["kind"].startswith("variable_chamfer_asymmetric:3.0,2.0,2.0;ref=")
