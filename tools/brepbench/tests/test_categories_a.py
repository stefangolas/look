"""Verification tests for Packet W6-BB3 (10 BRepBench categories, 182 cases)."""

from __future__ import annotations

import ast
import importlib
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
from tools.brepbench.tests.test_brepbench_inventory import (  # noqa: E402
    _RecordingTruck123d,
    restore_modules,  # noqa: F401
)


class _CategoryARecordingTruck123d(_RecordingTruck123d):
    """Recording mock providing representative analytic faces for offline selection checks."""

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
                    {
                        "member": 0,
                        "id": 3,
                        "geom_type": "CYLINDER",
                        "center": [0.0, 0.0, 5.0],
                        "axis": [0.0, 0.0, 1.0],
                        "radius": 5.0,
                        "area": 314.159,
                        "edge_ids": [9, 10],
                    },
                    {
                        "member": 0,
                        "id": 4,
                        "geom_type": "CONE",
                        "center": [0.0, 0.0, 2.0],
                        "axis": [0.0, 0.0, 1.0],
                        "area": 100.0,
                        "edge_ids": [11, 12],
                    },
                    {
                        "member": 0,
                        "id": 5,
                        "geom_type": "SPHERE",
                        "center": [0.0, 0.0, 0.0],
                        "radius": 5.0,
                        "area": 314.159,
                        "edge_ids": [],
                    },
                    {
                        "member": 0,
                        "id": 6,
                        "geom_type": "TORUS",
                        "center": [0.0, 0.0, 0.4],
                        "axis": [0.0, 0.0, 1.0],
                        "radius": 6.0,
                        "area": 100.0,
                        "edge_ids": [],
                    },
                    {
                        "member": 0,
                        "id": 7,
                        "geom_type": "PLANE",
                        "center": [15.0, 10.0, 20.0],
                        "normal": [1.0, 0.0, 0.0],
                        "area": 400.0,
                        "edge_ids": [],
                    },
                ],
            }
        )

    def bd_realize_edges(self, _tree_json: str) -> str:
        return json.dumps(
            {
                "ok": True,
                "revision": 1,
                "edges": [
                    {
                        "member": 0,
                        "id": 101,
                        "handle": {"face_a": 2, "face_b": 3, "restriction": 0, "id": 101},
                        "geom_type": "CIRCLE",
                        "start": [0.05, 0.0, 0.1],
                        "end": [0.05, 0.0, 0.1],
                        "center": [0.0, 0.0, 0.1],
                        "length": 0.314159265,
                        "radius": 0.05,
                        "axis": [0.0, 0.0, 1.0],
                        "periodic": True,
                        "convexity": "convex",
                        "dihedral": 1.57079632679,
                        "face_ids": [2, 3],
                    },
                ],
            }
        )


def _install_category_a_door() -> tuple[_CategoryARecordingTruck123d, Any, Any]:
    mock = _CategoryARecordingTruck123d()
    sys.modules["truck123d"] = mock  # type: ignore[assignment]
    ttc_dir = str(REPO_ROOT / "corpus" / "ttc")
    if ttc_dir not in sys.path:
        sys.path.insert(0, ttc_dir)
    import door  # type: ignore[import-not-found]

    door.ENGINE = "truck"
    bd = door.install_truck_alias()
    sys.modules["build123d"] = bd
    return mock, door, bd

PACKET_A_CATEGORIES: dict[str, int] = {
    "primitives": 8,
    "boolean": 38,
    "feature": 4,
    "parts": 10,
    "geometry": 20,
    "integration": 8,
    "fill": 2,
    "edit": 53,
    "thicken": 24,
    "scale": 15,
}

EXPECTED_REFUSED_COUNTS: dict[str, int] = {
    "primitives": 0,
    "boolean": 0,
    "feature": 0,
    "parts": 0,
    "geometry": 2,
    "integration": 8,
    "fill": 0,
    "edit": 0,
    "thicken": 0,
    "scale": 0,
}


def test_packet_a_all_182_cases_registered_and_dispatched() -> None:
    bb_categories.clear_registry_caches()
    total = 0
    for cat, expected_count in PACKET_A_CATEGORIES.items():
        mod = importlib.import_module(f"tools.brepbench.categories.{cat}")
        builders = getattr(mod, "BUILDERS", None)
        assert isinstance(builders, dict), f"{cat}.BUILDERS missing"

        catalog_rows = bb_cases.iter_catalog_cases(category=cat)
        expected_ids = {row["case_id"] for row in catalog_rows}
        assert len(expected_ids) == expected_count
        assert set(builders) == expected_ids, (
            f"{cat}: missing={sorted(expected_ids - set(builders))}, "
            f"extra={sorted(set(builders) - expected_ids)}"
        )

        loaded = bb_categories.get_category_builders(cat)
        assert set(loaded) == expected_ids
        for cid in expected_ids:
            resolved = bb_cases.get_catalog_case(cid)
            assert resolved.case_id == cid
            assert resolved.builder is builders[cid]
        total += len(expected_ids)

    assert total == 182


def test_packet_a_no_parameter_clamping_ast() -> None:
    cat_dir = REPO_ROOT / "tools" / "brepbench" / "categories"
    for cat in PACKET_A_CATEGORIES:
        src = (cat_dir / f"{cat}.py").read_text(encoding="utf-8")
        tree = ast.parse(src)
        for node in ast.walk(tree):
            if isinstance(node, ast.Call) and isinstance(node.func, ast.Name):
                assert node.func.id not in ("min", "max"), (
                    f"Forbidden min/max call in {cat}.py line {node.lineno}"
                )


def test_packet_a_builds_and_refusals_clean(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, restore_modules: Any
) -> None:
    monkeypatch.setenv("BREP_BENCH_SPECS_DIR", str(tmp_path / "no_specs"))
    bb_categories.clear_registry_caches()
    mock, door, bd = _install_category_a_door()

    built_total = 0
    refused_total = 0
    for cat, expected_refused in EXPECTED_REFUSED_COUNTS.items():
        cat_built = 0
        cat_refused = 0
        for row in bb_cases.iter_catalog_cases(category=cat):
            cid = row["case_id"]
            case = bb_cases.get_catalog_case(cid)
            params = bb_cases.resolve_params(case, env={})
            try:
                shape = case.builder(bd, params)
            except NotImplementedError as exc:
                msg = str(exc)
                assert "(refused_by_design):" in msg, f"{cid}: bad NotImplementedError message {msg!r}"
                cat_refused += 1
                continue

            node = door._kernel_node(shape._node())
            encoded = json.dumps(node, allow_nan=False)
            assert encoded.startswith("{")
            cat_built += 1

        assert cat_refused == expected_refused, (
            f"{cat}: expected {expected_refused} refused_by_design, got {cat_refused}"
        )
        assert cat_built + cat_refused == PACKET_A_CATEGORIES[cat]
        built_total += cat_built
        refused_total += cat_refused

    assert built_total == 172
    assert refused_total == 10
    assert built_total + refused_total == 182
    assert mock.recorded_trees


def test_packet_a_fill_hyperboloid_ruled_and_step_fixtures(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, restore_modules: Any
) -> None:
    import gzip

    from tools.brepbench.categories import integration as bb_integration

    bb_categories.clear_registry_caches()
    _mock, door, bd = _install_category_a_door()

    for cid in ("fill/coons-patch-of-four-lines", "fill/coons-patch-of-four-parabolas"):
        node = door._kernel_node(bb_cases.get_catalog_case(cid).builder(bd, {})._node())
        guided = node["part"]["solid"]["guided"]
        assert guided["mode"] == "coons_shell"
        assert len(guided["faces"]) == 6

    hyp_node = door._kernel_node(
        bb_cases.get_catalog_case("geometry/hyperboloid-ruled").builder(bd, {})._node()
    )
    solid = hyp_node["part"]["solid"]
    assert solid["kind"] == "polyhedron"
    assert len(solid["vertices"]) == 16
    assert len(solid["faces"]) == 14
    assert len(solid["face_nets"]) == 12

    integ_dir = tmp_path / "cases" / "integration"
    integ_dir.mkdir(parents=True)
    for fname in bb_integration.STEP_FIXTURE_FILES.values():
        (integ_dir / fname).write_bytes(gzip.compress(b"ISO-10303-21;\nEND-ISO-10303-21;\n"))
    monkeypatch.setenv("BREP_BENCH_SPECS_DIR", str(tmp_path))

    for cid in bb_integration.STEP_FIXTURE_FILES:
        shape = bb_cases.get_catalog_case(cid).builder(bd, {})
        assert isinstance(shape, bb_integration.StepFixture)
        node = door._kernel_node(shape._node())
        assert node["kind"] == "step_fixture"
        assert node["case_id"] == cid

    with pytest.raises(NotImplementedError, match=r"\(refused_by_design\):"):
        bb_cases.get_catalog_case("integration/utah-teapot").builder(bd, {})
