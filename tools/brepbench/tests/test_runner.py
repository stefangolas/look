"""Offline unit tests for tools/brepbench/run.py and tools/brepbench/run."""

from __future__ import annotations

import json
import math
import os
from pathlib import Path
import struct
import subprocess
import sys
from typing import Any

import pytest

REPO_ROOT = Path(__file__).resolve().parents[3]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.brepbench import run as runner  # noqa: E402


def _build_glb_bytes(
    verts: list[tuple[float, float, float]],
    tris: list[tuple[int, int, int]],
) -> bytes:
    pos_bytes = b"".join(struct.pack("<3f", *v) for v in verts)
    idx_bytes = b"".join(struct.pack("<3I", *t) for t in tris)
    bin_blob = pos_bytes + idx_bytes
    while len(bin_blob) % 4 != 0:
        bin_blob += b"\x00"
    gltf = {
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "buffers": [{"byteLength": len(bin_blob)}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": len(pos_bytes), "target": 34962},
            {"buffer": 0, "byteOffset": len(pos_bytes), "byteLength": len(idx_bytes), "target": 34963},
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": len(verts), "type": "VEC3"},
            {"bufferView": 1, "componentType": 5125, "count": len(tris) * 3, "type": "SCALAR"},
        ],
    }
    json_bytes = json.dumps(gltf, separators=(",", ":")).encode("utf-8")
    while len(json_bytes) % 4 != 0:
        json_bytes += b" "
    total_len = 12 + 8 + len(json_bytes) + 8 + len(bin_blob)
    return (
        struct.pack("<III", 0x46546C67, 2, total_len)
        + struct.pack("<II", len(json_bytes), 0x4E4F534A)
        + json_bytes
        + struct.pack("<II", len(bin_blob), 0x004E4942)
        + bin_blob
    )


def _box_mesh(lo: tuple[float, float, float], hi: tuple[float, float, float]) -> tuple[list[tuple[float, float, float]], list[tuple[int, int, int]]]:
    x0, y0, z0 = lo
    x1, y1, z1 = hi
    verts = [
        (x0, y0, z0),
        (x1, y0, z0),
        (x1, y1, z0),
        (x0, y1, z0),
        (x0, y0, z1),
        (x1, y0, z1),
        (x1, y1, z1),
        (x0, y1, z1),
    ]
    tris = [
        (0, 2, 1), (0, 3, 2),
        (4, 5, 6), (4, 6, 7),
        (0, 1, 5), (0, 5, 4),
        (1, 2, 6), (1, 6, 5),
        (2, 3, 7), (2, 7, 6),
        (3, 0, 4), (3, 4, 7),
    ]
    return verts, tris


def _split_sharp_verts_mesh(
    verts: list[tuple[float, float, float]],
    tris: list[tuple[int, int, int]],
) -> tuple[list[tuple[float, float, float]], list[tuple[int, int, int]]]:
    """Duplicate vertices per triangle (as render_normals does) while keeping exact f32 coords."""
    flat_verts: list[tuple[float, float, float]] = []
    flat_tris: list[tuple[int, int, int]] = []
    for a, b, c in tris:
        base = len(flat_verts)
        flat_verts.extend([verts[a], verts[b], verts[c]])
        flat_tris.append((base, base + 1, base + 2))
    return flat_verts, flat_tris


def _valid_step_text(label: str = "test_solid") -> str:
    return (
        "ISO-10303-21;\n"
        "HEADER;\n"
        "FILE_DESCRIPTION(('BRepBench test'),'2;1');\n"
        "FILE_NAME('out.step','2026-12-10T00:00:00',(''),(''),'','','');\n"
        "FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\n"
        "ENDSEC;\n"
        "DATA;\n"
        f"#1=MANIFOLD_SOLID_BREP('{label}',#2);\n"
        "ENDSEC;\n"
        "END-ISO-10303-21;\n"
    )


class _MockTruck123d:
    class Refused(RuntimeError):
        pass

    class RefusalNotBuilt(Refused):
        pass

    class RefusalEmpty(Refused):
        pass

    class Unresolved(RuntimeError):
        pass

    def __init__(
        self,
        *,
        exact_available: bool = True,
        bbox: list[list[float]] | None = None,
        volume: float | None = None,
        area: float | None = None,
        mesh_override: tuple[list[tuple[float, float, float]], list[tuple[int, int, int]]] | None = None,
        split_sharp: bool = True,
        step_mode: str = "valid",
        step_inspect_result: dict[str, Any] | None = None,
        step_inspect_error: Exception | None = None,
        expose_step_reader: bool = False,
    ) -> None:
        self.exact_available = exact_available
        self.bbox = bbox if bbox is not None else [[-5.0, -10.0, -15.0], [5.0, 10.0, 15.0]]
        dx = self.bbox[1][0] - self.bbox[0][0]
        dy = self.bbox[1][1] - self.bbox[0][1]
        dz = self.bbox[1][2] - self.bbox[0][2]
        self.volume = float(volume if volume is not None else dx * dy * dz)
        self.area = float(area if area is not None else 2.0 * (dx * dy + dy * dz + dz * dx))
        self.mesh_override = mesh_override
        self.split_sharp = split_sharp
        self.step_mode = step_mode
        self.step_inspect_result = step_inspect_result
        self.step_inspect_error = step_inspect_error
        self.seen_deflections: list[float | None] = []
        if expose_step_reader:
            self.bd_inspect_step = self._bd_inspect_step

    def set_flux_arm_enabled(self, _flag: bool) -> None:
        return None

    def bd_realize(self, _tree_json: str) -> str:
        return json.dumps({"ok": True, "witness": 1})

    def bd_realize_facts(self, tree_json: str) -> str:
        node = json.loads(tree_json)
        if "fillet" in node and float(node["fillet"].get("radius", 0.0)) > 8.0:
            raise self.RefusalNotBuilt("R6-assemble: fillet exceeds half-width")
        if "boolean" in node and node["boolean"].get("mode") == "subtract":
            b = node["boolean"]
            if b.get("a") == b.get("b"):
                raise self.RefusalEmpty("R6-assemble: empty set")
        return json.dumps(
            {
                "ok": True,
                "exact_available": self.exact_available,
                "volume": self.volume,
                "area": self.area,
                "bbox": self.bbox,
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

    def bd_realize_glb(self, _tree_json: str, path: str, deflection: float | None = 0.02) -> str:
        self.seen_deflections.append(deflection)
        if self.mesh_override is not None:
            verts, tris = self.mesh_override
        else:
            verts, tris = _box_mesh(tuple(self.bbox[0]), tuple(self.bbox[1]))  # type: ignore[arg-type]
        if self.split_sharp and tris:
            verts, tris = _split_sharp_verts_mesh(verts, tris)
        Path(path).write_bytes(_build_glb_bytes(verts, tris))
        return json.dumps({"ok": True, "parts": 1, "triangles": len(tris), "accuracy": {}})

    def bd_realize_step(self, _tree_json: str, step_path: str, schema: str = "ap214") -> str:
        p = Path(step_path)
        if self.step_mode == "raise_refused":
            raise self.RefusalNotBuilt("cannot export STEP")
        if self.step_mode == "bad_ok":
            p.write_text(_valid_step_text(), encoding="utf-8")
            return json.dumps({"ok": False, "bytes": 100, "volume": self.volume, "area": self.area, "reason": "bad"})
        if self.step_mode == "zero_bytes":
            p.write_text("", encoding="utf-8")
            return json.dumps({"ok": True, "bytes": 0, "volume": self.volume, "area": self.area})
        if self.step_mode == "bad_framing":
            p.write_text("GARBAGE STEP FILE\n", encoding="utf-8")
            return json.dumps({"ok": True, "bytes": 18, "volume": self.volume, "area": self.area})
        if self.step_mode == "missing_sections":
            p.write_text("ISO-10303-21;\nBROKEN\nEND-ISO-10303-21;\n", encoding="utf-8")
            return json.dumps({"ok": True, "bytes": 40, "volume": self.volume, "area": self.area})
        if self.step_mode == "volume_mismatch":
            text = _valid_step_text()
            p.write_text(text, encoding="utf-8")
            return json.dumps(
                {
                    "ok": True,
                    "schema": schema,
                    "solids": 1,
                    "faces": 6,
                    "volume": self.volume * (1.0 + 1.0e-9),
                    "area": self.area,
                    "bytes": len(text),
                }
            )
        if self.step_mode == "area_mismatch":
            text = _valid_step_text()
            p.write_text(text, encoding="utf-8")
            return json.dumps(
                {
                    "ok": True,
                    "schema": schema,
                    "solids": 1,
                    "faces": 6,
                    "volume": self.volume,
                    "area": self.area * (1.0 + 1.0e-9),
                    "bytes": len(text),
                }
            )
        text = _valid_step_text()
        p.write_text(text, encoding="utf-8")
        return json.dumps(
            {
                "ok": True,
                "schema": schema,
                "solids": 1,
                "shells": 1,
                "faces": 6,
                "edges": 12,
                "vertices": 8,
                "volume": self.volume,
                "area": self.area,
                "bytes": len(text),
            }
        )

    def _bd_inspect_step(self, _step_path: str) -> str:
        if self.step_inspect_error is not None:
            raise self.step_inspect_error
        if self.step_inspect_result is not None:
            return json.dumps(self.step_inspect_result)
        return json.dumps({"ok": True, "solids": 1, "faces": 6, "volume": self.volume, "area": self.area})


def _make_door_ctx(mock: _MockTruck123d) -> tuple[Any, Any, Any]:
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


def _write_fake_truck123d_pkg(pkg_dir: Path, *, exact_available: bool = True) -> Path:
    """Create an importable fake truck123d.py module for subprocess CLI tests."""
    mod_file = pkg_dir / "mock_truck123d.py"
    mod_file.write_text(
        f"""
import json, struct
from pathlib import Path

class Refused(RuntimeError):
    pass

class RefusalNotBuilt(Refused):
    pass

class Unresolved(RuntimeError):
    pass

def set_flux_arm_enabled(_flag):
    pass

def bd_realize(_tree_json):
    return json.dumps({{"ok": True, "witness": 1}})

def bd_realize_facts(_tree_json):
    return json.dumps({{
        "ok": True,
        "exact_available": {exact_available!r},
        "volume": 6000.0,
        "area": 2200.0,
        "bbox": [[-5.0, -10.0, -15.0], [5.0, 10.0, 15.0]],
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
    }})

def bd_realize_glb(_tree_json, path, deflection=0.02):
    verts = [
        (-5.0, -10.0, -15.0), (5.0, -10.0, -15.0), (5.0, 10.0, -15.0), (-5.0, 10.0, -15.0),
        (-5.0, -10.0, 15.0), (5.0, -10.0, 15.0), (5.0, 10.0, 15.0), (-5.0, 10.0, 15.0),
    ]
    tris = [
        (0, 2, 1), (0, 3, 2), (4, 5, 6), (4, 6, 7),
        (0, 1, 5), (0, 5, 4), (1, 2, 6), (1, 6, 5),
        (2, 3, 7), (2, 7, 6), (3, 0, 4), (3, 4, 7),
    ]
    pos_bytes = b"".join(struct.pack("<3f", *v) for v in verts)
    idx_bytes = b"".join(struct.pack("<3I", *t) for t in tris)
    bin_blob = pos_bytes + idx_bytes
    while len(bin_blob) % 4 != 0:
        bin_blob += b"\\x00"
    gltf = {{
        "asset": {{"version": "2.0"}},
        "scene": 0,
        "scenes": [{{"nodes": [0]}}],
        "nodes": [{{"mesh": 0}}],
        "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0}}, "indices": 1}}]}}],
        "buffers": [{{"byteLength": len(bin_blob)}}],
        "bufferViews": [
            {{"buffer": 0, "byteOffset": 0, "byteLength": len(pos_bytes), "target": 34962}},
            {{"buffer": 0, "byteOffset": len(pos_bytes), "byteLength": len(idx_bytes), "target": 34963}},
        ],
        "accessors": [
            {{"bufferView": 0, "componentType": 5126, "count": len(verts), "type": "VEC3"}},
            {{"bufferView": 1, "componentType": 5125, "count": len(tris) * 3, "type": "SCALAR"}},
        ],
    }}
    json_bytes = json.dumps(gltf, separators=(",", ":")).encode("utf-8")
    while len(json_bytes) % 4 != 0:
        json_bytes += b" "
    total_len = 12 + 8 + len(json_bytes) + 8 + len(bin_blob)
    glb = (
        struct.pack("<III", 0x46546C67, 2, total_len)
        + struct.pack("<II", len(json_bytes), 0x4E4F534A)
        + json_bytes
        + struct.pack("<II", len(bin_blob), 0x004E4942)
        + bin_blob
    )
    Path(path).write_bytes(glb)
    return json.dumps({{"ok": True, "parts": 1, "triangles": 12, "accuracy": {{}}}})

def bd_realize_step(_tree_json, step_path, schema="ap214"):
    text = (
        "ISO-10303-21;\\nHEADER;\\nENDSEC;\\nDATA;\\n"
        "#1=MANIFOLD_SOLID_BREP('box',#2);\\nENDSEC;\\nEND-ISO-10303-21;\\n"
    )
    Path(step_path).write_text(text, encoding="utf-8")
    return json.dumps({{
        "ok": True, "schema": schema, "solids": 1, "shells": 1, "faces": 6,
        "edges": 12, "vertices": 8, "volume": 6000.0, "area": 2200.0, "bytes": len(text),
    }})
""",
        encoding="utf-8",
    )
    return mod_file


def test_cli_dual_dispatch_and_wrapper(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str], restore_modules) -> None:
    mock = _MockTruck123d()
    ctx = _make_door_ctx(mock)
    monkeypatch.setattr(runner, "_install_door", lambda _ext=None: ctx)

    stl_sub = tmp_path / "sub.stl"
    step_sub = tmp_path / "sub.step"
    rc_sub = runner.main(["run", "primitives/box-centered", str(stl_sub), str(step_sub)])
    assert rc_sub == 0
    out_lines = capsys.readouterr().out.strip().splitlines()
    assert len(out_lines) == 1
    payload_sub = json.loads(out_lines[-1])
    assert payload_sub["status"] == "ok"
    assert payload_sub["step_verified"] is True
    assert stl_sub.is_file() and step_sub.is_file()

    stl_pos = tmp_path / "pos.stl"
    step_pos = tmp_path / "pos.step"
    rc_pos = runner.main(["primitives/box-centered", str(stl_pos), str(step_pos), "--verify-step"])
    assert rc_pos == 0
    pos_lines = capsys.readouterr().out.strip().splitlines()
    assert len(pos_lines) == 1
    payload_pos = json.loads(pos_lines[-1])
    assert payload_pos["status"] == "ok"
    assert payload_pos["step_roundtrip_method"] == "part21_structural"
    assert stl_pos.is_file() and step_pos.is_file()

    # Subprocess test of executable POSIX wrapper `tools/brepbench/run` from an unrelated cwd.
    ext_file = _write_fake_truck123d_pkg(tmp_path)
    wrapper = REPO_ROOT / "tools" / "brepbench" / "run"
    assert wrapper.is_file() and os.access(wrapper, os.X_OK)

    wrap_stl = tmp_path / "wrap.stl"
    wrap_step = tmp_path / "wrap.step"
    proc = subprocess.run(
        [str(wrapper), "primitives/box-centered", str(wrap_stl), str(wrap_step), "--ext", str(ext_file), "--verify-step"],
        cwd=str(tmp_path),
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr
    last_line = proc.stdout.strip().splitlines()[-1]
    assert " " not in last_line or '"reason"' in last_line  # compact single-line JSON
    wrap_payload = json.loads(last_line)
    assert wrap_payload["status"] == "ok"
    assert wrap_payload["mesh_closed"] is True
    assert wrap_stl.is_file() and wrap_step.is_file()

    # Refused via wrapper returns exit code 0 and removes pre-existing stale outputs.
    stale_stl = tmp_path / "stale.stl"
    stale_step = tmp_path / "stale.step"
    stale_stl.write_bytes(b"stale")
    stale_step.write_text("stale", encoding="utf-8")
    proc_ref = subprocess.run(
        [str(wrapper), "unknown/nonexistent-case", str(stale_stl), str(stale_step), "--ext", str(ext_file)],
        cwd=str(tmp_path),
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc_ref.returncode == 0
    ref_payload = json.loads(proc_ref.stdout.strip().splitlines()[-1])
    assert ref_payload["status"] == "refused"
    assert ref_payload["refusal_class"] == "RefusalUnsupported"
    assert not stale_stl.exists()
    assert not stale_step.exists()

    # Subprocess via `python3 -m tools.brepbench.run` from REPO_ROOT with TRUCK123D_PYEXT:
    # REPO_ROOT/truck123d/ namespace directory must not shadow the extension.
    pyext_dir = tmp_path / "pyext_dir"
    pyext_dir.mkdir()
    (pyext_dir / "truck123d.py").write_text(ext_file.read_text(encoding="utf-8"), encoding="utf-8")
    env_pyext = dict(os.environ)
    env_pyext["TRUCK123D_PYEXT"] = str(pyext_dir)
    env_pyext.pop("PYTHONPATH", None)
    pyext_stl = tmp_path / "pyext.stl"
    proc_pyext = subprocess.run(
        [sys.executable, "-m", "tools.brepbench.run", "primitives/box-centered", str(pyext_stl)],
        cwd=str(REPO_ROOT),
        env=env_pyext,
        capture_output=True,
        text=True,
        check=False,
    )
    assert proc_pyext.returncode == 0, proc_pyext.stderr
    pyext_payload = json.loads(proc_pyext.stdout.strip().splitlines()[-1])
    assert pyext_payload["status"] == "ok"
    assert pyext_stl.is_file()


def test_scale_aware_deflection_at_1e3_and_1e_minus3(tmp_path: Path, restore_modules) -> None:
    # 1e-3 scale box: diag = sqrt(3) * 1e-3 -> deflection = 5e-4 * diag (~8.66e-7).
    micro_bbox = [[0.0, 0.0, 0.0], [1.0e-3, 1.0e-3, 1.0e-3]]
    micro_diag = math.sqrt(3.0) * 1.0e-3
    micro_mock = _MockTruck123d(bbox=micro_bbox)
    res_micro = runner.run_case(
        "primitives/unit-cube-min",
        tmp_path / "micro.stl",
        door_ctx=_make_door_ctx(micro_mock),
    )
    assert res_micro["status"] == "ok"
    assert len(micro_mock.seen_deflections) == 1
    assert micro_mock.seen_deflections[0] == pytest.approx(5.0e-4 * micro_diag, rel=1e-12)
    assert res_micro["deflection"] < 1.0e-6

    # Ultra-micro scale box (1e-5): clamped at floor 1e-7.
    tiny_mock = _MockTruck123d(bbox=[[0.0, 0.0, 0.0], [1.0e-5, 1.0e-5, 1.0e-5]])
    res_tiny = runner.run_case(
        "primitives/unit-cube-min",
        tmp_path / "tiny.stl",
        door_ctx=_make_door_ctx(tiny_mock),
    )
    assert res_tiny["status"] == "ok"
    assert tiny_mock.seen_deflections[0] == pytest.approx(1.0e-7, rel=1e-12)

    # 1e3 scale box: 5e-4 * sqrt(3) * 1e3 > 0.02 -> capped at 0.02.
    macro_mock = _MockTruck123d(bbox=[[0.0, 0.0, 0.0], [1.0e3, 1.0e3, 1.0e3]])
    res_macro = runner.run_case(
        "primitives/unit-cube-min",
        tmp_path / "macro.stl",
        door_ctx=_make_door_ctx(macro_mock),
    )
    assert res_macro["status"] == "ok"
    assert macro_mock.seen_deflections[0] == pytest.approx(0.02, rel=1e-12)


def test_micro_scale_submicron_edge_closedness_breaks_naive_round6_but_passes_relative(tmp_path: Path, restore_modules) -> None:
    """A 1e-3 scale box with a 3e-7 beveled chamfer step collapses under round(coord, 6),
    but stays closed and manifold under indexed GLB + scale-relative STL quantization.
    """
    # Build a closed 1e-3 x 1e-3 x 1e-3 prism-with-notch where two vertices are 3e-7 apart in X and Y.
    # Base rectangle at z=0 and z=1e-3 with a 5-gon cross-section (10 vertices, 16 triangles, closed manifold).
    s = 1.0e-3
    eps = 3.0e-7  # < 5e-7, so round(coord, 6) collapses (s, 0) and (s - eps, eps)!
    poly = [
        (0.0, 0.0),
        (s - eps, 0.0),
        (s, eps),
        (s, s),
        (0.0, s),
    ]
    verts = [(x, y, 0.0) for (x, y) in poly] + [(x, y, s) for (x, y) in poly]
    # Exact area of pentagon = s^2 - 0.5 * eps^2
    area2d = s * s - 0.5 * eps * eps
    vol = area2d * s
    perim = 2.0 * s + 2.0 * (s - eps) + math.sqrt(2.0) * eps
    area = 2.0 * area2d + perim * s
    tris = [
        # bottom (z=0, normal -Z)
        (0, 2, 1), (0, 3, 2), (0, 4, 3),
        # top (z=s, normal +Z)
        (5, 6, 7), (5, 7, 8), (5, 8, 9),
    ]
    for i in range(5):
        j = (i + 1) % 5
        tris.append((i, j, 5 + j))
        tris.append((i, 5 + j, 5 + i))

    # Confirm the old hardcoded round(coord, 6) WOULD have collapsed (s-eps, 0) and (s, eps) into (0.001, 0.0)!
    assert round(s - eps, 6) == round(s, 6) and round(0.0, 6) == round(eps, 6)

    mock = _MockTruck123d(
        bbox=[[0.0, 0.0, 0.0], [s, s, s]],
        volume=vol,
        area=area,
        mesh_override=(verts, tris),
        split_sharp=True,
    )
    stl_out = tmp_path / "micro_bevel.stl"
    res = runner.run_case("primitives/unit-cube-min", stl_out, door_ctx=_make_door_ctx(mock))
    assert res["status"] == "ok", res
    assert res["glb_closed"] is True
    assert res["stl_closed"] is True
    assert res["mesh_closed"] is True
    assert res["mesh_triangles"] == len(tris)
    assert res["mesh_volume_rel_err"] < 1.0e-5
    assert stl_out.is_file()


def test_mesh_open_and_volume_mismatch_refusals_unlink_stale_outputs(tmp_path: Path, restore_modules) -> None:
    bbox = [[0.0, 0.0, 0.0], [10.0, 10.0, 10.0]]
    verts, tris = _box_mesh((0.0, 0.0, 0.0), (10.0, 10.0, 10.0))

    # 1. Open mesh (drop 1 triangle) -> RefusalMeshOpen and unlinks stale STL & STEP.
    stl_open = tmp_path / "open.stl"
    step_open = tmp_path / "open.step"
    stl_open.write_bytes(b"stale stl")
    step_open.write_text("stale step", encoding="utf-8")
    open_mock = _MockTruck123d(bbox=bbox, volume=1000.0, area=600.0, mesh_override=(verts, tris[:-1]))
    res_open = runner.run_case("primitives/unit-cube-min", stl_open, out_step=step_open, door_ctx=_make_door_ctx(open_mock))
    assert res_open["status"] == "refused"
    assert res_open["refusal_class"] == "RefusalMeshOpen"
    assert not stl_open.exists()
    assert not step_open.exists()

    # 2. Non-manifold mesh (duplicate 1 triangle so an edge has multiplicity > 1) -> RefusalMeshOpen.
    nonman_mock = _MockTruck123d(bbox=bbox, volume=1000.0, area=600.0, mesh_override=(verts, [*tris, tris[0]]))
    res_nonman = runner.run_case("primitives/unit-cube-min", tmp_path / "nm.stl", door_ctx=_make_door_ctx(nonman_mock))
    assert res_nonman["status"] == "refused"
    assert res_nonman["refusal_class"] == "RefusalMeshOpen"

    # 3. Zero triangles -> RefusalMeshOpen.
    empty_mesh_mock = _MockTruck123d(bbox=bbox, volume=1000.0, area=600.0, mesh_override=(verts, []))
    res_empty_mesh = runner.run_case("primitives/unit-cube-min", tmp_path / "empty.stl", door_ctx=_make_door_ctx(empty_mesh_mock))
    assert res_empty_mesh["status"] == "refused"
    assert res_empty_mesh["refusal_class"] == "RefusalMeshOpen"

    # 4. Mesh volume differs by > 2e-2 (box mesh volume 1000 vs facts volume 1050) -> RefusalMeshVolumeMismatch.
    stl_vol = tmp_path / "vol.stl"
    step_vol = tmp_path / "vol.step"
    stl_vol.write_bytes(b"stale")
    step_vol.write_text("stale", encoding="utf-8")
    vol_mock = _MockTruck123d(bbox=bbox, volume=1050.0, area=600.0, mesh_override=(verts, tris))
    res_vol = runner.run_case("primitives/unit-cube-min", stl_vol, out_step=step_vol, door_ctx=_make_door_ctx(vol_mock))
    assert res_vol["status"] == "refused"
    assert res_vol["refusal_class"] == "RefusalMeshVolumeMismatch"
    assert not stl_vol.exists()
    assert not step_vol.exists()

    # 5. Mesh volume within 2e-2 (1% difference) -> ok.
    ok_vol_mock = _MockTruck123d(bbox=bbox, volume=1010.0, area=600.0, mesh_override=(verts, tris))
    res_ok_vol = runner.run_case("primitives/unit-cube-min", tmp_path / "okvol.stl", door_ctx=_make_door_ctx(ok_vol_mock))
    assert res_ok_vol["status"] == "ok"


def test_faceted_fallback_and_invalid_params_and_kernel_refusal_cleanup(tmp_path: Path, restore_modules) -> None:
    stl_fac = tmp_path / "fac.stl"
    step_fac = tmp_path / "fac.step"
    stl_fac.write_bytes(b"stale")
    step_fac.write_text("stale", encoding="utf-8")
    fac_mock = _MockTruck123d(exact_available=False)
    res_fac = runner.run_case("primitives/box-centered", stl_fac, out_step=step_fac, door_ctx=_make_door_ctx(fac_mock))
    assert res_fac["status"] == "refused"
    assert res_fac["refusal_class"] == "RefusalFacetedFallback"
    assert not stl_fac.exists()
    assert not step_fac.exists()

    # Non-finite BREP_BENCH_PARAMS -> RefusalInvalidParams and cleanup.
    stl_par = tmp_path / "par.stl"
    stl_par.write_bytes(b"stale")
    ok_mock = _MockTruck123d()
    res_par = runner.run_case(
        "boolean/bored-block-param",
        stl_par,
        env={"BREP_BENCH_PARAMS": '{"length": NaN}'},
        door_ctx=_make_door_ctx(ok_mock),
    )
    assert res_par["status"] == "refused"
    assert res_par["refusal_class"] == "RefusalInvalidParams"
    assert not stl_par.exists()

    # Kernel R6 refusal -> refused and cleanup.
    stl_r6 = tmp_path / "r6.stl"
    stl_r6.write_bytes(b"stale")
    res_r6 = runner.run_case("degenerate/fillet-over-limit-r6", stl_r6, door_ctx=_make_door_ctx(ok_mock))
    assert res_r6["status"] == "refused"
    assert res_r6["refusal_class"] == "RefusalNotBuilt"
    assert not stl_r6.exists()


@pytest.mark.parametrize(
    "step_mode",
    ["bad_ok", "zero_bytes", "bad_framing", "volume_mismatch", "area_mismatch", "raise_refused"],
)
def test_step_export_validation_refusals_clean_outputs(tmp_path: Path, step_mode: str, restore_modules) -> None:
    stl_path = tmp_path / f"{step_mode}.stl"
    step_path = tmp_path / f"{step_mode}.step"
    mock = _MockTruck123d(step_mode=step_mode)
    res = runner.run_case(
        "primitives/box-centered",
        stl_path,
        out_step=step_path,
        door_ctx=_make_door_ctx(mock),
    )
    assert res["status"] == "refused"
    if step_mode == "raise_refused":
        assert res["refusal_class"] == "RefusalNotBuilt"
    else:
        assert res["refusal_class"] == "RefusalStepInvalid"
    assert not stl_path.exists()
    assert not step_path.exists()


def test_verify_step_roundtrip_modes(tmp_path: Path, restore_modules) -> None:
    # 1. Missing Part-21 HEADER/DATA/ENDSEC caught under --verify-step.
    bad_sec_mock = _MockTruck123d(step_mode="missing_sections")
    stl_bad = tmp_path / "badsec.stl"
    step_bad = tmp_path / "badsec.step"
    res_bad = runner.run_case(
        "primitives/box-centered",
        stl_bad,
        out_step=step_bad,
        verify_step=True,
        door_ctx=_make_door_ctx(bad_sec_mock),
    )
    assert res_bad["status"] == "refused"
    assert res_bad["refusal_class"] == "RefusalStepInvalid"
    assert not stl_bad.exists() and not step_bad.exists()

    # 2. --verify-step with truck123d STEP reader present (pass + fail).
    reader_ok_mock = _MockTruck123d(expose_step_reader=True)
    res_reader_ok = runner.run_case(
        "primitives/box-centered",
        tmp_path / "reader_ok.stl",
        verify_step=True,
        door_ctx=_make_door_ctx(reader_ok_mock),
    )
    assert res_reader_ok["status"] == "ok"
    assert res_reader_ok["step_verified"] is True
    assert res_reader_ok["step_roundtrip_method"] == "bd_inspect_step"
    assert "step_path" not in res_reader_ok  # no stray OUT.step when omitted

    reader_bad_mock = _MockTruck123d(
        expose_step_reader=True,
        step_inspect_result={"ok": True, "solids": 0, "faces": 0},
    )
    stl_rb = tmp_path / "rb.stl"
    step_rb = tmp_path / "rb.step"
    res_rb = runner.run_case(
        "primitives/box-centered",
        stl_rb,
        out_step=step_rb,
        verify_step=True,
        door_ctx=_make_door_ctx(reader_bad_mock),
    )
    assert res_rb["status"] == "refused"
    assert res_rb["refusal_class"] == "RefusalStepInvalid"
    assert not stl_rb.exists() and not step_rb.exists()

    # 3. --verify-step with `look inspect --json` binary.
    fake_look = tmp_path / "fake_look"
    fake_look.write_text(
        """#!/usr/bin/env python3
import json, sys
if sys.argv[1:2] == ["inspect"] and "--json" in sys.argv:
    print(json.dumps({
        "status": "ok",
        "statistics": {
            "triangles": 12,
            "bounds": {"min": [-5.0, -10.0, -15.0], "max": [5.0, 10.0, 15.0]},
        },
    }))
    sys.exit(0)
sys.exit(2)
""",
        encoding="utf-8",
    )
    fake_look.chmod(0o755)
    look_mock = _MockTruck123d()
    step_lk = tmp_path / "lk.step"
    res_lk = runner.run_case(
        "primitives/box-centered",
        tmp_path / "lk.stl",
        out_step=step_lk,
        verify_step=True,
        look_bin=fake_look,
        door_ctx=_make_door_ctx(look_mock),
    )
    assert res_lk["status"] == "ok"
    assert res_lk["step_roundtrip_method"] == "look_inspect"
    assert step_lk.is_file()

    # Failing `look inspect` refuses cleanly and unlinks outputs.
    bad_look = tmp_path / "bad_look"
    bad_look.write_text("#!/usr/bin/env sh\necho 'invalid STEP' >&2\nexit 1\n", encoding="utf-8")
    bad_look.chmod(0o755)
    stl_blk = tmp_path / "blk.stl"
    step_blk = tmp_path / "blk.step"
    res_blk = runner.run_case(
        "primitives/box-centered",
        stl_blk,
        out_step=step_blk,
        verify_step=True,
        look_bin=bad_look,
        door_ctx=_make_door_ctx(look_mock),
    )
    assert res_blk["status"] == "refused"
    assert res_blk["refusal_class"] == "RefusalStepInvalid"
    assert not stl_blk.exists() and not step_blk.exists()


def test_batch_verify_step(monkeypatch: pytest.MonkeyPatch, restore_modules) -> None:
    mock = _MockTruck123d(expose_step_reader=True)
    ctx = _make_door_ctx(mock)
    monkeypatch.setattr(runner, "_install_door", lambda _ext=None: ctx)
    out = runner.run_batch(prefix="primitives/box-centered", verify_step=True)
    assert out["total"] == 1
    row = out["results"][0]
    assert row["status"] == "ok"
    assert row["step_verified"] is True
    assert row["step_roundtrip_method"] == "bd_inspect_step"


def test_step_fixture_execution_and_missing_fixture_refusal(tmp_path: Path, restore_modules) -> None:
    import gzip

    from tools.brepbench.categories.integration import STEP_FIXTURE_FILES

    class _StepImportMock(_MockTruck123d):
        def __init__(self, *, report_override: dict[str, Any] | None = None, expose_import: bool = True) -> None:
            super().__init__()
            self.imported_paths: list[str] = []
            self.imported_bodies: list[str] = []
            self.report_override = report_override
            if expose_import:
                self.bd_import_step = self._bd_import_step

        def _bd_import_step(self, step_path_or_str: str, _strict_certified: bool = False) -> str:
            self.imported_paths.append(step_path_or_str)
            self.imported_bodies.append(Path(step_path_or_str).read_text(encoding="utf-8"))
            if self.report_override is not None:
                return json.dumps(self.report_override)
            return json.dumps(
                {
                    "ok": True,
                    "schema": "AP242",
                    "solids": 1,
                    "faces": 120,
                    "edges": 360,
                    "vertices": 240,
                    "volume": 332122.9,
                    "area": 354787.65,
                    "mesh_volume": 332120.0,
                    "ignored_open_shells": 0,
                    "grade": "certified",
                    "max_eta": 0.0,
                    "per_solid": [],
                }
            )

    empty_specs = tmp_path / "empty_specs"
    empty_specs.mkdir()
    mock_absent = _StepImportMock()
    for cid in STEP_FIXTURE_FILES:
        stale_stl = tmp_path / f"{cid.replace('/', '_')}.stl"
        stale_stl.write_bytes(b"stale")
        res = runner.run_case(
            cid,
            stale_stl,
            env={"BREP_BENCH_SPECS_DIR": str(empty_specs)},
            door_ctx=_make_door_ctx(mock_absent),
        )
        assert res["status"] == "refused"
        assert res["refusal_class"] == "RefusalUnsupported"
        assert not stale_stl.exists()
    assert not mock_absent.imported_paths

    specs_root = tmp_path / "specs"
    integ_dir = specs_root / "cases" / "integration"
    integ_dir.mkdir(parents=True)
    step_text = _valid_step_text("integration_fixture")
    for fname in STEP_FIXTURE_FILES.values():
        (integ_dir / fname).write_bytes(gzip.compress(step_text.encode("utf-8")))

    mock_ok = _StepImportMock()
    res_ok = runner.run_case(
        "integration/nist-ctc-03",
        tmp_path / "nist03.stl",
        env={"BREP_BENCH_SPECS_DIR": str(specs_root)},
        door_ctx=_make_door_ctx(mock_ok),
    )
    assert res_ok["status"] == "ok", res_ok
    assert res_ok["volume"] == pytest.approx(332122.9)
    assert res_ok["area"] == pytest.approx(354787.65)
    assert res_ok["exact_available"] is True
    assert res_ok["topology"]["faces"] == 120
    assert len(mock_ok.imported_paths) == 1
    assert mock_ok.imported_paths[0].endswith("nist-ctc-03.step")
    assert mock_ok.imported_bodies[0] == step_text

    mock_no_fn = _StepImportMock(expose_import=False)
    res_no_fn = runner.run_case(
        "integration/benchy",
        tmp_path / "benchy.stl",
        env={"BREP_BENCH_SPECS_DIR": str(specs_root)},
        door_ctx=_make_door_ctx(mock_no_fn),
    )
    assert res_no_fn["status"] == "refused"
    assert res_no_fn["refusal_class"] == "RefusalUnsupported"

    mock_bad_mesh = _StepImportMock(
        report_override={
            "ok": True,
            "solids": 1,
            "faces": 10,
            "edges": 20,
            "vertices": 12,
            "volume": 1000.0,
            "area": 600.0,
            "mesh_volume": 1200.0,
        }
    )
    res_bad_mesh = runner.run_case(
        "integration/benchy",
        tmp_path / "benchy_bad.stl",
        env={"BREP_BENCH_SPECS_DIR": str(specs_root)},
        door_ctx=_make_door_ctx(mock_bad_mesh),
    )
    assert res_bad_mesh["status"] == "refused"
    assert res_bad_mesh["refusal_class"] == "RefusalMeshVolumeMismatch"


def test_runner_dispatches_catalog_612_case(tmp_path: Path, restore_modules) -> None:
    mock = _MockTruck123d()
    res = runner.run_case(
        "fill/coons-patch-of-four-lines",
        tmp_path / "coons.stl",
        door_ctx=_make_door_ctx(mock),
    )
    assert res["status"] == "ok"
    assert res["case"] == "fill/coons-patch-of-four-lines"
