"""Inventory, clean-room, backward-compatibility, and no-clamping tests for 612 BRepBench cases."""

from __future__ import annotations

import ast
import json
from pathlib import Path
import sys
import types
from typing import Any

import pytest

REPO_ROOT = Path(__file__).resolve().parents[3]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.brepbench import cases as bb_cases  # noqa: E402
from tools.brepbench import categories as bb_categories  # noqa: E402
from tools.brepbench import sync_catalog  # noqa: E402


class _RecordingTruck123d:
    """Offline mock recording every realized TreeNode JSON without clamping or failing."""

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
        if isinstance(solid, dict) and solid.get("kind") == "lathe":
            return json.dumps(
                {
                    "ok": True,
                    "revision": 1,
                    "edges": [
                        {
                            "member": 0,
                            "id": 101,
                            "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": 101},
                            "geom_type": "CIRCLE",
                            "start": [20.0, 0.0, 10.0],
                            "end": [0.0, 20.0, 10.0],
                            "center": [0.0, 0.0, 10.0],
                            "length": 31.4159265,
                            "radius": 20.0,
                            "axis": [0.0, 0.0, 1.0],
                            "periodic": False,
                            "convexity": "convex",
                            "dihedral": 1.57079632679,
                            "face_ids": [1, 2],
                        }
                    ],
                }
            )
        return json.dumps({"ok": True, "revision": 1, "edges": []})

    def bd_realize_faces(self, _tree_json: str) -> str:
        return json.dumps(
            {
                "ok": True,
                "revision": 1,
                "faces": [
                    {
                        "member": 0,
                        "id": 1,
                        "geom_type": "PLANE",
                        "center": [10.0, 8.0, 0.0],
                        "normal": [0.0, 0.0, -1.0],
                        "area": 320.0,
                        "edge_ids": [1, 2, 3, 4],
                    },
                    {
                        "member": 0,
                        "id": 2,
                        "geom_type": "PLANE",
                        "center": [10.0, 8.0, 10.0],
                        "normal": [0.0, 0.0, 1.0],
                        "area": 320.0,
                        "edge_ids": [5, 6, 7, 8],
                    },
                ],
            }
        )


def _install_recording_door() -> tuple[_RecordingTruck123d, Any, Any]:
    mock = _RecordingTruck123d()
    sys.modules["truck123d"] = mock  # type: ignore[assignment]
    ttc_dir = str(REPO_ROOT / "corpus" / "ttc")
    if ttc_dir not in sys.path:
        sys.path.insert(0, ttc_dir)
    import door  # type: ignore[import-not-found]

    door.ENGINE = "truck"
    bd = door.install_truck_alias()
    sys.modules["build123d"] = bd
    return mock, door, bd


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


def test_catalog_612_exact_counts_categories_and_uniqueness() -> None:
    catalog_path = REPO_ROOT / "tools" / "brepbench" / "catalog_612.json"
    assert catalog_path.is_file()
    raw = json.loads(catalog_path.read_text(encoding="utf-8"))

    assert raw["schema_version"] == "brepbench_catalog_612.v1"
    assert raw["source"] == "public_specs_only"
    assert raw["total_cases"] == 612
    assert len(raw["cases"]) == 612
    assert len(raw["categories"]) == 23
    assert raw["category_counts"] == sync_catalog.EXPECTED_CATEGORY_COUNTS
    assert sum(raw["category_counts"].values()) == 612
    assert tuple(raw["categories"]) == bb_categories.ALL_CATEGORIES

    case_ids = [row["case_id"] for row in raw["cases"]]
    assert len(set(case_ids)) == 612
    assert case_ids == sorted(case_ids)

    assert len(bb_cases.CATALOG_612) == 612
    assert set(bb_cases.CATALOG_612) == set(case_ids)
    assert bb_cases.CATALOG_612_CATEGORIES == bb_categories.ALL_CATEGORIES


def test_catalog_612_classification_and_reference_metadata() -> None:
    valid_classes = set(sync_catalog.VALID_CLASSIFICATIONS)
    settled_false_count = 0
    param_ids: set[str] = set()
    stratum_links: dict[str, str] = {}

    for cid, row in bb_cases.CATALOG_612.items():
        cat, slug = cid.split("/", 1)
        assert row["category"] == cat
        assert row["slug"] == slug
        assert row["builder_module"] == f"tools.brepbench.categories.{cat}"
        assert row["category_stratum"] == f"brepbench_cat_{cat}"
        assert row["classification"] in valid_classes
        assert isinstance(row["classification_reason"], str) and row["classification_reason"]
        assert isinstance(row["prose_summary"], str) and len(row["prose_summary"]) >= 20
        assert isinstance(row["tags"], list)

        if row["settled"]:
            assert isinstance(row["volume_ref"], dict)
            assert isinstance(row["volume_ref"]["value"], float)
            assert isinstance(row["area_ref"], dict)
            assert isinstance(row["area_ref"]["value"], float)
        else:
            settled_false_count += 1
            assert row["volume_ref"] is None
            assert row["area_ref"] is None

        if row["parameterized"]:
            param_ids.add(cid)
            assert row["classification"] == "held_out_param"
            assert row["param_order"]
            assert set(row["param_order"]) == set(row["param_specs"])
            for pname in row["param_order"]:
                ps = row["param_specs"][pname]
                assert ps["min_at_default"] <= ps["default"] <= ps["max_at_default"]

        if row["stratum"] is not None:
            stratum_links[cid] = row["stratum"]

    assert settled_false_count == 17
    assert param_ids == {
        "chamfer/sector-rim-distance-angle",
        "offset/blind-bored-block-grown",
    }
    for cid, stratum in stratum_links.items():
        assert cid in bb_cases.CASES_BY_ID
        assert bb_cases.CASES_BY_ID[cid].stratum == stratum


def test_sync_catalog_cleanroom_guard_and_zero_kernel_paths(tmp_path: Path) -> None:
    src = (REPO_ROOT / "tools" / "brepbench" / "sync_catalog.py").read_text(encoding="utf-8")
    # Static check: no real '/kernels/' lookup paths (except guard checks themselves).
    tree = ast.parse(src)
    guard_fn_lines: set[int] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.FunctionDef) and node.name == "guard_clean_room_path":
            guard_fn_lines.update(range(node.lineno, (node.end_lineno or node.lineno) + 1))

    for lineno, line in enumerate(src.splitlines(), start=1):
        if lineno in guard_fn_lines or line.lstrip().startswith("#") or "Strictly refuse" in line:
            continue
        assert "/kernels/" not in line, f"Unexpected /kernels/ reference on line {lineno}: {line}"
        assert "kernels\\" not in line, f"Unexpected kernels\\ reference on line {lineno}: {line}"

    for bad_path in (
        Path("/tmp/brep-bench/kernels/truck/run.py"),
        "/tmp/brep-bench/kernels/foo",
        "C:\\brep-bench\\kernels\\bar.py",
        tmp_path / "kernels",
        tmp_path / "kernels" / "sub",
    ):
        with pytest.raises(sync_catalog.CleanRoomPathError):
            sync_catalog.guard_clean_room_path(bad_path)

    bad_root = tmp_path / "kernels" / "spec_mirror"
    (bad_root / "cases" / "primitives").mkdir(parents=True)
    with pytest.raises(sync_catalog.CleanRoomPathError):
        sync_catalog.build_catalog(bad_root)

    cases_dir = sync_catalog.DEFAULT_SPECS_ROOT / "cases"
    if cases_dir.is_dir() and all(
        (cases_dir / cat).is_dir() for cat in sync_catalog.EXPECTED_CATEGORY_COUNTS
    ):
        assert sync_catalog.main(["--check"]) == 0


def test_backward_compatibility_38_legacy_cases_and_strata() -> None:
    assert len(bb_cases.BREPBENCH_CASES) == 38
    assert len(bb_cases.CASES_BY_ID) == 38
    assert "brepbench_analytic_surpass" in bb_cases.CAPABILITY_ANALYTIC_SURPASS_STRATA
    assert "brepbench_analytic_surpass" in bb_cases.ALL_BREPBENCH_STRATA
    for stratum in bb_cases.CAPABILITY_IMPLEMENTED_STRATA:
        assert stratum in bb_cases.ALL_BREPBENCH_STRATA
        assert bb_cases.cases_for_stratum(stratum)
    assert bb_cases.cases_for_prefix("primitives/")

    for case in bb_cases.BREPBENCH_CASES:
        for pname, spec in case.param_specs.items():
            assert spec.min_val <= spec.default <= spec.max_val, f"{case.case_id}.{pname}: {spec}"


def test_zero_parameter_clamping_in_cases_and_serialized_tree(restore_modules) -> None:
    # AST audit: none of the parameterized builders may call min()/max() on parameters.
    cases_src = (REPO_ROOT / "tools" / "brepbench" / "cases.py").read_text(encoding="utf-8")
    tree = ast.parse(cases_src)
    param_builders = {
        "_build_bored_block_param",
        "_build_fillet_box_edge_param",
        "_build_shell_box_open_param",
        "_build_blind_bored_block_grown",
        "_build_sector_rim_distance_angle",
    }
    for node in ast.walk(tree):
        if isinstance(node, ast.FunctionDef) and node.name in param_builders:
            for sub in ast.walk(node):
                if isinstance(sub, ast.Call) and isinstance(sub.func, ast.Name):
                    assert sub.func.id not in ("min", "max"), (
                        f"Forbidden min/max clamp in {node.name}: line {sub.lineno}"
                    )

    # End-to-end verification: extreme BREP_BENCH_PARAMS reach serialized TreeNode JSON unaltered.
    mock, door, bd = _install_recording_door()

    # 1. boolean/bored-block-param: bore_radius = 11.5 (> width/2 = 10.0)
    p1 = bb_cases.resolve_params(
        bb_cases.CASES_BY_ID["boolean/bored-block-param"],
        env={
            "BREP_BENCH_PARAMS": json.dumps(
                {"length": 30.0, "width": 20.0, "height": 14.0, "bore_radius": 11.5, "bore_depth": 13.5}
            )
        },
    )
    assert p1["bore_radius"] == 11.5
    node1 = door._kernel_node(bb_cases.CASES_BY_ID["boolean/bored-block-param"].builder(bd, p1)._node())
    assert node1["boolean"]["b"]["part"]["solid"]["radius"] == pytest.approx(11.5)
    assert node1["boolean"]["a"]["part"]["solid"]["length"] == pytest.approx(30.0)

    # 2. fillet/box-edge-param: radius = 7.75 (> old 0.4*16=6.4 clamp, < 8.0 limit)
    p2 = bb_cases.resolve_params(
        bb_cases.CASES_BY_ID["fillet/box-edge-param"],
        env={"BREP_BENCH_PARAMS": json.dumps({"length": 20.0, "width": 16.0, "height": 10.0, "radius": 7.75})},
    )
    assert p2["radius"] == 7.75
    node2 = door._kernel_node(bb_cases.CASES_BY_ID["fillet/box-edge-param"].builder(bd, p2)._node())
    assert node2["fillet"]["radius"] == pytest.approx(7.75)

    # 3. shell/box-open-param: thickness = 7.75 (> old 0.4*16=6.4 clamp) reaches inner cavity
    #    box unaltered (length = 20 - 2*7.75 = 4.5, width = 16 - 2*7.75 = 0.5);
    #    thickness = 9.5 (> width/2) is NOT clamped and triggers typed Refused.
    p3 = bb_cases.resolve_params(
        bb_cases.CASES_BY_ID["shell/box-open-param"],
        env={"BREP_BENCH_PARAMS": json.dumps({"length": 20.0, "width": 16.0, "height": 10.0, "thickness": 7.75})},
    )
    assert p3["thickness"] == 7.75
    node3 = door._kernel_node(bb_cases.CASES_BY_ID["shell/box-open-param"].builder(bd, p3)._node())
    assert node3["shell_rewrite"]["thickness"] == pytest.approx(-7.75)
    p3_over = bb_cases.resolve_params(
        bb_cases.CASES_BY_ID["shell/box-open-param"],
        env={"BREP_BENCH_PARAMS": json.dumps({"length": 20.0, "width": 16.0, "height": 10.0, "thickness": 9.5})},
    )
    node3_over = door._kernel_node(bb_cases.CASES_BY_ID["shell/box-open-param"].builder(bd, p3_over)._node())
    assert node3_over["shell_rewrite"]["thickness"] == pytest.approx(-9.5)

    # 4. offset/blind-bored-block-grown: offset_amount = 7.25, bore_radius = 11.5
    p4 = bb_cases.resolve_params(
        bb_cases.CASES_BY_ID["offset/blind-bored-block-grown"],
        env={
            "BREP_BENCH_PARAMS": json.dumps(
                {
                    "length": 30.0,
                    "width": 20.0,
                    "height": 14.0,
                    "bore_radius": 11.5,
                    "bore_depth": 13.5,
                    "offset_amount": 7.25,
                }
            )
        },
    )
    assert p4["offset_amount"] == 7.25
    node4 = door._kernel_node(bb_cases.CASES_BY_ID["offset/blind-bored-block-grown"].builder(bd, p4)._node())
    assert node4["shell_rewrite"]["thickness"] == pytest.approx(7.25)
    assert node4["shell_rewrite"]["base"]["boolean"]["b"]["part"]["solid"]["radius"] == pytest.approx(11.5)

    # 5. chamfer/sector-rim-distance-angle: distance = 5.5, angle_deg = 72.0, sweep_deg = 320.0
    p5 = bb_cases.resolve_params(
        bb_cases.CASES_BY_ID["chamfer/sector-rim-distance-angle"],
        env={
            "BREP_BENCH_PARAMS": json.dumps(
                {
                    "outer_radius": 20.0,
                    "inner_radius": 12.0,
                    "height": 10.0,
                    "sweep_deg": 320.0,
                    "distance": 5.5,
                    "angle_deg": 72.0,
                }
            )
        },
    )
    assert p5["distance"] == 5.5 and p5["angle_deg"] == 72.0 and p5["sweep_deg"] == 320.0
    node5 = door._kernel_node(bb_cases.CASES_BY_ID["chamfer/sector-rim-distance-angle"].builder(bd, p5)._node())
    blend = node5["blend_rewrite"]
    assert blend["size"] == pytest.approx(5.5)
    assert blend["kind"].startswith("chamfer_distance_angle:72.0")
    assert blend["base"]["part"]["solid"]["arc_deg"] == pytest.approx(320.0)
    assert mock.recorded_trees


def test_dynamic_category_registry_and_lazy_dispatch(
    monkeypatch: pytest.MonkeyPatch, restore_modules: Any
) -> None:
    bb_categories.clear_registry_caches()
    try:
        # Authored category case dispatches lazily to tools.brepbench.categories.primitives.
        _mock, door, bd = _install_recording_door()
        box_authored = bb_cases.get_catalog_case("primitives/box")
        assert box_authored.case_id == "primitives/box"
        assert box_authored.expected_outcome == "ok"
        box_node = door._kernel_node(box_authored.builder(bd, {})._node())
        assert box_node["part"]["solid"] == {"kind": "box", "length": 10.0, "width": 20.0, "height": 30.0}

        # Explicitly unimplemented (refused_by_design) catalog case raises NotImplementedError.
        unimpl = bb_cases.get_catalog_case("swept/tumbling-benchy")
        assert unimpl.case_id == "swept/tumbling-benchy"
        assert unimpl.expected_outcome == "refused_by_design"
        with pytest.raises(NotImplementedError, match=r"refused_by_design"):
            unimpl.builder(bd, {})

        # Legacy registry remains untouched for get_case(..., prefer_legacy=True).
        assert bb_cases.get_case("primitives/box-centered") is bb_cases.CASES_BY_ID["primitives/box-centered"]

        # When a category module is absent, resolve_catalog_case returns a clean NotImplementedError stub.
        monkeypatch.setattr(bb_categories, "load_category_module", lambda _cat: None)
        bb_categories.clear_registry_caches()
        pending = bb_cases.get_catalog_case("primitives/box")
        with pytest.raises(NotImplementedError):
            pending.builder(None, {})

        # Simulate a lazy category module loaded via tools.brepbench.categories.primitives.
        fake_mod = types.ModuleType("tools.brepbench.categories.primitives")
        fake_mod.BUILDERS = {  # type: ignore[attr-defined]
            "box": lambda bd_arg, p: ("built-box", bd_arg, dict(p)),
            "primitives/sphere": lambda bd_arg, p: ("built-sphere", bd_arg, dict(p)),
        }
        monkeypatch.setattr(bb_categories, "load_category_module", lambda cat: fake_mod if cat == "primitives" else None)
        bb_categories.clear_registry_caches()

        box_case = bb_cases.get_catalog_case("primitives/box")
        assert box_case.builder("BD", {"x": 1.0}) == ("built-box", "BD", {"x": 1.0})

        sphere_catalog = bb_cases.get_case("primitives/sphere", prefer_legacy=False)
        assert sphere_catalog.builder("BD", {}) == ("built-sphere", "BD", {})
        # Legacy CASES_BY_ID still holds the original 38-case builder.
        assert bb_cases.get_case("primitives/sphere", prefer_legacy=True) is bb_cases.CASES_BY_ID["primitives/sphere"]

        # Iterating catalog cases filters by category and classification cleanly.
        assert len(bb_cases.iter_catalog_cases(category="primitives")) == 8
        assert len(bb_cases.iter_catalog_cases(classification="held_out_param")) == 2
    finally:
        bb_categories.clear_registry_caches()
