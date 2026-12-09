"""Offline verification suite for look's Bathos 0.20.0 parity declarations and adapter."""

from __future__ import annotations

from datetime import UTC, datetime
import hashlib
import json
import math
from pathlib import Path
import tomllib
from typing import Any, Mapping
import pytest

from bathos.catalog import write_run
from bathos.parity.declare import declare_parity_record, load_parsed_declaration
from bathos.parity.discrepancy import (
    parse_discrepancies_toml,
    redact_discrepancies_for_implementer,
    register_discrepancies,
    validate_discrepancy_entry,
)
from bathos.parity.g21 import _check_three_evidence_items
from bathos.parity.grader import grade_parity_record
from bathos.parity.judgement import append_judgement, parse_judgement
from bathos.parity.schema import compute_cell_id, validate_declaration
from bathos.parity.store import ParityStore
from bathos.schema import Run

from parity.look_bathos_adapter import (
    CONTINUOUS_KEYS,
    FAR_SHIFT,
    KNOWN_BASELINE_COMMIT,
    PRIOR_BASELINE_COMMIT,
    TOPOLOGY_KEYS,
    RefusalFacetedFallback,
    _rust_kernel_commit,
    build_manifest_a_cases,
    build_probe_record,
    make_cutter_129_leaves_tree,
    realize_exact_facts,
    run_manifest_grading,
    run_negative_controls,
)

PARITY_DIR = Path(__file__).resolve().parents[1]


def _box_bbox(part: Mapping[str, Any]) -> tuple[float, float, float, float, float, float]:
    s = part["solid"]
    hx = float(s["length"]) * 0.5
    hy = float(s["width"]) * 0.5
    hz = float(s["height"]) * 0.5
    x, y, z = float(part["x"]), float(part["y"]), float(part["z"])
    return (x - hx, y - hy, z - hz, x + hx, y + hy, z + hz)


def _eval_offline_analytic_tree(node: Mapping[str, Any]) -> dict[str, Any]:
    """Deterministic closed-form geometry evaluator for offline unit/end-to-end grading tests."""
    cases = build_manifest_a_cases()
    node_canon = json.dumps(node, sort_keys=True, separators=(",", ":"))
    for case in cases.values():
        if json.dumps(case.tree, sort_keys=True, separators=(",", ":")) == node_canon:
            c = case.continuous_f64
            t = case.topology_i64 or (1, 6, 6, 12, 1, 1, 2, 2, 0, 0, 0, 0)
            return {
                "ok": True,
                "exact_available": True,
                "volume": c[0],
                "area": c[1],
                "bbox": [[c[2], c[3], c[4]], [c[5], c[6], c[7]]],
                "valid": bool(t[0]),
                "faces": t[1],
                "logical_faces": t[2],
                "edges": t[3],
                "shells": t[4],
                "components": t[5],
                "euler_characteristic": t[6],
                "normalized_euler_characteristic": t[7],
                "open_edges": t[8],
                "nonmanifold_edges": t[9],
                "pinch_vertices": t[10],
                "irregular_vertex_links": t[11],
                "revision": 42,
                "member_count": 1,
            }

    tree_129, vol_129 = make_cutter_129_leaves_tree()
    if json.dumps(tree_129, sort_keys=True, separators=(",", ":")) == node_canon:
        return {
            "ok": True,
            "exact_available": True,
            "volume": vol_129,
            "area": 300.0 * 40.0 * 2.0 + 129.0 * 16.0,
            "bbox": [-150.0, -10.0, -10.0, 150.0, 10.0, 10.0],
            "valid": True,
            "faces": 6 + 129 * 5,
            "logical_faces": 6 + 129 * 5,
            "edges": 12 + 129 * 12,
            "shells": 1,
            "components": 1,
            "euler_characteristic": 2,
            "normalized_euler_characteristic": 2,
            "open_edges": 0,
            "nonmanifold_edges": 0,
            "pinch_vertices": 0,
            "irregular_vertex_links": 0,
            "revision": 99,
            "member_count": 1,
        }

    if "part" in node:
        p = node["part"]
        s = p["solid"]
        kind = s["kind"]
        x, y, z = float(p["x"]), float(p["y"]), float(p["z"])
        if kind == "box":
            lx, wy, hz = float(s["length"]), float(s["width"]), float(s["height"])
            vol = lx * wy * hz
            area = 2.0 * (lx * wy + lx * hz + wy * hz)
            bx0, by0, bz0, bx1, by1, bz1 = _box_bbox(p)
            return {
                "ok": True,
                "exact_available": True,
                "volume": vol,
                "area": area,
                "bbox": [[bx0, by0, bz0], [bx1, by1, bz1]],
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
                "revision": 7,
                "member_count": 1,
            }
        if kind == "sphere":
            r = float(s["radius"])
            return {
                "ok": True,
                "exact_available": True,
                "volume": 4.0 / 3.0 * math.pi * r**3,
                "area": 4.0 * math.pi * r**2,
                "bbox": [[x - r, y - r, z - r], [x + r, y + r, z + r]],
                "valid": True,
                "faces": 24,
                "logical_faces": 1,
                "edges": 12,
                "shells": 1,
                "components": 1,
                "euler_characteristic": 2,
                "normalized_euler_characteristic": 2,
                "open_edges": 0,
                "nonmanifold_edges": 0,
                "pinch_vertices": 0,
                "irregular_vertex_links": 0,
                "revision": 7,
                "member_count": 1,
            }
        if kind == "cylinder":
            r, h = float(s["radius"]), float(s["height"])
            return {
                "ok": True,
                "exact_available": True,
                "volume": math.pi * r * r * h,
                "area": 2.0 * math.pi * r * r + 2.0 * math.pi * r * h,
                "bbox": [[x - r, y - r, z - h * 0.5], [x + r, y + r, z + h * 0.5]],
                "valid": True,
                "faces": 14,
                "logical_faces": 3,
                "edges": 6,
                "shells": 1,
                "components": 1,
                "euler_characteristic": 2,
                "normalized_euler_characteristic": 2,
                "open_edges": 0,
                "nonmanifold_edges": 0,
                "pinch_vertices": 0,
                "irregular_vertex_links": 0,
                "revision": 7,
                "member_count": 1,
            }

    if "boolean" in node:
        b = node["boolean"]
        mode = b["mode"]
        if "part" in b["a"] and "part" in b["b"] and b["a"]["part"]["solid"]["kind"] == "box" and b["b"]["part"]["solid"]["kind"] == "box":
            ax0, ay0, az0, ax1, ay1, az1 = _box_bbox(b["a"]["part"])
            bx0, by0, bz0, bx1, by1, bz1 = _box_bbox(b["b"]["part"])
            va = (ax1 - ax0) * (ay1 - ay0) * (az1 - az0)
            vb = (bx1 - bx0) * (by1 - by0) * (bz1 - bz0)
            aa = _eval_offline_analytic_tree(b["a"])["area"]
            ab = _eval_offline_analytic_tree(b["b"])["area"]
            ix = max(0.0, min(ax1, bx1) - max(ax0, bx0))
            iy = max(0.0, min(ay1, by1) - max(ay0, by0))
            iz = max(0.0, min(az1, bz1) - max(az0, bz0))
            v_int = ix * iy * iz
            a_int = 2.0 * (ix * iy + ix * iz + iy * iz) if v_int > 0.0 else 0.0
            bbox_min = [ax0, ay0, az0]
            bbox_max = [ax1, ay1, az1]
            if mode == "intersect":
                return {
                    "ok": True,
                    "exact_available": True,
                    "volume": v_int,
                    "area": a_int,
                    "bbox": [
                        [max(ax0, bx0), max(ay0, by0), max(az0, bz0)],
                        [min(ax1, bx1), min(ay1, by1), min(az1, bz1)],
                    ],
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
                    "revision": 11,
                    "member_count": 1,
                }
            if mode == "union":
                return {
                    "ok": True,
                    "exact_available": True,
                    "volume": va + vb - v_int,
                    "area": aa + ab - a_int,
                    "bbox": [
                        [min(ax0, bx0), min(ay0, by0), min(az0, bz0)],
                        [max(ax1, bx1), max(ay1, by1), max(az1, bz1)],
                    ],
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
                    "revision": 11,
                    "member_count": 1,
                }
            if mode == "subtract":
                return {
                    "ok": True,
                    "exact_available": True,
                    "volume": va - v_int,
                    "area": aa - a_int + (2.0 * (ix * iy + ix * iz + iy * iz) if v_int > 0.0 else 0.0),
                    "bbox": [bbox_min, bbox_max],
                    "valid": True,
                    "faces": 9,
                    "logical_faces": 9,
                    "edges": 21,
                    "shells": 1,
                    "components": 1,
                    "euler_characteristic": 2,
                    "normalized_euler_characteristic": 2,
                    "open_edges": 0,
                    "nonmanifold_edges": 0,
                    "pinch_vertices": 0,
                    "irregular_vertex_links": 0,
                    "revision": 11,
                    "member_count": 1,
                }

    raise AssertionError(f"Offline mock evaluator received unhandled tree: {node}")


class _MockTruck123d:
    def __init__(self, *, revision_offset: int = 0) -> None:
        self.revision_offset = revision_offset

    def bd_realize_facts(self, tree_json: str) -> str:
        res = _eval_offline_analytic_tree(json.loads(tree_json))
        res["revision"] = int(res["revision"]) + self.revision_offset
        return json.dumps(res)

    def bd_realize_faces(self, tree_json: str) -> str:
        return json.dumps({"ok": True, "faces": [{"id": 1}]})


def test_manifests_validate_schema_1_0_0() -> None:
    for fname in (
        "look_external_ref.parity.bth.toml",
        "look_metamorphic_opt.parity.bth.toml",
        "look_brepbench_ocp.parity.bth.toml",
    ):
        path = PARITY_DIR / fname
        _raw, parsed = load_parsed_declaration(path)
        issues = validate_declaration(parsed)
        assert not issues, f"{fname} failed validation: {issues}"
        pool_keys = set(parsed["environment"]["pool_critical"])
        assert "build_profile" in pool_keys
        assert "LOOK_NO_SINGLE_LEAF_FAST" in pool_keys
        assert "truck123d_so_sha256" in pool_keys
        assert not (pool_keys & {"jax_version", "torch_version", "cuda_version"})
        for ref in parsed.get("reference", ()):
            assert "14000001" not in str(ref.get("identity", {}).get("doi", ""))
        if fname == "look_metamorphic_opt.parity.bth.toml":
            refs_by_id = {r["id"]: r for r in parsed["reference"]}
            assert refs_by_id["look-prior-version"]["kind"] == "own_prior_version"
            assert refs_by_id["look-prior-version"]["identity"]["commit"] == PRIOR_BASELINE_COMMIT
            assert parsed["reference_set"]["authoritative"] == "look-prior-version"


def test_discrepancy_register_separates_cleanly_from_waivers(tmp_path: Path) -> None:
    for dfname, rec_id, decl_name in (
        ("look_external_ref.discrepancies.bth.toml", "look-external-ref-v1", "look_external_ref.parity.bth.toml"),
        ("look_brepbench_ocp.discrepancies.bth.toml", "look-brepbench-ocp-v1", "look_brepbench_ocp.parity.bth.toml"),
    ):
        dfile = PARITY_DIR / dfname
        parsed = parse_discrepancies_toml(dfile.read_text(encoding="utf-8"))
        assert parsed["discrepancy"] == []
        reg_res = register_discrepancies(
            dfile,
            record_id=rec_id,
            parity_store=tmp_path / "store" / rec_id,
            decl_path=PARITY_DIR / decl_name,
            write_toml=False,
        )
        assert reg_res.entries_registered == 0


def test_exact_available_enforced_and_revision_excluded() -> None:
    assert len(CONTINUOUS_KEYS) == 8
    assert len(TOPOLOGY_KEYS) == 12
    assert "revision" not in TOPOLOGY_KEYS

    box_tree = build_manifest_a_cases()["exact_area_box"].tree
    rec_a = realize_exact_facts(box_tree, module=_MockTruck123d(revision_offset=0))
    rec_b = realize_exact_facts(box_tree, module=_MockTruck123d(revision_offset=999))
    assert rec_a.topology_i64 == rec_b.topology_i64
    assert rec_a.raw_facts["revision"] != rec_b.raw_facts["revision"]

    class _FacetedMod:
        def bd_realize_facts(self, tree_json: str) -> str:
            payload = _eval_offline_analytic_tree(json.loads(tree_json))
            payload["exact_available"] = False
            return json.dumps(payload)

    with pytest.raises(RefusalFacetedFallback):
        realize_exact_facts(box_tree, module=_FacetedMod())

    class _PreT17FallbackMod:
        def bd_realize_facts(self, tree_json: str) -> str:
            payload = _eval_offline_analytic_tree(json.loads(tree_json))
            payload.pop("exact_available", None)
            payload["shells"] = 0
            payload["components"] = 0
            payload["edges"] = 0
            return json.dumps(payload)

        def bd_realize_faces(self, tree_json: str) -> str:
            return json.dumps({"ok": True, "faces": []})

    with pytest.raises(RefusalFacetedFallback):
        realize_exact_facts(box_tree, module=_PreT17FallbackMod())

    class _PyErrRefusalMod:
        def bd_realize_facts(self, tree_json: str) -> str:
            raise ValueError("R6-assemble: AssemblyNonManifold")

    from parity.look_bathos_adapter import RefusalInconclusive

    with pytest.raises(RefusalInconclusive):
        realize_exact_facts(box_tree, module=_PyErrRefusalMod())


def test_probe_record_non_jax_contract() -> None:
    probe = build_probe_record(
        probe_id="look-exact-area-box-probe",
        n_atoms=1,
        metrics={"wall_s": 0.0042, "exact_volume": 6000.0},
        scopes={"bd_realize_facts": (0.0042, 1), "faceted_unused": None},
        config={"build_profile": "release", "x64": True},
    )
    assert probe.stage == 0
    assert probe.n_atoms == 1
    assert probe.x64_enabled is True
    assert probe.platform == "cpu"
    assert probe.attribution_method == {"bd_realize_facts": "named_scope"}

    with pytest.raises(ValueError):
        build_probe_record(
            probe_id="bad-stage",
            n_atoms=1,
            metrics={"wall_s": 0.1},
            scopes={"bd_realize_facts": (0.1, 1)},
            stage=1,
        )
    with pytest.raises(ValueError):
        build_probe_record(
            probe_id="bad-x64",
            n_atoms=1,
            metrics={"wall_s": 0.1},
            scopes={"bd_realize_facts": (0.1, 1)},
            x64_enabled=False,
        )


def test_end_to_end_manifest_a_and_b_grading_and_report_verify(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    import parity.look_bathos_adapter as adapter

    store_dir = tmp_path / "parity_store"
    cat_dir = tmp_path / "catalog"
    mock = _MockTruck123d()

    res_a = run_manifest_grading(
        PARITY_DIR / "look_external_ref.parity.bth.toml",
        parity_dir=PARITY_DIR,
        parity_store=store_dir,
        catalog_dir=cat_dir,
        module=mock,
        build_profile="release",
    )
    assert res_a["overall"] == "pass", f"Manifest A clauses={res_a['clauses']}"
    assert res_a["report_verified"] is True

    result_a_obj = json.loads(Path(res_a["result_path"]).read_text(encoding="utf-8"))
    verdicts_by_stratum = {c["axis_value"]["stratum"]: c["verdict"] for c in result_a_obj["cells"] if c.get("axis_value")}
    assert verdicts_by_stratum["face_delete"] == "waived"
    assert verdicts_by_stratum["solid_grow_shrink_offset"] == "waived"
    assert verdicts_by_stratum["exact_area_box"] == "pass"
    assert result_a_obj["clauses"][0]["axes"]["coverage"]["knobs_uncovered"] == 0

    kernel_commit = _rust_kernel_commit(PARITY_DIR.parent)
    assert kernel_commit not in (PRIOR_BASELINE_COMMIT, KNOWN_BASELINE_COMMIT)

    res_b = run_manifest_grading(
        PARITY_DIR / "look_metamorphic_opt.parity.bth.toml",
        parity_dir=PARITY_DIR,
        parity_store=store_dir,
        catalog_dir=cat_dir,
        module=mock,
        build_profile="release",
    )
    assert res_b["overall"] == "pass", f"Manifest B clauses={res_b['clauses']}"
    assert res_b["report_verified"] is True
    assert res_b["clauses"][0]["passing"] == 13
    assert res_b["clauses"][0]["required"] == 13

    result_b_obj = json.loads(Path(res_b["result_path"]).read_text(encoding="utf-8"))
    assert all(c["verdict"] == "pass" and not c["flags"] for c in result_b_obj["cells"])

    store = ParityStore(store_dir)
    self_cells = [c for c in result_b_obj["cells"] if c["axis_value"]["law"] != "prior"]
    assert len(self_cells) == 8
    for c in self_cells:
        manifest = json.loads(store.get_bytes(c["cell_evidence_sha256"]).decode("utf-8"))
        assert manifest["witnesses"] == {"metamorphic_self": {"commit": kernel_commit, "dirty": False}}

    # Verify future kernel commits distinct from both PRIOR_BASELINE_COMMIT and KNOWN_BASELINE_COMMIT also pass.
    future_commit = "0123456789abcdef" * 2 + "01234567"
    assert future_commit not in (PRIOR_BASELINE_COMMIT, KNOWN_BASELINE_COMMIT, kernel_commit)
    monkeypatch.setattr(adapter, "_git_head_and_dirty", lambda _root: (future_commit, False))
    monkeypatch.setattr(adapter, "_rust_kernel_commit", lambda _root: future_commit)
    res_b_future = run_manifest_grading(
        PARITY_DIR / "look_metamorphic_opt.parity.bth.toml",
        parity_dir=PARITY_DIR,
        parity_store=tmp_path / "future_store",
        catalog_dir=tmp_path / "future_catalog",
        module=mock,
        build_profile="release",
    )
    assert res_b_future["overall"] == "pass", f"Future commit Manifest B clauses={res_b_future['clauses']}"
    assert res_b_future["report_verified"] is True
    assert res_b_future["clauses"][0]["passing"] == 13


def test_g21_discrepancy_evidence_and_redaction_gate(tmp_path: Path) -> None:
    """Exercise G21 validation, independent resolution actor, and clean-room leak checks."""
    cat_dir = tmp_path / "catalog"
    store_dir = tmp_path / "store"
    now_dt = datetime.now(UTC)
    now_iso = now_dt.isoformat()

    for rid in ("repro-run-1", "test-run-1"):
        write_run(
            Run(
                id=rid,
                project_slug="look",
                command="look_test",
                argv=["pytest"],
                git_hash=PRIOR_BASELINE_COMMIT,
                git_branch="wave2/t0-3-bathos-parity",
                git_dirty=False,
                timestamp=now_dt,
                status="completed",
                epistemic_class="confirmatory",
                stage_name="validation",
                git_provenance_source="git",
            ),
            cat_dir,
        )

    spec_sha = hashlib.sha256(b"cad-kernel-spec").hexdigest()
    entry = {
        "id": "disc_sample_policy",
        "kind": "policy_difference",
        "topic": "seam_orientation",
        "we_follow": "cad-kernel-dag-spec",
        "description": "Analytic seam edge orientation convention differs from closed-form single-patch sign.",
        "format_citation": {
            "source_id": "cad-kernel-dag-spec",
            "version": "261208",
            "section": "section-3",
            "sha256": spec_sha,
        },
        "reproduction_run_id": "repro-run-1",
        "our_test_run_id": "test-run-1",
        "normal_cell_ids": ["cell_box_continuous"],
        "judgement_id": "jdg_d82f1b4a6c9e3075",
    }
    issues = validate_discrepancy_entry(
        entry,
        references=[{"id": "cad-kernel-dag-spec", "role": "specification", "kind": "functional_spec"}],
    )
    assert not issues

    redacted = redact_discrepancies_for_implementer({"discrepancy": [entry]})
    assert redacted.document["discrepancy"][0]["id"] == "disc_sample_policy"

    # Also test G21 evaluation rejects if decider == implementation actor and passes for independent reviewer.
    append_judgement(
        store_dir,
        parse_judgement(
            {
                "id": "jdg_d82f1b4a6c9e3075",
                "step": "resolve_discrepancy",
                "subject": "look-external-ref-v1/discrepancy:disc_sample_policy",
                "choice": "accept_policy_difference",
                "rationale": "Policy difference is confined to seam orientation sign and normal box tests pass.",
                "alternatives": [{"option": "modify_upstream_sign", "why_set_aside": "Closed-form specification permits positive outward convention."}],
                "wrong_if": "Normal cells diverge.",
                "actor": {"kind": "person", "name": "parity-reviewer"},
                "created_at": now_iso,
            }
        ),
    )
    from bathos.catalog import read_runs

    runs_by_id = {r.id: r for r in read_runs(cat_dir)}
    ok_ev, _our_run = _check_three_evidence_items(
        entry=entry,
        cell_row={
            "cell_id": "cell_discrepant",
            "verdict": "fail",
            "flags": [],
            "use_id": "use-facts-continuous",
            "evidence_run_ids": ["test-run-1"],
        },
        runs_by_id=runs_by_id,
        expected_slug_norm="look",
        normal_passing_cell_ids=frozenset({"cell_box_continuous"}),
    )
    assert ok_ev is True


def test_dirty_tree_refuses_without_pin_copy_forgery(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    import parity.look_bathos_adapter as adapter

    monkeypatch.setattr(adapter, "_git_head_and_dirty", lambda _root: (PRIOR_BASELINE_COMMIT, True))
    with pytest.raises(adapter.LookKernelRefusal, match="dirty"):
        run_manifest_grading(
            PARITY_DIR / "look_external_ref.parity.bth.toml",
            parity_dir=PARITY_DIR,
            parity_store=tmp_path / "dirty_store",
            catalog_dir=tmp_path / "dirty_cat",
            module=_MockTruck123d(),
        )


def test_code_key_hashes_native_extension(tmp_path: Path) -> None:
    from bathos.parity.exit_shim import code_key_for
    from parity.look_bathos_adapter import write_run_code_key

    store = ParityStore(tmp_path / "ck_store")
    so_rel = tmp_path / "rel.so"
    so_qck = tmp_path / "qck.so"
    so_rel.write_bytes(b"ELF-release-bytes")
    so_qck.write_bytes(b"ELF-quick-bytes")

    write_run_code_key(store, "run-rel", package="parity", extra_files=[("truck123d_native", so_rel)])
    write_run_code_key(store, "run-qck", package="parity", extra_files=[("truck123d_native", so_qck)])
    ck_rel = code_key_for(store.root, "run-rel", "parity")
    ck_qck = code_key_for(store.root, "run-qck", "parity")
    assert ck_rel["status"] == "ok" and ck_rel["files"] == 2
    assert ck_qck["status"] == "ok" and ck_qck["files"] == 2
    assert ck_rel["code_digest"] != ck_qck["code_digest"]


def test_negative_controls_mc1_to_mc4() -> None:
    out = run_negative_controls(parity_dir=PARITY_DIR, module=_MockTruck123d())
    assert out["all_rejected"] is True
    for code in ("MC-1", "MC-2", "MC-3", "MC-4"):
        assert out["controls"][code]["rejected_as_expected"] is True
    mc3 = out["controls"]["MC-3"]
    assert "code_key_mismatch" in mc3["g06_flags"]
    assert any(f in mc3["g07_flags"] for f in ("runtime_not_unanimous", "static_env_not_unanimous"))


def _write_unit_box_glb(path: Path) -> None:
    """Write a minimal valid closed unit-cube GLB for offline runner STL tests."""
    import struct

    verts = [
        (0.0, 0.0, 0.0),
        (1.0, 0.0, 0.0),
        (1.0, 1.0, 0.0),
        (0.0, 1.0, 0.0),
        (0.0, 0.0, 1.0),
        (1.0, 0.0, 1.0),
        (1.0, 1.0, 1.0),
        (0.0, 1.0, 1.0),
    ]
    tris = [
        (0, 2, 1), (0, 3, 2),
        (4, 5, 6), (4, 6, 7),
        (0, 1, 5), (0, 5, 4),
        (1, 2, 6), (1, 6, 5),
        (2, 3, 7), (2, 7, 6),
        (3, 0, 4), (3, 4, 7),
    ]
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
    glb = (
        struct.pack("<III", 0x46546C67, 2, total_len)
        + struct.pack("<II", len(json_bytes), 0x4E4F534A)
        + json_bytes
        + struct.pack("<II", len(bin_blob), 0x004E4942)
        + bin_blob
    )
    path.write_bytes(glb)


class _BRepBenchOfflineMock:
    """Deterministic offline mock covering all BRepBench cases, GLB export, and typed refusals."""

    class Refused(RuntimeError):
        pass

    class RefusalNotBuilt(Refused):
        pass

    class RefusalInconclusive(Refused):
        pass

    class RefusalDisproven(Refused):
        pass

    class RefusalUnsupported(Refused):
        pass

    class RefusalEmpty(Refused):
        pass

    class Unresolved(RuntimeError):
        pass

    def __init__(self, *, force_exact_available: bool = True) -> None:
        self.force_exact_available = force_exact_available
        self._rev = 0

    def set_flux_arm_enabled(self, _flag: bool) -> None:
        return None

    def bd_realize(self, _tree_json: str) -> str:
        return json.dumps({"ok": True, "witness": 1})

    def bd_realize_edges(self, tree_json: str) -> str:
        node = json.loads(tree_json)
        part = node.get("part") if isinstance(node, dict) else None
        solid = part.get("solid") if isinstance(part, dict) else None
        if isinstance(solid, dict) and solid.get("kind") == "lathe":
            return json.dumps({
                "ok": True,
                "revision": 1,
                "edges": [
                    {
                        "member": 0,
                        "id": 101,
                        "handle": {"face_a": 1, "face_b": 2, "restriction": 0, "id": 101},
                        "geom_type": "CIRCLE",
                        "start": [12.0, 0.0, 8.0],
                        "end": [0.0, 12.0, 8.0],
                        "center": [0.0, 0.0, 8.0],
                        "length": 18.8495559,
                        "radius": 12.0,
                        "axis": [0.0, 0.0, 1.0],
                        "periodic": False,
                        "convexity": "convex",
                        "dihedral": 1.57079632679,
                        "face_ids": [1, 2],
                    }
                ],
            })
        return json.dumps({"ok": True, "revision": 1, "edges": []})

    def bd_realize_faces(self, _tree_json: str) -> str:
        return json.dumps({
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
        })

    def bd_realize_glb(self, _tree_json: str, path: str, **_kwargs: Any) -> str:
        _write_unit_box_glb(Path(path))
        return json.dumps({"ok": True, "parts": 1, "triangles": 12, "accuracy": {}})

    def bd_realize_facts(self, tree_json: str) -> str:
        node = json.loads(tree_json)
        self._rev += 1
        if "fillet" in node and float(node["fillet"].get("radius", 0.0)) > 8.0:
            raise self.RefusalNotBuilt("R6-assemble: fillet exceeds half-width")
        if "shell_rewrite" in node and float(node["shell_rewrite"].get("thickness", 0.0)) <= -8.0:
            raise self.RefusalNotBuilt("R6-assemble: shell thickness empties solid")
        if "boolean" in node and node["boolean"]["mode"] == "subtract":
            b = node["boolean"]
            if b["a"] == b["b"]:
                raise self.RefusalEmpty("R6-assemble: empty set")
        try:
            res = _eval_offline_analytic_tree(node)
        except AssertionError:
            h = int(hashlib.sha256(tree_json.encode("utf-8")).hexdigest()[:8], 16)
            vol = 100.0 + float(h % 500)
            area = 120.0 + float(h % 300)
            res = {
                "ok": True,
                "exact_available": self.force_exact_available,
                "volume": vol,
                "area": area,
                "bbox": [[-5.0, -5.0, -5.0], [5.0, 5.0, 5.0]],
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
                "revision": self._rev,
                "member_count": 1,
            }
        res["exact_available"] = self.force_exact_available
        res["revision"] = self._rev
        return json.dumps(res)


def test_brepbench_capability_partitioned_grading_and_waivers(tmp_path: Path) -> None:
    from bathos.parity.npy_stdlib import RawArray
    from bathos.parity.sealed_dump_writer import sealed_dump_arm, write_sealed_dump
    from parity.look_bathos_adapter import (
        BREPBENCH_IMPLEMENTED_STRATA,
        BREPBENCH_POLYHEDRAL_STRATA,
        UNIMPLEMENTED_WAIVED_STRATA,
        _brepbench_case_ids_for_stratum,
        evaluate_brepbench_stratum,
    )

    mock = _BRepBenchOfflineMock()
    dump_cases: dict[str, dict[str, Any]] = {}
    for stratum in BREPBENCH_IMPLEMENTED_STRATA:
        cids = _brepbench_case_ids_for_stratum(stratum)
        out = evaluate_brepbench_stratum(
            json.dumps({"stratum": stratum, "case_ids": cids, "use_id": "use-facts-continuous"}),
            module=mock,
        )
        dump_cases[stratum] = {
            "facts_continuous": RawArray.from_sequence(out["continuous"], dtype="<f8"),
            "facts_scalar": RawArray.from_sequence([r[:2] for r in out["continuous"]], dtype="<f8"),
            "facts_bbox": RawArray.from_sequence([r[2:] for r in out["continuous"]], dtype="<f8"),
        }
    for stratum in BREPBENCH_POLYHEDRAL_STRATA:
        cids = _brepbench_case_ids_for_stratum(stratum)
        out = evaluate_brepbench_stratum(
            json.dumps({"stratum": stratum, "case_ids": cids, "use_id": "use-facts-topology"}),
            module=mock,
        )
        dump_cases[stratum] = {"facts_topology": RawArray.from_sequence(out["topology"], dtype="<i8")}

    dump_dir = tmp_path / "brepbench_ocp_v1"
    tmp_dump_store = ParityStore(tmp_path / "dump_store")
    with sealed_dump_arm("reference", frameworks=("other",)) as arm:
        pass
    sd_res = write_sealed_dump(
        store=tmp_dump_store,
        upstream_repo="https://github.com/bmander/brep-bench",
        upstream_commit="session3-ocp-0.1.9",
        producer_script=PARITY_DIR / "look_bathos_adapter.py",
        cases=dump_cases,
        producer_run_id="look-sealed-brepbench-ocp-v1",
        frameworks=("other",),
        arm_runtimes={"reference": arm},
        out_dir=dump_dir,
    )

    import subprocess

    orig_toml = (PARITY_DIR / "look_brepbench_ocp.parity.bth.toml").read_text(encoding="utf-8")
    orig_sha = tomllib.loads(orig_toml)["reference"][0]["identity"]["dump_sha256"]
    decl_repo = tmp_path / "decl_repo"
    decl_repo.mkdir(parents=True, exist_ok=True)
    decl_copy = decl_repo / "look_brepbench_ocp.parity.bth.toml"
    decl_copy.write_text(orig_toml.replace(orig_sha, sd_res.dump_sha256), encoding="utf-8")
    (decl_repo / ".bth.toml").write_text((PARITY_DIR / ".bth.toml").read_text(encoding="utf-8"), encoding="utf-8")
    subprocess.run(["git", "init"], cwd=decl_repo, check=True, capture_output=True)
    subprocess.run(["git", "config", "user.email", "test@example.com"], cwd=decl_repo, check=True, capture_output=True)
    subprocess.run(["git", "config", "user.name", "Test"], cwd=decl_repo, check=True, capture_output=True)
    subprocess.run(["git", "add", "."], cwd=decl_repo, check=True, capture_output=True)
    subprocess.run(
        ["git", "-c", "commit.gpgsign=false", "commit", "-m", "test"],
        cwd=decl_repo,
        check=True,
        capture_output=True,
    )

    res = run_manifest_grading(
        decl_copy,
        parity_dir=PARITY_DIR,
        parity_store=tmp_path / "parity_store",
        catalog_dir=tmp_path / "catalog",
        module=mock,
        build_profile="release",
        brepbench_dump_dir=dump_dir,
    )
    assert res["overall"] == "pass", f"BRepBench clauses={res['clauses']}"
    assert res["report_verified"] is True
    assert res["clauses"][0]["passing"] == 11
    assert res["clauses"][0]["required"] == 11
    assert res["clauses"][0]["waived"] == len(UNIMPLEMENTED_WAIVED_STRATA)

    result_obj = json.loads(Path(res["result_path"]).read_text(encoding="utf-8"))
    verdicts = {c["axis_value"]["stratum"]: c["verdict"] for c in result_obj["cells"]}
    for s in (*BREPBENCH_IMPLEMENTED_STRATA, *BREPBENCH_POLYHEDRAL_STRATA):
        assert verdicts[s] == "pass"
    for s in UNIMPLEMENTED_WAIVED_STRATA:
        assert verdicts[s] == "waived"


def test_brepbench_parameterized_probes_and_runner(tmp_path: Path) -> None:
    import sys
    from tools.brepbench.cases import BREPBENCH_CASES, CASES_BY_ID, resolve_params
    from tools.brepbench.run import run_case

    for c in BREPBENCH_CASES:
        for pname, spec in c.param_specs.items():
            assert spec.min_val <= spec.default <= spec.max_val, f"{c.case_id}.{pname}: {spec}"

    # Arbitrary BREP_BENCH_PARAMS and BREP_BENCH_SEED must drive parameterized cases dynamically.
    p_grown_a = resolve_params(
        CASES_BY_ID["offset/blind-bored-block-grown"],
        env={"BREP_BENCH_PARAMS": json.dumps({"length": 44.0, "offset_amount": 2.75})},
    )
    assert p_grown_a["length"] == 44.0
    assert p_grown_a["offset_amount"] == 2.75

    p_grown_b = resolve_params(
        CASES_BY_ID["offset/blind-bored-block-grown"],
        env={"BREP_BENCH_PARAMS": json.dumps({"offset/blind-bored-block-grown": {"offset_amount": 3.25}})},
    )
    assert p_grown_b["offset_amount"] == 3.25

    p_seed_1 = resolve_params(CASES_BY_ID["chamfer/sector-rim-distance-angle"], env={"BREP_BENCH_SEED": "seed-alpha"})
    p_seed_2 = resolve_params(CASES_BY_ID["chamfer/sector-rim-distance-angle"], env={"BREP_BENCH_SEED": "seed-beta"})
    assert p_seed_1 != p_seed_2

    mock = _BRepBenchOfflineMock()
    saved_t123d = sys.modules.get("truck123d")
    saved_bd = sys.modules.get("build123d")
    sys.modules["truck123d"] = mock  # type: ignore[assignment]
    try:
        import door  # type: ignore[import-not-found]

        door.ENGINE = "truck"
        bd = door.install_truck_alias()
        sys.modules["build123d"] = bd
        ctx = (mock, door, bd)

        stl_ok = tmp_path / "box.stl"
        r_ok = run_case("primitives/box-centered", stl_ok, door_ctx=ctx)
        assert r_ok["status"] == "ok"
        assert r_ok["exact_available"] is True
        assert r_ok["mesh_closed"] is True
        assert r_ok["mesh_triangles"] == 12
        assert stl_ok.is_file()

        # STEP request refuses cleanly rather than inventing unsupported output.
        r_step = run_case("primitives/box-centered", stl_ok, out_step=tmp_path / "box.step", door_ctx=ctx)
        assert r_step["status"] == "refused"

        # Implemented asymmetric two-distance / distance-angle chamfer cases succeed.
        for cid in ("chamfer/sector-rim-distance-angle", "chamfer/box-two-distance"):
            r_chm = run_case(cid, tmp_path / "chm.stl", door_ctx=ctx)
            assert r_chm["status"] == "ok", f"{cid} should succeed: {r_chm}"
            assert r_chm["exact_available"] is True

        # Unimplemented NotBuilt cases refuse typed rather than silently emitting wrong geometry.
        for cid in (
            "edit/face-delete-boss",
            "offset/blind-bored-block-grown",
            "draft/taper-past-closure",
            "offset/thicken-curved-face",
        ):
            r_ref = run_case(cid, tmp_path / "ref.stl", door_ctx=ctx)
            assert r_ref["status"] == "refused", f"{cid} should refuse: {r_ref}"

        # R6 degenerate refusal cases emit typed refusals, never untyped errors.
        for cid in (
            "degenerate/fillet-over-limit-r6",
            "degenerate/shell-zero-wall-r6",
            "degenerate/empty-self-cut-r6",
        ):
            r_r6 = run_case(cid, tmp_path / "r6.stl", door_ctx=ctx)
            assert r_r6["status"] == "refused", f"{cid} expected typed R6 refusal, got {r_r6}"

        # Anti-F2: exact_available=False must refuse with RefusalFacetedFallback.
        bad_mock = _BRepBenchOfflineMock(force_exact_available=False)
        r_fac = run_case("primitives/box-centered", tmp_path / "fac.stl", door_ctx=(bad_mock, door, bd))
        assert r_fac["status"] == "refused"
        assert r_fac["refusal_class"] == "RefusalFacetedFallback"
    finally:
        if saved_t123d is not None:
            sys.modules["truck123d"] = saved_t123d
        else:
            sys.modules.pop("truck123d", None)
        if saved_bd is not None:
            sys.modules["build123d"] = saved_bd
        else:
            sys.modules.pop("build123d", None)

    # Verify committed BRepBench fixtures manifest & JSON files exist and are valid JSON.
    fix_dir = PARITY_DIR.parent / "truck123d" / "tests" / "fixtures"
    fix_man = json.loads((fix_dir / "brepbench_cases.manifest.json").read_text(encoding="utf-8"))
    assert fix_man["schema_version"] == "brepbench_fixtures.v1"
    assert len(fix_man["fixtures"]) >= 8
    for row in fix_man["fixtures"]:
        assert row["case_id"] in CASES_BY_ID
        assert (fix_dir / row["file"]).is_file()
        assert isinstance(json.loads((fix_dir / row["file"]).read_text(encoding="utf-8")), dict)
    assert len(BREPBENCH_CASES) >= 35
