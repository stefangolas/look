"""Offline unit tests for benchmarks/amdahl_rank.py."""

from __future__ import annotations

import json
from pathlib import Path
import sys

import pytest

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from benchmarks import amdahl_rank as ar  # noqa: E402
from benchmarks import brepbench_ab as ab  # noqa: E402


def _clean_prov() -> ab.ProvenanceInfo:
    return ab.ProvenanceInfo(
        git_sha="73173529babc35bd1533697b69f5b34b87ef5873",
        git_dirty=False,
        rustc_version="rustc 1.85.0",
        rustflags="",
        cargo_lock_sha256="a" * 64,
        pyo3_python="/usr/bin/python3.12",
        catalog_sha256="b" * 64,
        hw_fingerprint="hw-fp-test",
        rayon_num_threads=1,
    )


def test_convert_run_batch_to_bth_jsonl_and_summarize_roundtrip(tmp_path: Path) -> None:
    ref_v, ref_a = ab.catalog_reference_va("primitives/box")
    assert ref_v is not None and ref_a is not None
    batch_payload = {
        "total": 2,
        "by_stratum": {"brepbench_primitives": {"total": 2, "ok": 1, "refused": 1, "error": 0}},
        "results": [
            {
                "status": "ok",
                "case": "primitives/box",
                "stratum": "brepbench_primitives",
                "volume": ref_v,
                "area": ref_a,
                "exact_available": True,
                "grade": "certified",
                "mesh_closed": True,
                "mesh_volume_rel_err": 1.0e-5,
                "elapsed_s": 0.25,
                "cpu_user_ms": 210.0,
                "cpu_sys_ms": 15.0,
                "peak_rss_bytes": 32 * 1024 * 1024,
                "stages_ms": {"R2.contact": 100.0, "R6.assemble": 50.0},
            },
            {
                "status": "refused",
                "case": "degenerate/fillet-over-limit-r6",
                "stratum": "brepbench_degenerate_r6_refusal",
                "refusal_class": "RefusalNotBuilt",
                "elapsed_s": 0.05,
                "cpu_user_ms": 40.0,
                "cpu_sys_ms": 5.0,
                "peak_rss_bytes": 16 * 1024 * 1024,
            },
        ],
    }
    batch_file = tmp_path / "batch.json"
    batch_file.write_text(json.dumps(batch_payload), encoding="utf-8")
    out_jsonl = tmp_path / "samples.jsonl"

    samples = ar.convert_file_to_bth_jsonl(
        batch_file,
        out_jsonl,
        arm="A",
        tier="2",
        run_tag="test-conv",
        provenance=_clean_prov(),
        loadavg_1m=0.1,
        free_mem_gb=64.0,
    )
    assert len(samples) == 2
    lines = out_jsonl.read_text(encoding="utf-8").splitlines()
    assert len(lines) == 2
    row0 = json.loads(lines[0])
    assert row0["schema"] == ab.SCHEMA_VERSION
    assert row0["case_id"] == "primitives/box"
    assert row0["grade"] == "Certified"
    assert row0["wall_ms"] == pytest.approx(250.0)
    assert row0["peak_rss_bytes"] == 32 * 1024 * 1024
    assert row0["stages_ms"] == {"R2.contact": 100.0, "R6.assemble": 50.0}
    assert row0["stage_timing"] is True
    assert row0["norm_rel_va"] == pytest.approx(0.0)

    row1 = json.loads(lines[1])
    assert row1["status"] == "refused"
    assert row1["mesh_closed"] is False
    assert row1["grade"] is None

    # Converted file must be consumable by brepbench_ab.summarize_only_ab.
    summary_res, loaded = ab.summarize_only_ab(
        out_jsonl,
        out_dir=tmp_path / "summarized",
        allow_tmp_out=True,
    )
    assert len(loaded) == 2
    assert summary_res["wrong_va_count"] == 0
    assert summary_res["max_norm_rel_va"] == pytest.approx(0.0)


def test_rank_amdahl_ceilings_excludes_warmup_uses_median_pairs_and_ranks_stages(tmp_path: Path) -> None:
    samples = [
        # Warmup row must be excluded by default.
        {
            "schema": ab.SCHEMA_VERSION,
            "arm": "A",
            "pair_idx": -1,
            "warmup": True,
            "case_id": "swept/huge",
            "stratum": "swept",
            "status": "ok",
            "grade": "Certified",
            "wall_ms": 99999.0,
            "peak_rss_bytes": 999_000_000,
            "stages_ms": {"R1.solid_sweep": 99999.0},
        },
        # Case 1 has 3 pairs -> median wall=200ms, R4=150ms, R2=30ms
        *[
            {
                "schema": ab.SCHEMA_VERSION,
                "arm": "A",
                "pair_idx": idx,
                "warmup": False,
                "case_id": "cnc/five-axis-dome",
                "stratum": "cnc",
                "status": "ok",
                "grade": "Certified",
                "wall_ms": w,
                "peak_rss_bytes": 100_000_000 + idx * 10,
                "stages_ms": {"R4.nclassify": r4, "R2.contact": r2},
            }
            for idx, (w, r4, r2) in enumerate([(190.0, 140.0, 25.0), (200.0, 150.0, 30.0), (500.0, 450.0, 40.0)])
        ],
        # Case 2 has 1 pair -> wall=50ms, R2=20ms, R7=10ms
        {
            "schema": ab.SCHEMA_VERSION,
            "arm": "A",
            "pair_idx": 0,
            "warmup": False,
            "case_id": "primitives/box",
            "stratum": "primitives",
            "status": "ok",
            "grade": "Snapped",
            "wall_ms": 50.0,
            "peak_rss_bytes": 40_000_000,
            "stages_ms": {"R2.contact": 20.0, "R7.result_table_va": 10.0},
        },
        # Arm B rows must not be double-counted when arm=None defaults to baseline "A".
        {
            "schema": ab.SCHEMA_VERSION,
            "arm": "B",
            "pair_idx": 0,
            "warmup": False,
            "case_id": "cnc/five-axis-dome",
            "stratum": "cnc",
            "status": "ok",
            "grade": "Certified",
            "wall_ms": 80.0,
            "peak_rss_bytes": 50_000_000,
            "stages_ms": {"R4.nclassify": 40.0},
        },
    ]

    report = ar.rank_amdahl_ceilings(samples, top_n=5)
    assert report["arm"] == "A"
    assert report["total_cases"] == 2
    assert report["stage_timing_cases"] == 2
    assert report["total_wall_ms"] == pytest.approx(250.0)
    assert report["max_peak_rss_bytes"] == 100_000_020
    assert report["grade_counts"] == {"Certified": 1, "Snapped": 1, "FloatDecided": 0, "ungraded": 0}

    # R4.nclassify = 150 / 250 = 0.60 -> ceiling = 1 / 0.40 = 2.50x
    # R2.contact   = (30 + 20) / 250 = 0.20 -> ceiling = 1 / 0.80 = 1.25x
    # R7.result_table_va = 10 / 250 = 0.04 -> ceiling = 1 / 0.96 = 1.0417x
    stages = report["stages"]
    assert [s["stage"] for s in stages] == ["R4.nclassify", "R2.contact", "R7.result_table_va"]
    assert stages[0]["wall_fraction"] == pytest.approx(0.6)
    assert stages[0]["amdahl_ceiling_speedup"] == pytest.approx(2.5)
    assert stages[0]["speedup_at_2x"] == pytest.approx(1.0 / (0.4 + 0.3), rel=1e-4)
    assert stages[1]["total_ms"] == pytest.approx(50.0)
    assert stages[1]["amdahl_ceiling_speedup"] == pytest.approx(1.25)
    assert stages[1]["top_cases"][0]["case_id"] == "cnc/five-axis-dome"

    assert report["top_cases"][0]["case_id"] == "cnc/five-axis-dome"
    assert report["top_cases"][0]["dominant_stage"] == "R4.nclassify"
    assert report["top_cases"][1]["cum_wall_fraction"] == pytest.approx(1.0)

    # CLI test: rank directly from samples.jsonl and emit JSON output file.
    jsonl_path = tmp_path / "in.jsonl"
    jsonl_path.write_text("".join(json.dumps(r) + "\n" for r in samples), encoding="utf-8")
    out_json = tmp_path / "rank.json"
    rc = ar.main(["rank", str(jsonl_path), "--arm", "B", "--json", "-o", str(out_json)])
    assert rc == 0
    cli_rep = json.loads(out_json.read_text(encoding="utf-8"))
    assert cli_rep["arm"] == "B"
    assert cli_rep["total_wall_ms"] == pytest.approx(80.0)
    assert cli_rep["stages"][0]["stage"] == "R4.nclassify"
    assert cli_rep["stages"][0]["amdahl_ceiling_speedup"] == pytest.approx(2.0)

    text_out = ar.format_amdahl_report(report)
    assert "R4.nclassify" in text_out
    assert "2.50x" in text_out
