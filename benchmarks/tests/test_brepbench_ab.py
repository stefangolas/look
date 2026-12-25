"""Pure-Python offline tests for benchmarks/brepbench_ab.py and brepbench_ab.bth.toml."""

from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys
import tomllib
from typing import Any

import pytest

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from benchmarks import brepbench_ab as ab  # noqa: E402
from tools.brepbench.cases import CATALOG_612  # noqa: E402

SIDECAR_PATH = REPO_ROOT / "benchmarks" / "brepbench_ab.bth.toml"
PROJECT_BTH_PATH = REPO_ROOT / ".bth.toml"


@pytest.fixture(autouse=True)
def _pin_host_metrics(monkeypatch: pytest.MonkeyPatch) -> None:
    """Keep host loadavg/free_mem deterministic across unit tests unless overridden."""
    monkeypatch.setattr(ab, "sample_host_metrics", lambda: (0.25, 32.0))


def _clean_prov(*, git_dirty: bool = False, hw_fingerprint: str = "hw-fp-test") -> ab.ProvenanceInfo:
    return ab.ProvenanceInfo(
        git_sha="1505a9770bb32db87eb036dacc401c9c0b523e55",
        git_dirty=git_dirty,
        rustc_version="rustc 1.85.0",
        rustflags="",
        cargo_lock_sha256="a" * 64,
        pyo3_python="/usr/bin/python3.12",
        catalog_sha256="b" * 64,
        hw_fingerprint=hw_fingerprint,
        rayon_num_threads=1,
    )


def _eval_sidecar_outcome(sidecar_data: dict[str, Any], result: dict[str, Any]) -> str:
    """Evaluate [outcomes.*] SQL conditions against result using stdlib sqlite3."""
    cols = sorted(sidecar_data["result_schema"].keys())
    placeholders = ", ".join(f":{c} AS {c}" for c in cols)
    conn = sqlite3.connect(":memory:")
    try:
        for label, spec in sidecar_data["outcomes"].items():
            cond = spec["condition"]
            row = conn.execute(
                f"SELECT 1 FROM (SELECT {placeholders}) WHERE {cond}",
                result,
            ).fetchone()
            if row is not None:
                return label
    finally:
        conn.close()
    return "unknown"


def _make_mock_runner(
    *,
    wall_ms_a: float = 100.0,
    wall_ms_b: float = 100.0,
    grade_a: str = "Certified",
    grade_b: str = "Certified",
    exact_a: bool = True,
    exact_b: bool = True,
    mesh_closed_a: bool = True,
    mesh_closed_b: bool = True,
    rel_err_by_case_arm: dict[tuple[str, str], float] | None = None,
    warmup_poison: bool = False,
    call_log: list[tuple[str, str, dict[str, str]]] | None = None,
) -> ab.CaseRunnerFn:
    def _runner(
        case_id: str,
        arm: str,
        _so_path: Path | None,
        child_env: dict[str, str],
        _timeout_s: float,
    ) -> dict[str, Any]:
        if call_log is not None:
            call_log.append((case_id, arm, dict(child_env)))
        ref_v, ref_a = ab.catalog_reference_va(case_id)
        if ref_v is None or ref_a is None:
            ref_v, ref_a = 1000.0, 600.0
        extra_rel = (rel_err_by_case_arm or {}).get((case_id, arm), 0.0)
        vol = ref_v * (1.0 + extra_rel)
        area = ref_a
        wall_ms = wall_ms_a if arm == "A" else wall_ms_b
        grade = grade_a if arm == "A" else grade_b
        exact = exact_a if arm == "A" else exact_b
        mesh_closed = mesh_closed_a if arm == "A" else mesh_closed_b
        if warmup_poison:
            # First call per arm per case is warmup; caller checks warmup separately.
            pass
        return {
            "status": "ok",
            "case": case_id,
            "stratum": ab.case_stratum(case_id),
            "volume": vol,
            "area": area,
            "exact_available": exact,
            "grade": grade,
            "mesh_closed": mesh_closed,
            "mesh_volume_rel_err": 1.0e-4,
            "elapsed_s": wall_ms / 1000.0,
            "wall_ms": wall_ms,
            "cpu_user_ms": wall_ms * 0.9,
            "cpu_sys_ms": wall_ms * 0.05,
            "peak_rss_bytes": 64 * 1024 * 1024,
            "stages_ms": {"R2.contact": wall_ms * 0.2} if child_env.get("LOOK_STAGE_TIMING") == "1" else {},
        }

    return _runner


def test_bth_toml_obligations_exact() -> None:
    data = tomllib.loads(PROJECT_BTH_PATH.read_text(encoding="utf-8"))
    assert data["obligations"] == {
        "outcome_failed": True,
        "adversarial_check_fired": True,
        "near_bound": True,
        "enforce": True,
    }


def test_tier0_five_positive_controls_trip(tmp_path: Path) -> None:
    sidecar = tomllib.loads(SIDECAR_PATH.read_text(encoding="utf-8"))
    cases = ["primitives/box", "boolean/boxes-common"]

    # 1. slowdown_25pct: CI strictly below 1.0 and outcome is not pass/pass_pr
    res_slow, _ = ab.run_ab(
        tier="0",
        cases=cases,
        out_dir=tmp_path / "slow",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        gen_gates_passed=True,
        fault_inject="slowdown_25pct",
        case_runner=_make_mock_runner(wall_ms_a=100.0, wall_ms_b=100.0),
        n_boot=1000,
    )
    assert res_slow["geomean_speedup"] == pytest.approx(0.8, rel=1e-9)
    assert res_slow["geomean_ci_lo"] < 1.0
    assert res_slow["geomean_ci_hi"] < 1.0
    assert res_slow["wilcoxon_applicable"] is True
    assert res_slow["wilcoxon_p"] < 0.05
    assert _eval_sidecar_outcome(sidecar, res_slow) == "no_speedup"

    # 2..5. wrong_va, grade_downgrade, mesh_bad, ok_to_refused all trip invalid_correctness_or_regime
    expected_counters = {
        "wrong_va": ("wrong_va_count", lambda r: r["max_norm_rel_va"] > 1.0),
        "grade_downgrade": ("grade_downgrades", lambda _r: True),
        "mesh_bad": ("mesh_bad_count", lambda _r: True),
        "ok_to_refused": ("ok_to_refused_count", lambda _r: True),
    }
    for fault, (counter_key, extra_check) in expected_counters.items():
        res, _ = ab.run_ab(
            tier="0",
            cases=cases,
            out_dir=tmp_path / fault,
            allow_tmp_out=True,
            provenance=_clean_prov(),
            gen_gates_passed=True,
            fault_inject=fault,
            case_runner=_make_mock_runner(wall_ms_a=120.0, wall_ms_b=80.0),
            n_boot=1000,
        )
        assert res[counter_key] > 0, fault
        assert extra_check(res), fault
        assert _eval_sidecar_outcome(sidecar, res) == "invalid_correctness_or_regime", fault


def test_exact_available_false_and_unknown_grade_fail_safe(tmp_path: Path) -> None:
    sidecar = tomllib.loads(SIDECAR_PATH.read_text(encoding="utf-8"))
    res_no_exact, _ = ab.run_ab(
        tier="0",
        cases=["primitives/box"],
        pairs=2,
        out_dir=tmp_path / "no_exact",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        gen_gates_passed=True,
        case_runner=_make_mock_runner(exact_b=False),
        n_boot=500,
    )
    assert res_no_exact["wrong_va_count"] == 2
    assert _eval_sidecar_outcome(sidecar, res_no_exact) == "invalid_correctness_or_regime"

    res_unknown_grade, _ = ab.run_ab(
        tier="0",
        cases=["primitives/box"],
        pairs=2,
        out_dir=tmp_path / "unknown_grade",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        gen_gates_passed=True,
        case_runner=_make_mock_runner(grade_b="MysteryGrade"),
        n_boot=500,
    )
    assert res_unknown_grade["grade_downgrades"] == 2
    assert _eval_sidecar_outcome(sidecar, res_unknown_grade) == "invalid_correctness_or_regime"


def test_tier0_two_negative_controls_pass(tmp_path: Path) -> None:
    sidecar = tomllib.loads(SIDECAR_PATH.read_text(encoding="utf-8"))
    # Alternate slight noise symmetric around 100ms for A and B
    seq = {"A": 0, "B": 0}

    def _noop_runner(case_id: str, arm: str, _so: Path | None, _env: dict[str, str], _t: float) -> dict[str, Any]:
        idx = seq[arm]
        seq[arm] += 1
        delta = 1.0 if (idx % 2 == 0) else -1.0
        if arm == "B":
            delta = -delta
        ref_v, ref_a = ab.catalog_reference_va(case_id)
        return {
            "status": "ok",
            "case": case_id,
            "stratum": ab.case_stratum(case_id),
            "volume": ref_v,
            "area": ref_a,
            "exact_available": True,
            "grade": "Certified",
            "mesh_closed": True,
            "mesh_volume_rel_err": 1.0e-5,
            "wall_ms": 100.0 + delta,
            "cpu_user_ms": 95.0,
            "cpu_sys_ms": 2.0,
            "peak_rss_bytes": 1024,
        }

    res, rows = ab.run_ab(
        tier="0",
        cases=["primitives/box", "boolean/boxes-common"],
        out_dir=tmp_path / "noop",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        gen_gates_passed=True,
        case_runner=_noop_runner,
        n_boot=1000,
    )
    assert res["geomean_ci_lo"] <= 1.0 <= res["geomean_ci_hi"]
    assert res["wrong_va_count"] == 0
    assert res["mesh_bad_count"] == 0
    assert res["grade_downgrades"] == 0
    assert res["ok_to_refused_count"] == 0
    assert res["max_norm_rel_va"] <= 1.0
    assert _eval_sidecar_outcome(sidecar, res) == "no_speedup"

    # Negative control (g): identical-tree status conservation check
    rows_a = [r for r in rows if r["arm"] == "A"]
    rows_b = [r for r in rows if r["arm"] == "B"]
    conserved, ok_to_ref, counts = ab.check_status_conservation(rows_a, rows_b)
    assert conserved is True
    assert ok_to_ref == 0
    assert counts["a_ok"] == counts["b_ok"] == 14


def test_warmup_rows_written_and_strictly_excluded(tmp_path: Path) -> None:
    calls_per_arm: dict[str, int] = {"A": 0, "B": 0}

    def _poison_warmup_runner(
        case_id: str, arm: str, _so: Path | None, _env: dict[str, str], _t: float
    ) -> dict[str, Any]:
        n = calls_per_arm[arm]
        calls_per_arm[arm] = n + 1
        ref_v, ref_a = ab.catalog_reference_va(case_id)
        if n == 0:
            # Poison warmup with huge wall_ms, wrong V/A, bad mesh, downgraded grade, refused on B
            return {
                "status": "ok" if arm == "A" else "refused",
                "case": case_id,
                "stratum": ab.case_stratum(case_id),
                "volume": ref_v * 5.0,
                "area": ref_a * 5.0,
                "exact_available": False,
                "grade": "FloatDecided",
                "mesh_closed": False,
                "mesh_volume_rel_err": 0.9,
                "wall_ms": 9.9e8 if arm == "A" else 1.0,
            }
        return {
            "status": "ok",
            "case": case_id,
            "stratum": ab.case_stratum(case_id),
            "volume": ref_v,
            "area": ref_a,
            "exact_available": True,
            "grade": "Certified",
            "mesh_closed": True,
            "mesh_volume_rel_err": 1.0e-5,
            "wall_ms": 200.0 if arm == "A" else 100.0,
        }

    res, rows = ab.run_ab(
        tier="1a",
        cases=["primitives/box"],
        pairs=6,
        out_dir=tmp_path / "warmup",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        gen_gates_passed=True,
        case_runner=_poison_warmup_runner,
        n_boot=500,
    )
    warmup_rows = [r for r in rows if r["warmup"] is True]
    measured_rows = [r for r in rows if r["warmup"] is False]
    assert len(warmup_rows) == 2
    assert len(measured_rows) == 12
    assert res["ab_samples_n"] == 6
    assert res["wrong_va_count"] == 0
    assert res["mesh_bad_count"] == 0
    assert res["grade_downgrades"] == 0
    assert res["ok_to_refused_count"] == 0
    assert res["max_wall_ms_a"] == pytest.approx(200.0)
    assert res["max_wall_ms_b"] == pytest.approx(100.0)
    assert res["geomean_speedup"] == pytest.approx(2.0, rel=1e-9)
    assert res["wilcoxon_applicable"] is True
    assert res["wilcoxon_p"] == pytest.approx(2.0 / 64.0, rel=1e-9)


def test_alternating_interleave_order(tmp_path: Path) -> None:
    call_log: list[tuple[str, str, dict[str, str]]] = []
    ab.run_ab(
        tier="0",
        cases=["primitives/box"],
        pairs=4,
        interleave=True,
        out_dir=tmp_path / "interleave",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        case_runner=_make_mock_runner(call_log=call_log),
        n_boot=200,
    )
    # First 2 calls are warmup (A, B), then pairs 0..3: (A,B), (B,A), (A,B), (B,A)
    arms_seq = [arm for _cid, arm, _env in call_log]
    assert arms_seq == ["A", "B", "A", "B", "B", "A", "A", "B", "B", "A"]

    jsonl_lines = [
        json.loads(line)
        for line in (tmp_path / "interleave" / "samples.jsonl").read_text(encoding="utf-8").splitlines()
    ]
    assert [(r["warmup"], r["pair_idx"], r["arm"]) for r in jsonl_lines] == [
        (True, -1, "A"),
        (True, -1, "B"),
        (False, 0, "A"),
        (False, 0, "B"),
        (False, 1, "B"),
        (False, 1, "A"),
        (False, 2, "A"),
        (False, 2, "B"),
        (False, 3, "B"),
        (False, 3, "A"),
    ]


def test_wilcoxon_n3_vs_n6_exact() -> None:
    prov = _clean_prov()
    # N=3 (Tier 1b) -> wilcoxon_applicable=False, wilcoxon_p=-1.0
    samples_n3 = []
    for i in range(3):
        for arm, w in (("A", 200.0), ("B", 100.0)):
            samples_n3.append(
                {
                    "arm": arm,
                    "pair_idx": i,
                    "warmup": False,
                    "case_id": "cnc/five-axis-dome",
                    "status": "ok",
                    "exact_available": True,
                    "grade": "Certified",
                    "mesh_closed": True,
                    "mesh_rel_v": 0.0,
                    "norm_rel_va": 0.0,
                    "wall_ms": w,
                    "free_mem_gb": 32.0,
                    "hw_fingerprint": prov.hw_fingerprint,
                    "cargo_profile": "release",
                    "run_mode": "uncontended",
                    "jobs": 1,
                    "subprocess_per_case": True,
                    "realize_cache": True,
                    "stage_timing": False,
                    "rustc_version": prov.rustc_version,
                    "rustflags": prov.rustflags,
                    "cargo_lock_sha256": prov.cargo_lock_sha256,
                    "pyo3_python": prov.pyo3_python,
                    "catalog_sha256": prov.catalog_sha256,
                }
            )
    res_n3 = ab.summarize_samples(
        samples_n3,
        tier="1b",
        run_mode="uncontended",
        jobs=1,
        subprocess_per_case=True,
        cargo_profile="release",
        realize_cache=True,
        stage_timing=False,
        binary_sha256_a="0" * 64,
        binary_sha256_b="1" * 64,
        samples_jsonl_path="outputs/bench/test/samples.jsonl",
        prov=prov,
        gen_gates_passed=True,
        n_boot=200,
    )
    assert res_n3["ab_samples_n"] == 3
    assert res_n3["wilcoxon_applicable"] is False
    assert res_n3["wilcoxon_p"] == -1.0

    # N=6 (Tier 1a) -> exact two-sided Wilcoxon p = 2 / 64 = 0.03125
    assert ab.exact_wilcoxon_signed_rank_two_sided([0.5] * 6) == pytest.approx(2.0 / 64.0, rel=1e-12)
    assert ab.exact_wilcoxon_signed_rank_two_sided([0.5] * 7) == pytest.approx(2.0 / 128.0, rel=1e-12)


def test_benchy_tolerance_and_breakdown_summary_columns(tmp_path: Path) -> None:
    # 5e-6 rel error: within benchy's 2e-5 (norm=0.25 <= 1.0), over normal 1e-6 (norm=5.0 > 1.0)
    assert ab.case_tolerance("integration/benchy") == 2.0e-5
    assert ab.case_tolerance("boolean/boxes-common") == 1.0e-6

    cases = ["integration/benchy", "primitives/box", "boolean/boxes-common"]
    errs = {
        ("integration/benchy", "B"): 5.0e-6,     # norm = 0.25
        ("primitives/box", "B"): 4.0e-7,         # norm = 0.40
        ("boolean/boxes-common", "B"): 2.0e-6,   # norm = 2.00 (> 1.0)
    }
    res, _ = ab.run_ab(
        tier="0",
        cases=cases,
        pairs=2,
        out_dir=tmp_path / "breakdown",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        gen_gates_passed=True,
        case_runner=_make_mock_runner(rel_err_by_case_arm=errs),
        n_boot=200,
    )
    assert res["max_norm_rel_va"] == pytest.approx(2.0, rel=1e-6)
    assert res["max_norm_rel_va__worst_unit"] == "boolean/boxes-common"
    assert res["max_norm_rel_va__second"] == pytest.approx(0.4, rel=1e-6)
    assert res["max_norm_rel_va__median"] == pytest.approx(0.4, rel=1e-6)
    assert res["max_norm_rel_va__n_units"] == 3
    assert res["max_norm_rel_va__n_over"] == 1
    # Only boolean/boxes-common exceeded tolerance (2 pairs), benchy (5e-6 < 2e-5) did not!
    assert res["wrong_va_count"] == 2


def test_estimand_match_flips_false_on_mismatches(tmp_path: Path) -> None:
    # 1. Profile mismatch via target/quick vs target/release paths
    quick_dir = tmp_path / "target" / "quick"
    rel_dir = tmp_path / "target" / "release"
    quick_dir.mkdir(parents=True)
    rel_dir.mkdir(parents=True)
    so_rel = rel_dir / "truck123d.so"
    so_quick = quick_dir / "truck123d.so"
    so_rel.write_bytes(b"rel")
    so_quick.write_bytes(b"quick")

    res_prof, _ = ab.run_ab(
        tier="0",
        cases=["primitives/box"],
        pairs=2,
        so_a=so_rel,
        so_b=so_quick,
        out_dir=tmp_path / "prof_mismatch",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        case_runner=_make_mock_runner(),
        n_boot=200,
    )
    assert res_prof["cargo_profile"] == "quick"
    assert res_prof["estimand_match"] is False

    # Explicit --cargo-profile release with target/quick must refuse
    with pytest.raises(ValueError, match="target/quick"):
        ab.resolve_cargo_profiles("release", so_rel, so_quick)

    # 2. Mode mismatch (uncontended vs contended)
    res_mode, _ = ab.run_ab(
        tier="0",
        cases=["primitives/box"],
        pairs=2,
        out_dir=tmp_path / "mode_mismatch",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        arm_b_overrides={"run_mode": "contended"},
        case_runner=_make_mock_runner(),
        n_boot=200,
    )
    assert res_mode["estimand_match"] is False

    # 3. hw_fingerprint mismatch
    res_fp, _ = ab.run_ab(
        tier="0",
        cases=["primitives/box"],
        pairs=2,
        out_dir=tmp_path / "fp_mismatch",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        arm_b_overrides={"hw_fingerprint": "other-host-fp"},
        case_runner=_make_mock_runner(),
        n_boot=200,
    )
    assert res_fp["estimand_match"] is False


def test_result_schema_match_and_gen_gates_block(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    sidecar = tomllib.loads(SIDECAR_PATH.read_text(encoding="utf-8"))
    schema: dict[str, str] = sidecar["result_schema"]
    monkeypatch.setattr(ab, "sample_host_metrics", lambda: (0.25, 32.0))

    def _run_case_pair(gen_gates_passed: bool, tag: str) -> dict[str, Any]:
        res, _ = ab.run_ab(
            tier="1a",
            cases=["primitives/box", "boolean/boxes-common"],
            pairs=6,
            out_dir=tmp_path / tag,
            allow_tmp_out=True,
            provenance=_clean_prov(git_dirty=False),
            gen_gates_passed=gen_gates_passed,
            case_runner=_make_mock_runner(wall_ms_a=200.0, wall_ms_b=100.0),
            n_boot=1000,
        )
        return res

    res_blocked = _run_case_pair(False, "blocked")
    res_passed = _run_case_pair(True, "passed")

    type_map = {"str": str, "int": int, "float": float, "bool": bool}
    for res in (res_blocked, res_passed):
        assert set(res.keys()) == set(schema.keys())
        for k, expected_t in schema.items():
            if expected_t == "int":
                assert isinstance(res[k], int) and not isinstance(res[k], bool), k
            elif expected_t == "float":
                assert isinstance(res[k], (int, float)) and not isinstance(res[k], bool), k
            else:
                assert isinstance(res[k], type_map[expected_t]), k

    # gen_gates_passed=False must block pass and pass_pr (lands in residual)
    assert res_blocked["gen_gates_passed"] is False
    assert _eval_sidecar_outcome(sidecar, res_blocked) == "invalid_correctness_or_regime"
    assert res_passed["gen_gates_passed"] is True
    assert _eval_sidecar_outcome(sidecar, res_passed) == "pass_pr"

    # Optionally validate with real `bth` CLI if available
    bth_bin = shutil.which("bth") or (str(Path.home() / ".local" / "bin" / "bth"))
    if Path(bth_bin).is_file():
        env = dict(os.environ)
        env["BTH_LOG_DIR"] = "/tmp/bathos_logs"
        proc = subprocess.run(
            [
                bth_bin,
                "validate-sidecar",
                str(SIDECAR_PATH),
                "--gate-ready",
                "--result",
                str(tmp_path / "passed" / "result.json"),
            ],
            cwd=REPO_ROOT,
            env=env,
            capture_output=True,
            text=True,
            check=False,
            timeout=30,
        )
        assert proc.returncode == 0, proc.stderr or proc.stdout
        payload = json.loads(proc.stdout)
        assert payload["validation_ok"] is True


def test_tmp_out_rejected_and_env_flags(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    rc = ab.main(["--out-dir", str(tmp_path / "bad_tmp")])
    assert rc == 2

    calls: list[tuple[str, str, dict[str, str]]] = []
    res, _ = ab.run_ab(
        tier="0",
        cases=["primitives/box"],
        pairs=1,
        stage_timing=True,
        realize_cache=False,
        out_dir=tmp_path / "env_flags",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        case_runner=_make_mock_runner(call_log=calls),
        n_boot=100,
    )
    assert res["stage_timing"] is True
    assert res["realize_cache"] is False
    for _cid, _arm, child_env in calls:
        assert child_env.get("LOOK_STAGE_TIMING") == "1"
        assert child_env.get("LOOK_NO_REALIZE_CACHE") == "1"

    manifest = tmp_path / "manifest.json"
    manifest.write_text(json.dumps(["primitives/box"]), encoding="utf-8")
    bth_out = tmp_path / "bth_results.json"
    monkeypatch.setenv("BTH_RESULTS_PATH", str(bth_out))
    res_m, rows_m = ab.run_ab(
        tier="0",
        manifest=manifest,
        pairs=1,
        out_dir=tmp_path / "cli_ok",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        case_runner=_make_mock_runner(),
        n_boot=100,
    )
    assert res_m["ab_samples_n"] == 1
    assert len(rows_m) == 4  # 2 warmup + 2 measured
    assert bth_out.is_file()
    assert json.loads(bth_out.read_text(encoding="utf-8")) == res_m
    monkeypatch.setattr(ab, "run_ab", lambda **kw: ({"manifest_seen": str(kw["manifest"]), "ok": True}, []))
    rc_ok = ab.main(["--manifest", str(manifest), "--out-dir", str(tmp_path / "cli_ok2"), "--allow-tmp-out"])
    assert rc_ok == 0


def test_subprocess_runner_rusage_and_stage_timings(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    fake_repo = tmp_path / "fake_repo"
    fake_run = fake_repo / "tools" / "brepbench" / "run.py"
    fake_run.parent.mkdir(parents=True)
    fake_run.write_text(
        "import json, os, sys\n"
        "if os.environ.get('LOOK_STAGE_TIMING') == '1':\n"
        "    print('TIMING R2.contact 0.012s', file=sys.stderr)\n"
        "    print('TIMING R3.split_cover 0.034s', file=sys.stderr)\n"
        "print(json.dumps({'status':'ok','case':sys.argv[2],'stratum':'primitives',"
        "'volume':100.0,'area':130.0,'exact_available':True,'grade':'snapped',"
        "'mesh_closed':True,'mesh_volume_rel_err':0.0,'elapsed_s':0.05}))\n",
        encoding="utf-8",
    )
    so_a = tmp_path / "a.so"
    so_b = tmp_path / "b.so"
    so_a.write_bytes(b"a")
    so_b.write_bytes(b"b")
    monkeypatch.setattr(ab, "REPO_ROOT", fake_repo)
    # Exercise the real default case_runner=None -> _invoke_case_subprocess call path
    res, rows = ab.run_ab(
        tier="0",
        cases=["primitives/box"],
        pairs=1,
        stage_timing=True,
        so_a=so_a,
        so_b=so_b,
        out_dir=tmp_path / "subproc_out",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        n_boot=100,
    )
    assert res["ab_samples_n"] == 1
    assert res["grade_downgrades"] == 0
    assert res["mesh_bad_count"] == 0
    assert len(rows) == 4
    for r in rows:
        assert r["status"] == "ok"
        assert r["grade"] == "Snapped"
        assert r["wall_ms"] == pytest.approx(50.0)
        assert r["peak_rss_bytes"] > 0
        assert r["cpu_user_ms"] >= 0.0
        assert r["cpu_sys_ms"] >= 0.0
        assert r["stages_ms"] == {"R2.contact": 12.0, "R3.split_cover": 34.0}

    # Also verify the default case_runner=None -> _invoke_case_inprocess call path arity
    monkeypatch.setattr(
        ab,
        "run_case",
        lambda cid, _stl, **_kw: {
            "status": "ok",
            "case": cid,
            "stratum": "primitives",
            "volume": 100.0,
            "area": 130.0,
            "exact_available": True,
            "grade": "float_decided",
            "mesh_closed": True,
            "mesh_volume_rel_err": 0.0,
            "elapsed_s": 0.02,
        },
    )
    res_inp, rows_inp = ab.run_ab(
        tier="0",
        cases=["primitives/box"],
        pairs=1,
        subprocess_per_case=False,
        so_a=so_a,
        so_b=so_b,
        out_dir=tmp_path / "inproc_out",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        n_boot=100,
    )
    assert res_inp["ab_samples_n"] == 1
    assert res_inp["grade_downgrades"] == 0
    assert all(r["grade"] == "FloatDecided" for r in rows_inp)
    assert all(r["wall_ms"] == pytest.approx(20.0) for r in rows_inp)


def test_default_tier_case_lists_exist_in_catalog() -> None:
    for tier, case_ids in ab.DEFAULT_CASES_BY_TIER.items():
        assert len(case_ids) > 0, tier
        for cid in case_ids:
            assert cid in CATALOG_612, f"{cid} missing from CATALOG_612"
    assert "swept/straight-bevel-gear-cut-by-its-pinion" in ab.DEFAULT_CASES_BY_TIER["1b"]


def test_tier1a_and_tier1b_manifests_valid() -> None:
    t1a_path = REPO_ROOT / "benchmarks" / "manifests" / "tier1a.json"
    t1b_path = REPO_ROOT / "benchmarks" / "manifests" / "tier1b.json"
    t1a = json.loads(t1a_path.read_text(encoding="utf-8"))
    t1b = json.loads(t1b_path.read_text(encoding="utf-8"))
    assert isinstance(t1a, list) and len(t1a) == 12
    assert isinstance(t1b, list) and len(t1b) == 6
    expected_prefixes = {"boolean/", "fillet/", "shell/", "offset/", "tangent/", "integration/"}
    assert {cid.split("/")[0] + "/" for cid in t1a} == expected_prefixes
    assert t1b == [
        "swept/straight-bevel-gear-cut-by-its-pinion",
        "swept/hypoid-gear-cut-by-its-pinion",
        "cnc/five-axis-dome",
        "swept/drafted-slot-screwed-through-rod",
        "swept/ball-end-mill-screwed-across-ring-sector",
        "swept/spheroid-wheel-screwed-through-rod",
    ]
    for cid in (*t1a, *t1b):
        assert cid in CATALOG_612, f"{cid} missing from CATALOG_612"


def test_missing_git_fails_closed_dirty(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    no_git_dir = tmp_path / "no_git"
    no_git_dir.mkdir()
    monkeypatch.setattr(ab, "REPO_ROOT", no_git_dir)
    prov = ab.collect_provenance()
    assert prov.git_sha == "unknown"
    assert prov.git_dirty is True

    sidecar = tomllib.loads(SIDECAR_PATH.read_text(encoding="utf-8"))
    monkeypatch.setattr(ab, "sample_host_metrics", lambda: (0.25, 32.0))
    res, _ = ab.run_ab(
        tier="1a",
        cases=["primitives/box"],
        pairs=6,
        out_dir=tmp_path / "no_git_ab",
        allow_tmp_out=True,
        provenance=prov,
        gen_gates_passed=True,
        case_runner=_make_mock_runner(wall_ms_a=200.0, wall_ms_b=100.0),
        n_boot=200,
    )
    assert res["git_dirty"] is True
    assert _eval_sidecar_outcome(sidecar, res) == "invalid_correctness_or_regime"


def test_wilcoxon_aggregation_per_case_vs_per_pair(tmp_path: Path) -> None:
    # 1 <= n_cases < 6 with pairs=7 -> aggregates per pair index (7 independent pairs, not 14)
    res_2x7, _ = ab.run_ab(
        tier="0",
        cases=["primitives/box", "boolean/boxes-common"],
        pairs=7,
        out_dir=tmp_path / "w_2x7",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        gen_gates_passed=True,
        case_runner=_make_mock_runner(wall_ms_a=200.0, wall_ms_b=100.0),
        n_boot=200,
    )
    assert res_2x7["ab_samples_n"] == 7
    assert res_2x7["wilcoxon_applicable"] is True
    assert res_2x7["wilcoxon_p"] == pytest.approx(2.0 / 128.0, rel=1e-12)

    # n_cases >= 6 with pairs=6 -> aggregates per case (6 independent cases, not 36)
    six_cases = [
        "primitives/box",
        "primitives/cylinder",
        "boolean/boxes-common",
        "boolean/box-minus-through-cylinder",
        "fillet/box-all-edges",
        "shell/box-open-top",
    ]
    res_6x6, _ = ab.run_ab(
        tier="1a",
        cases=six_cases,
        pairs=6,
        out_dir=tmp_path / "w_6x6",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        gen_gates_passed=True,
        case_runner=_make_mock_runner(wall_ms_a=200.0, wall_ms_b=100.0),
        n_boot=200,
    )
    assert res_6x6["ab_samples_n"] == 6
    assert res_6x6["wilcoxon_applicable"] is True
    assert res_6x6["wilcoxon_p"] == pytest.approx(2.0 / 64.0, rel=1e-12)

    # n_cases == 6 with pairs=3 (Tier 1b) -> ab_samples_n == 3 < 6 -> wilcoxon_applicable=False
    res_6x3, _ = ab.run_ab(
        tier="1b",
        cases=six_cases,
        pairs=3,
        out_dir=tmp_path / "w_6x3",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        gen_gates_passed=True,
        case_runner=_make_mock_runner(wall_ms_a=200.0, wall_ms_b=100.0),
        n_boot=200,
    )
    assert res_6x3["ab_samples_n"] == 3
    assert res_6x3["wilcoxon_applicable"] is False
    assert res_6x3["wilcoxon_p"] == -1.0


def _write_valid_gen_gates_dir(
    gen_dir: Path,
    *,
    git_sha: str,
    git_dirty: bool = False,
    run_mode: str = "uncontended",
    max_loadavg_1m: float = 0.5,
    hw_fingerprint: str = "fp-remote-titanix",
    binary_sha256_a: str = "",
    binary_sha256_b: str = "",
) -> Path:
    gen_dir.mkdir(parents=True, exist_ok=True)
    (gen_dir / "gate3.json").write_text(
        json.dumps({"gate3_passed": True, "passed_probes": 4, "failed_probes": 0}),
        encoding="utf-8",
    )
    (gen_dir / "gate4.json").write_text(
        json.dumps({"passed": True, "is_external": True, "external_readers_passed": True}),
        encoding="utf-8",
    )
    (gen_dir / "gate5.json").write_text(
        json.dumps(
            {
                "gate5_passed": True,
                "expect_cells_ok": True,
                "settled": {"wrong_va_count": 0},
            }
        ),
        encoding="utf-8",
    )
    summary = {
        "git_sha": git_sha,
        "git_dirty": git_dirty,
        "run_mode": run_mode,
        "max_loadavg_1m": max_loadavg_1m,
        "hw_fingerprint": hw_fingerprint,
        "binary_sha256_a": binary_sha256_a,
        "binary_sha256_b": binary_sha256_b,
        "passed": True,
        "gates": {
            "gate1_recognizer_perturb": {"passed": True},
            "gate2_rigid_scale": {"passed": True},
            "gate3_fresh_seed": {"passed": True, "artifact": "gate3.json"},
            "gate4_step_external": {"passed": True, "artifact": "gate4.json"},
            "gate5_parity_partition": {"passed": True, "artifact": "gate5.json"},
        },
    }
    (gen_dir / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    return gen_dir


def test_summarize_only_roundtrip_and_verify_clean_commit(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    sidecar = tomllib.loads(SIDECAR_PATH.read_text(encoding="utf-8"))
    schema_keys = set(sidecar["result_schema"].keys())

    so_a = tmp_path / "a.so"
    so_b = tmp_path / "b.so"
    so_a.write_bytes(b"arm-a-bytes")
    so_b.write_bytes(b"arm-b-bytes")

    src_dir = tmp_path / "src_run"
    orig_res, _ = ab.run_ab(
        tier="1a",
        cases=["primitives/box", "boolean/boxes-common"],
        pairs=6,
        so_a=so_a,
        so_b=so_b,
        out_dir=src_dir,
        allow_tmp_out=True,
        provenance=_clean_prov(git_dirty=True, hw_fingerprint="fp-remote-titanix"),
        gen_gates_passed=False,
        case_runner=_make_mock_runner(wall_ms_a=200.0, wall_ms_b=100.0),
        n_boot=200,
    )
    src_samples = src_dir / "samples.jsonl"

    # 1. Default --summarize-only preserves recorded provenance, metrics, and fail-closed git_dirty=True
    resum_dir = tmp_path / "resum_default"
    rc = ab.main(
        [
            "--summarize-only",
            str(src_samples),
            "--out-dir",
            str(resum_dir),
            "--allow-tmp-out",
        ]
    )
    assert rc == 0
    resum_res = json.loads((resum_dir / "result.json").read_text(encoding="utf-8"))
    assert set(resum_res.keys()) == schema_keys
    assert (resum_dir / "samples.jsonl").is_file()
    assert resum_res["hw_fingerprint"] == "fp-remote-titanix"
    assert resum_res["binary_sha256_a"] == orig_res["binary_sha256_a"]
    assert resum_res["binary_sha256_b"] == orig_res["binary_sha256_b"]
    assert resum_res["geomean_speedup"] == pytest.approx(orig_res["geomean_speedup"])
    assert resum_res["git_dirty"] is True
    assert resum_res["gen_gates_passed"] is False

    # 2. --verify-clean-commit passes only when rev-parse --verify == HEAD and git status is clean
    clean_sha = "1505a9770bb32db87eb036dacc401c9c0b523e55"

    def _git_clean(args: list[str]) -> str | None:
        if args[:2] == ["rev-parse", "--verify"]:
            return clean_sha if args[2].startswith(clean_sha) else None
        if args == ["rev-parse", "HEAD"]:
            return clean_sha
        if args == ["status", "--porcelain"]:
            return ""
        return None

    monkeypatch.setattr(ab, "_git_output", _git_clean)
    gen_dir = _write_valid_gen_gates_dir(
        tmp_path / "gen_gates_ok",
        git_sha=clean_sha,
        hw_fingerprint="fp-remote-titanix",
        binary_sha256_a=orig_res["binary_sha256_a"],
        binary_sha256_b=orig_res["binary_sha256_b"],
    )

    # Bare --gen-gates-passed without --gen-gates-dir must be rejected on CLI
    rc_bare = ab.main(
        [
            "--summarize-only",
            str(src_samples),
            "--verify-clean-commit",
            clean_sha,
            "--gen-gates-passed",
            "--out-dir",
            str(tmp_path / "resum_bare"),
            "--allow-tmp-out",
        ]
    )
    assert rc_bare == 2

    verified_dir = tmp_path / "resum_verified"
    rc_ok = ab.main(
        [
            "--summarize-only",
            str(src_samples),
            "--verify-clean-commit",
            clean_sha,
            "--gen-gates-dir",
            str(gen_dir),
            "--gen-gates-passed",
            "--out-dir",
            str(verified_dir),
            "--allow-tmp-out",
        ]
    )
    assert rc_ok == 0
    verified_res = json.loads((verified_dir / "result.json").read_text(encoding="utf-8"))
    assert verified_res["git_sha"] == clean_sha
    assert verified_res["git_dirty"] is False
    assert verified_res["gen_gates_passed"] is True

    # 3. Fail closed if git status is dirty or HEAD != target SHA
    monkeypatch.setattr(
        ab,
        "_git_output",
        lambda args: " M dirty.py" if args == ["status", "--porcelain"] else clean_sha,
    )
    dirty_dir = tmp_path / "resum_dirty"
    rc_dirty = ab.main(
        [
            "--summarize-only",
            str(src_samples),
            "--verify-clean-commit",
            clean_sha,
            "--out-dir",
            str(dirty_dir),
            "--allow-tmp-out",
        ]
    )
    assert rc_dirty == 0
    dirty_res = json.loads((dirty_dir / "result.json").read_text(encoding="utf-8"))
    assert dirty_res["git_dirty"] is True

    mismatch_dir = tmp_path / "resum_mismatch"
    monkeypatch.setattr(
        ab,
        "_git_output",
        lambda args: "" if args == ["status", "--porcelain"] else (clean_sha if args == ["rev-parse", "HEAD"] else None),
    )
    rc_mis = ab.main(
        [
            "--summarize-only",
            str(src_samples),
            "--verify-clean-commit",
            "deadbeef",
            "--out-dir",
            str(mismatch_dir),
            "--allow-tmp-out",
        ]
    )
    assert rc_mis == 0
    mis_res = json.loads((mismatch_dir / "result.json").read_text(encoding="utf-8"))
    assert mis_res["git_dirty"] is True


def test_loadavg_contention_marks_run_mode_contended(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    sidecar = tomllib.loads(SIDECAR_PATH.read_text(encoding="utf-8"))

    # 1. Host loadavg exceeding --max-loadavg marks run_mode = "contended" even at jobs=1
    loads = iter([(1.2, 32.0), (1.2, 32.0), (5.5, 32.0), (1.8, 32.0)])
    monkeypatch.setattr(ab, "sample_host_metrics", lambda: next(loads, (1.5, 32.0)))
    res_high, rows_high = ab.run_ab(
        tier="0",
        jobs=1,
        cases=["primitives/box"],
        pairs=1,
        max_loadavg=4.0,
        out_dir=tmp_path / "high_load",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        gen_gates_passed=True,
        case_runner=_make_mock_runner(wall_ms_a=200.0, wall_ms_b=100.0),
        n_boot=200,
    )
    assert res_high["run_mode"] == "contended"
    assert res_high["max_loadavg_1m"] == pytest.approx(5.5)
    assert res_high["median_loadavg_1m"] == pytest.approx(3.65)
    assert any(r["run_mode"] == "contended" for r in rows_high if not r["warmup"])
    assert _eval_sidecar_outcome(sidecar, res_high) == "invalid_correctness_or_regime"

    # 2. --summarize-only also enforces --max-loadavg even if old samples claimed uncontended
    stale_samples = tmp_path / "stale_samples.jsonl"
    patched_rows = []
    for r in rows_high:
        row_copy = dict(r)
        row_copy["run_mode"] = "uncontended"
        patched_rows.append(json.dumps(row_copy))
    stale_samples.write_text("\n".join(patched_rows) + "\n", encoding="utf-8")

    resum_dir = tmp_path / "resum_load"
    rc = ab.main(
        [
            "--summarize-only",
            str(stale_samples),
            "--max-loadavg",
            "4.0",
            "--out-dir",
            str(resum_dir),
            "--allow-tmp-out",
        ]
    )
    assert rc == 0
    resum_res = json.loads((resum_dir / "result.json").read_text(encoding="utf-8"))
    assert resum_res["run_mode"] == "contended"
    assert resum_res["max_loadavg_1m"] == pytest.approx(5.5)


def test_case_level_bootstrap_and_drop_top2_outlier_dominance(tmp_path: Path) -> None:
    # 2 extreme outliers (80x, 40x) + 4 slowdowns (0.95x): pair CI > 1.0,
    # while case-level CI spans < 1.0 and median/drop_top2 expose the 0.95x majority.
    cases = [
        "primitives/box",
        "primitives/cylinder",
        "boolean/boxes-common",
        "boolean/box-minus-through-cylinder",
        "fillet/box-all-edges",
        "shell/box-open-top",
    ]
    speeds = {
        "primitives/box": 80.0,
        "primitives/cylinder": 40.0,
        "boolean/boxes-common": 0.95,
        "boolean/box-minus-through-cylinder": 0.95,
        "fillet/box-all-edges": 0.95,
        "shell/box-open-top": 0.95,
    }

    def _outlier_runner(
        case_id: str, arm: str, _so: Path | None, _env: dict[str, str], _t: float
    ) -> dict[str, Any]:
        ref_v, ref_a = ab.catalog_reference_va(case_id)
        if ref_v is None or ref_a is None:
            ref_v, ref_a = 100.0, 100.0
        sp = speeds[case_id]
        wall_ms = 1000.0 if arm == "A" else (1000.0 / sp)
        return {
            "status": "ok",
            "case": case_id,
            "stratum": ab.case_stratum(case_id),
            "volume": ref_v,
            "area": ref_a,
            "exact_available": True,
            "grade": "Certified",
            "mesh_closed": True,
            "mesh_volume_rel_err": 0.0,
            "wall_ms": wall_ms,
        }

    res, _ = ab.run_ab(
        tier="1a",
        cases=cases,
        pairs=6,
        out_dir=tmp_path / "outlier",
        allow_tmp_out=True,
        provenance=_clean_prov(),
        gen_gates_passed=True,
        case_runner=_outlier_runner,
        n_boot=2000,
    )
    assert res["geomean_speedup"] > 3.0
    assert res["geomean_ci_lo"] > 3.0
    assert res["geomean_case_ci_lo"] < 1.0
    assert res["geomean_case_ci_hi"] > res["geomean_speedup"]
    assert res["median_case_speedup"] == pytest.approx(0.95, rel=1e-9)
    assert res["drop_top2_geomean_speedup"] == pytest.approx(0.95, rel=1e-9)


def test_rustc_version_fallback_and_explicit_bin(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fake_home = tmp_path / "home"
    cargo_bin = fake_home / ".cargo" / "bin"
    cargo_bin.mkdir(parents=True)
    fake_rustc = cargo_bin / "rustc"
    fake_rustc.write_text(
        "#!/bin/sh\necho 'rustc 1.88.0 (fallback-cargo-bin)'\n",
        encoding="utf-8",
    )
    fake_rustc.chmod(0o755)

    monkeypatch.delenv("RUSTC", raising=False)
    monkeypatch.setattr(ab.shutil, "which", lambda _name: None)
    monkeypatch.setattr(ab.Path, "home", classmethod(lambda _cls: fake_home))

    ver = ab._rustc_version()
    assert ver == "rustc 1.88.0 (fallback-cargo-bin)"

    explicit_rustc = tmp_path / "custom_rustc"
    explicit_rustc.write_text(
        "#!/bin/sh\necho 'rustc 1.89.0 (explicit-flag)'\n",
        encoding="utf-8",
    )
    explicit_rustc.chmod(0o755)
    assert ab._rustc_version(rustc_bin=explicit_rustc) == "rustc 1.89.0 (explicit-flag)"

    with pytest.raises(FileNotFoundError, match="--rustc-bin"):
        ab._rustc_version(rustc_bin=tmp_path / "missing_rustc")


def test_gen_gates_dir_strict_verification(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    prov = _clean_prov(git_dirty=False, hw_fingerprint="hw-fp-test")
    good_dir = _write_valid_gen_gates_dir(
        tmp_path / "good",
        git_sha=prov.git_sha,
        hw_fingerprint=prov.hw_fingerprint,
        binary_sha256_a="",
        binary_sha256_b="",
    )
    ok, reasons = ab.verify_gen_gates_dir(
        good_dir,
        expected_git_sha=prov.git_sha,
        expected_hw_fingerprint=prov.hw_fingerprint,
        max_loadavg=4.0,
    )
    assert ok is True, reasons

    # Dirty git_dirty or wrong git_sha or high loadavg or failed gate5.json must fail closed
    dirty_dir = _write_valid_gen_gates_dir(
        tmp_path / "dirty",
        git_sha=prov.git_sha,
        git_dirty=True,
        hw_fingerprint=prov.hw_fingerprint,
    )
    ok_dirty, _ = ab.verify_gen_gates_dir(dirty_dir, expected_git_sha=prov.git_sha)
    assert ok_dirty is False

    bad_sha_dir = _write_valid_gen_gates_dir(
        tmp_path / "bad_sha",
        git_sha="0" * 40,
        hw_fingerprint=prov.hw_fingerprint,
    )
    ok_sha, _ = ab.verify_gen_gates_dir(bad_sha_dir, expected_git_sha=prov.git_sha)
    assert ok_sha is False

    high_load_dir = _write_valid_gen_gates_dir(
        tmp_path / "high_load",
        git_sha=prov.git_sha,
        max_loadavg_1m=5.2,
        hw_fingerprint=prov.hw_fingerprint,
    )
    ok_load, _ = ab.verify_gen_gates_dir(high_load_dir, expected_git_sha=prov.git_sha, max_loadavg=4.0)
    assert ok_load is False

    bad_gate5_dir = _write_valid_gen_gates_dir(
        tmp_path / "bad_gate5",
        git_sha=prov.git_sha,
        hw_fingerprint=prov.hw_fingerprint,
    )
    (bad_gate5_dir / "gate5.json").write_text(
        json.dumps({"gate5_passed": False, "expect_cells_ok": True, "settled": {"wrong_va_count": 1}}),
        encoding="utf-8",
    )
    res_bad, _ = ab.run_ab(
        tier="0",
        cases=["primitives/box"],
        pairs=1,
        out_dir=tmp_path / "ab_bad_gate5",
        allow_tmp_out=True,
        provenance=prov,
        gen_gates_dir=bad_gate5_dir,
        case_runner=_make_mock_runner(),
        n_boot=100,
    )
    assert res_bad["gen_gates_passed"] is False

    # Also verify run_ab fails closed if A/B run itself has high loadavg even with good gen_gates_dir
    monkeypatch.setattr(ab, "sample_host_metrics", lambda: (6.0, 32.0))
    res_contended, _ = ab.run_ab(
        tier="0",
        cases=["primitives/box"],
        pairs=1,
        max_loadavg=4.0,
        out_dir=tmp_path / "ab_high_load",
        allow_tmp_out=True,
        provenance=prov,
        gen_gates_dir=good_dir,
        case_runner=_make_mock_runner(),
        n_boot=100,
    )
    assert res_contended["run_mode"] == "contended"
    assert res_contended["gen_gates_passed"] is False


def test_run_clean_ab_titanix_script_syntax_and_guards(tmp_path: Path) -> None:
    script = REPO_ROOT / "scripts" / "run_clean_ab_titanix.sh"
    assert script.is_file()
    syntax = subprocess.run(["bash", "-n", str(script)], capture_output=True, text=True, check=False)
    assert syntax.returncode == 0, syntax.stderr

    # Rejects /tmp --out-dir and target/quick binaries fail-closed
    bad_out = subprocess.run(
        [
            "bash",
            str(script),
            "--so-a",
            str(tmp_path / "a.so"),
            "--so-b",
            str(tmp_path / "b.so"),
            "--out-dir",
            "/tmp/illegal_out",
            "--dry-run",
        ],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    assert bad_out.returncode == 2
