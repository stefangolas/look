"""Pure-Python offline tests for benchmarks/gen_gates.py (Spec 2 v3 §6 Gates 3 & 5)."""

from __future__ import annotations

import json
from pathlib import Path
import sys
from typing import Any

import pytest

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from benchmarks import gen_gates as gg  # noqa: E402
from tools.brepbench.cases import CATALOG_612_PATH, get_case, resolve_params  # noqa: E402


def _make_full_report(
    partition: gg.CatalogPartition,
    *,
    settled_overrides: dict[str, dict[str, Any]] | None = None,
    unsettled_overrides: dict[str, dict[str, Any]] | None = None,
    omit_ids: set[str] | None = None,
) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    omit = omit_ids or set()
    for cid in sorted(partition.settled_ids):
        if cid in omit:
            continue
        entry = partition.entries_by_id[cid]
        row: dict[str, Any] = {
            "case": cid,
            "status": "ok",
            "volume": float(entry["volume_ref"]["value"]),
            "area": float(entry["area_ref"]["value"]),
            "exact_available": True,
            "grade": "Certified",
            "mesh_closed": True,
            "mesh_volume_rel_err": 1.0e-4,
        }
        if settled_overrides and cid in settled_overrides:
            row.update(settled_overrides[cid])
        rows.append(row)
    for cid in sorted(partition.unsettled_ids):
        if cid in omit:
            continue
        row = {
            "case": cid,
            "status": "refused",
            "refusal_class": "RefusalUnsupported",
            "reason": "unsettled",
        }
        if unsettled_overrides and cid in unsettled_overrides:
            row.update(unsettled_overrides[cid])
        rows.append(row)
    return rows


def test_gate3_discovers_parameterized_and_future_cases(tmp_path: Path) -> None:
    found = gg.discover_parameterized_cases()
    assert found == [
        "chamfer/sector-rim-distance-angle",
        "offset/blind-bored-block-grown",
    ]

    catalog_data = json.loads(CATALOG_612_PATH.read_text(encoding="utf-8"))
    catalog_data["cases"].append(
        {
            "case_id": "boolean/future-param-case",
            "category": "boolean",
            "parameterized": True,
            "param_order": ["w"],
            "param_specs": {"w": {"default": 10.0, "min_at_default": 2.0, "max_at_default": 20.0}},
            "settled": True,
        }
    )
    cat_copy = tmp_path / "catalog.json"
    cat_copy.write_text(json.dumps(catalog_data), encoding="utf-8")
    assert "boolean/future-param-case" in gg.discover_parameterized_cases(catalog_path=cat_copy)


def test_gate3_fresh_seed_probes_pass_and_catch_failures(tmp_path: Path) -> None:
    seen_seeds: list[tuple[str, str]] = []

    def _ok_runner(
        case_id: str, ext: Path | None, env: dict[str, str], _timeout: float
    ) -> dict[str, Any]:
        seed_str = env["BREP_BENCH_SEED"]
        seen_seeds.append((case_id, seed_str))
        case = get_case(case_id, prefer_legacy=False)
        params = resolve_params(case, env={"BREP_BENCH_SEED": seed_str})
        scale = 1.0 if ext is None or "b" not in ext.name else 1.0 + 1.0e-9
        return {
            "status": "ok",
            "case": case_id,
            "params": params,
            "volume": 1234.5 * scale,
            "area": 678.9,
            "exact_available": True,
            "grade": "snapped" if ext and "b" in ext.name else "Certified",
            "mesh_closed": True,
            "mesh_volume_rel_err": 1.0e-4,
            "elapsed_s": 0.1,
        }

    ext_a = tmp_path / "a.so"
    ext_b = tmp_path / "b.so"
    ext_a.write_bytes(b"a")
    ext_b.write_bytes(b"b")

    res_ok = gg.run_gate3_parameterized_probes(
        seeds=(11, 22, 33),
        ext_path=ext_a,
        probe_runner=_ok_runner,
    )
    assert res_ok["gate3_passed"] is True
    assert res_ok["total_probes"] == 6
    assert res_ok["passed_probes"] == 6
    assert res_ok["failed_probes"] == 0
    assert all(p["differs_from_default"] for p in res_ok["probes"])
    assert len(seen_seeds) == 6

    # A/B comparison catches grade downgrade (Certified -> Snapped)
    res_ab_bad = gg.run_gate3_parameterized_probes(
        seeds=(11, 22),
        ext_path=ext_a,
        ext_path_b=ext_b,
        probe_runner=_ok_runner,
    )
    assert res_ab_bad["gate3_passed"] is False
    assert res_ab_bad["ab_mismatches"] == 4

    # Hardcoding public defaults instead of reading BREP_BENCH_SEED must fail
    def _hardcoded_default_runner(
        case_id: str, _ext: Path | None, _env: dict[str, str], _timeout: float
    ) -> dict[str, Any]:
        case = get_case(case_id, prefer_legacy=False)
        defaults = {k: float(s.default) for k, s in case.param_specs.items()}
        return {
            "status": "ok",
            "case": case_id,
            "params": defaults,
            "volume": 100.0,
            "area": 100.0,
            "exact_available": True,
            "grade": "Certified",
            "mesh_closed": True,
            "mesh_volume_rel_err": 0.0,
        }

    res_hardcoded = gg.run_gate3_parameterized_probes(
        seeds=(11, 22),
        probe_runner=_hardcoded_default_runner,
    )
    assert res_hardcoded["gate3_passed"] is False
    assert res_hardcoded["failed_probes"] == 4
    assert all("mismatch" in p["failures"][0] for p in res_hardcoded["probes"])


def test_gate3_subprocess_runner(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    fake_repo = tmp_path / "fake_repo"
    fake_run = fake_repo / "tools" / "brepbench" / "run.py"
    fake_run.parent.mkdir(parents=True)
    fake_run.write_text(
        "import json, sys\n"
        f"sys.path.insert(0, {str(REPO_ROOT)!r})\n"
        "from tools.brepbench.cases import get_case, resolve_params\n"
        "cid = sys.argv[2]\n"
        "params = resolve_params(get_case(cid, prefer_legacy=False))\n"
        "print(json.dumps({'status':'ok','case':cid,'params':params,'volume':500.0,'area':300.0,"
        "'exact_available':True,'grade':'Certified','mesh_closed':True,'mesh_volume_rel_err':0.0}))\n",
        encoding="utf-8",
    )
    monkeypatch.setattr(gg, "REPO_ROOT", fake_repo)
    res = gg.run_gate3_parameterized_probes(seeds=(77, 88))
    assert res["gate3_passed"] is True
    assert res["total_probes"] == 4


def test_gate5_catalog_partition_exact_595_vs_17() -> None:
    part = gg.load_catalog_partition()
    assert len(part.entries_by_id) == 612
    assert len(part.settled_ids) == 595
    assert len(part.unsettled_ids) == 17
    assert part.unsettled_by_category == {"fillet": 1, "offset": 1, "swept": 15}
    assert part.errors == ()
    assert set(part.settled_ids).isdisjoint(set(part.unsettled_ids))


def test_gate5_settled_vs_unsettled_anti_masking_and_tolerances(tmp_path: Path) -> None:
    part = gg.load_catalog_partition()

    # 1. All 595 settled pass (benchy at 1e-5 <= 2e-5), 17 unsettled refused -> PASS
    benchy_v = float(part.entries_by_id["integration/benchy"]["volume_ref"]["value"])
    ok_rows = _make_full_report(
        part,
        settled_overrides={"integration/benchy": {"volume": benchy_v * (1.0 + 1.0e-5)}},
    )
    ok_path = tmp_path / "ok.json"
    ok_path.write_text(json.dumps({"results": ok_rows}), encoding="utf-8")

    rep_ok = gg.verify_gate5_parity_partition(ok_path, require_all_settled_ok=True)
    assert rep_ok["gate5_passed"] is True
    assert rep_ok["expect_cells_ok"] is True
    assert rep_ok["settled"]["ok"] == 595
    assert rep_ok["settled"]["within_tol"] == 595
    assert rep_ok["settled"]["wrong_va"] == 0
    assert rep_ok["unsettled"]["ok"] == 0
    assert rep_ok["unsettled"]["refused"] == 17

    # 2. 17 unsettled turn "ok" while 1 settled fails V/A (2e-6 > 1e-6):
    # unsettled ok MUST NOT mask the settled failure or inflate settled.ok!
    box_v = float(part.entries_by_id["primitives/box"]["volume_ref"]["value"])
    masked_rows = _make_full_report(
        part,
        settled_overrides={"primitives/box": {"volume": box_v * (1.0 + 2.0e-6)}},
        unsettled_overrides={
            cid: {
                "status": "ok",
                "volume": 10.0,
                "area": 30.0,
                "exact_available": True,
                "grade": "Certified",
                "mesh_closed": True,
                "mesh_volume_rel_err": 0.0,
            }
            for cid in part.unsettled_ids
        },
    )
    masked_path = tmp_path / "masked.json"
    masked_path.write_text(json.dumps({"results": masked_rows}), encoding="utf-8")

    rep_masked = gg.verify_gate5_parity_partition(masked_path, require_all_settled_ok=True)
    assert rep_masked["gate5_passed"] is False
    assert rep_masked["settled"]["ok"] == 595
    assert rep_masked["settled"]["within_tol"] == 594
    assert rep_masked["settled"]["wrong_va"] == 1
    assert rep_masked["settled_failures"][0]["case_id"] == "primitives/box"
    assert rep_masked["unsettled"]["ok"] == 17

    # 3. Baseline comparison catches ok_to_refused and grade_downgrades in settled partition
    reg_rows = _make_full_report(
        part,
        settled_overrides={
            "primitives/box": {"status": "refused", "refusal_class": "RefusalNotBuilt"},
            "primitives/cylinder": {"grade": "Snapped"},
        },
    )
    reg_path = tmp_path / "reg.json"
    reg_path.write_text(json.dumps({"results": reg_rows}), encoding="utf-8")
    rep_reg = gg.verify_gate5_parity_partition(
        reg_path, baseline_report=ok_path, require_all_settled_ok=True
    )
    assert rep_reg["gate5_passed"] is False
    assert [x["case_id"] for x in rep_reg["baseline_diff"]["settled_ok_to_refused"]] == [
        "primitives/box"
    ]
    assert [x["case_id"] for x in rep_reg["baseline_diff"]["settled_grade_downgrades"]] == [
        "primitives/cylinder"
    ]

    # 4. Missing case fails expect_cells_ok; unexpected case fails expect_cells_ok
    incomplete_rows = _make_full_report(part, omit_ids={"primitives/box"})
    incomplete_path = tmp_path / "incomplete.json"
    incomplete_path.write_text(json.dumps(incomplete_rows), encoding="utf-8")
    rep_inc = gg.verify_gate5_parity_partition(incomplete_path, require_all_settled_ok=True)
    assert rep_inc["gate5_passed"] is False
    assert rep_inc["expect_cells_ok"] is False
    assert rep_inc["settled"]["missing"] == 1

    extra_rows = _make_full_report(part) + [{"case": "bogus/unknown-case", "status": "ok"}]
    extra_path = tmp_path / "extra.json"
    extra_path.write_text(json.dumps(extra_rows), encoding="utf-8")
    rep_extra = gg.verify_gate5_parity_partition(extra_path, require_all_settled_ok=True)
    assert rep_extra["gate5_passed"] is False
    assert rep_extra["unknown_cases"] == ["bogus/unknown-case"]


def test_gate5_samples_jsonl_and_cli_exit_codes(tmp_path: Path) -> None:
    part = gg.load_catalog_partition()
    samples_path = tmp_path / "samples.jsonl"
    lines = [
        json.dumps(
            {
                "arm": "B",
                "warmup": True,
                "case_id": "primitives/box",
                "status": "ok",
                "volume": 999999.0,
                "area": 999999.0,
                "exact_available": False,
                "mesh_closed": False,
            }
        )
    ]
    for row in _make_full_report(part):
        lines.append(json.dumps({"arm": "B", "warmup": False, **row}))
    samples_path.write_text("\n".join(lines) + "\n", encoding="utf-8")

    out_json = tmp_path / "gate5_out.json"
    rc = gg.main(
        [
            "gate5",
            "--report",
            str(samples_path),
            "--arm",
            "B",
            "--require-all-settled-ok",
            "--out",
            str(out_json),
        ]
    )
    assert rc == 0
    saved = json.loads(out_json.read_text(encoding="utf-8"))
    assert saved["gate5_passed"] is True
    assert saved["settled"]["ok"] == 595

    # Missing file returns exit code 2
    rc_err = gg.main(["gate5", "--report", str(tmp_path / "does_not_exist.json")])
    assert rc_err == 2
