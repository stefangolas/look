#!/usr/bin/env python3
"""Paired interleaved A/B benchmark harness for truck123d / BRepBench (Spec 0 & Spec 2 v3).

Runs per-case warmup + alternating (A,B)/(B,A) pairs in fresh subprocesses,
enforces Rust/PyO3 provenance and estimand matching, computes paired log-ratio
geomean speedup + 10,000-resample bootstrap CI, exact two-sided Wilcoxon
signed-rank p-values (when ab_samples_n >= 6), Amdahl wall speedup, normalized
V/A error and [breakdown] summary columns, and emits ``samples.jsonl``
(``look.bth.bench.v1``) + ``result.json`` matching ``brepbench_ab.bth.toml``.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import random
import resource
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from typing import Any, Callable, Mapping, Sequence

REPO_ROOT = Path(__file__).resolve().parents[1]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.brepbench.cases import CATALOG_612, CASES_BY_ID  # noqa: E402
from tools.brepbench.run import _parse_stage_timings_ms, run_case  # noqa: E402

SCHEMA_VERSION = "look.bth.bench.v1"
DEFAULT_SEED = 20261222
DEFAULT_BOOTSTRAP_RESAMPLES = 10_000
DEFAULT_MAX_LOADAVG = 4.0
BENCHY_CASE_ID = "integration/benchy"
BENCHY_TOL = 2.0e-5
DEFAULT_CASE_TOL = 1.0e-6
MESH_REL_VOL_TOL = 2.0e-2

CANONICAL_GRADES: dict[str, str] = {
    "certified": "Certified",
    "snapped": "Snapped",
    "floatdecided": "FloatDecided",
    "float_decided": "FloatDecided",
}

GRADE_RANK: dict[str, int] = {
    "Certified": 2,
    "Snapped": 1,
    "FloatDecided": 0,
}


def normalize_grade(grade: Any) -> str | None:
    if not isinstance(grade, str):
        return None
    stripped = grade.strip()
    if not stripped:
        return None
    return CANONICAL_GRADES.get(stripped.lower(), stripped)


def _grade_rank(grade: Any) -> int | None:
    canon = normalize_grade(grade)
    if canon is None:
        return None
    return GRADE_RANK.get(canon)

DEFAULT_PAIRS_BY_TIER: dict[str, int] = {
    "0": 7,
    "1a": 6,
    "1b": 3,
    "2": 1,
}

DEFAULT_CASES_BY_TIER: dict[str, tuple[str, ...]] = {
    "0": (
        "primitives/box",
        "primitives/cylinder",
        "boolean/boxes-common",
        "boolean/box-minus-through-cylinder",
        "fillet/box-all-edges",
    ),
    "1a": (
        "boolean/boss-on-a-lobe-of-the-same-radius",
        "boolean/box-minus-through-cylinder",
        "fillet/ball-and-post",
        "fillet/box-all-edges",
        "shell/box-open-top",
        "integration/nist-ctc-01",
        "integration/nist-ctc-02",
        "integration/nist-ctc-03",
    ),
    "1b": (
        "swept/straight-bevel-gear-cut-by-its-pinion",
        "swept/hypoid-gear-cut-by-its-pinion",
        "cnc/five-axis-dome",
        "swept/drafted-slot-screwed-through-rod",
        "swept/ball-end-mill-screwed-across-ring-sector",
        "swept/spheroid-wheel-screwed-through-rod",
    ),
}

ESTIMAND_MATCH_FIELDS: tuple[str, ...] = (
    "hw_fingerprint",
    "cargo_profile",
    "run_mode",
    "jobs",
    "subprocess_per_case",
    "realize_cache",
    "stage_timing",
    "rustc_version",
    "rustflags",
    "cargo_lock_sha256",
    "pyo3_python",
    "catalog_sha256",
)

FAULT_CHOICES: tuple[str, ...] = (
    "none",
    "slowdown_25pct",
    "wrong_va",
    "grade_downgrade",
    "mesh_bad",
    "ok_to_refused",
)

REQUIRED_GEN_GATES: tuple[str, ...] = (
    "gate1_recognizer_perturb",
    "gate2_rigid_scale",
    "gate3_fresh_seed",
    "gate4_step_external",
    "gate5_parity_partition",
)

CaseRunnerFn = Callable[[str, str, Path | None, dict[str, str], float], dict[str, Any]]


@dataclass(frozen=True)
class ProvenanceInfo:
    git_sha: str
    git_dirty: bool
    rustc_version: str
    rustflags: str
    cargo_lock_sha256: str
    pyo3_python: str
    catalog_sha256: str
    hw_fingerprint: str
    rayon_num_threads: int


def _sha256_file(path: Path | None) -> str:
    if path is None or not path.is_file():
        return ""
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def _read_proc_cpu_model() -> str:
    cpuinfo = Path("/proc/cpuinfo")
    if cpuinfo.is_file():
        for line in cpuinfo.read_text(encoding="utf-8", errors="replace").splitlines():
            if line.lower().startswith("model name"):
                _, _, rhs = line.partition(":")
                val = rhs.strip()
                if val:
                    return val
    return platform.processor() or platform.machine() or "unknown"


def _read_mem_kb() -> tuple[int, int]:
    """Return (mem_total_kb, free_mem_kb) from /proc/meminfo."""
    meminfo = Path("/proc/meminfo")
    total_kb = 0
    avail_kb = 0
    free_kb = 0
    cached_kb = 0
    if meminfo.is_file():
        for line in meminfo.read_text(encoding="utf-8", errors="replace").splitlines():
            key, _, rest = line.partition(":")
            parts = rest.strip().split()
            if not parts:
                continue
            try:
                val = int(parts[0])
            except ValueError:
                continue
            if key == "MemTotal":
                total_kb = val
            elif key == "MemAvailable":
                avail_kb = val
            elif key == "MemFree":
                free_kb = val
            elif key == "Cached":
                cached_kb = val
    free_effective = avail_kb if avail_kb > 0 else (free_kb + cached_kb)
    return total_kb, free_effective


def sample_host_metrics() -> tuple[float, float]:
    """Return (loadavg_1m, free_mem_gb)."""
    try:
        loadavg_1m = float(os.getloadavg()[0])
    except (OSError, AttributeError):
        loadavg_1m = 0.0
    _, free_kb = _read_mem_kb()
    free_mem_gb = round(free_kb / (1024.0 * 1024.0), 4)
    return loadavg_1m, free_mem_gb


def _compute_hw_fingerprint() -> str:
    mem_total_kb, _ = _read_mem_kb()
    payload = {
        "host": socket.gethostname(),
        "cpu_model": _read_proc_cpu_model(),
        "logical_cpus": os.cpu_count() or 0,
        "mem_total_kb": mem_total_kb,
        "kernel": platform.uname().release,
    }
    raw = json.dumps(payload, sort_keys=True, separators=(",", ":")).encode("utf-8")
    return hashlib.sha256(raw).hexdigest()


def _git_output(args: Sequence[str]) -> str | None:
    try:
        proc = subprocess.run(
            ["git", *args],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
            timeout=10,
        )
        if proc.returncode == 0:
            return proc.stdout.strip()
    except (OSError, subprocess.SubprocessError):
        pass
    return None


def _resolve_rustc_bin(rustc_bin: Path | None = None) -> str | None:
    if rustc_bin is not None:
        if not rustc_bin.is_file():
            raise FileNotFoundError(f"--rustc-bin not found at {rustc_bin}")
        return str(rustc_bin)
    env_rustc = os.environ.get("RUSTC", "").strip()
    if env_rustc:
        cand = Path(env_rustc)
        if cand.is_file():
            return str(cand)
        found_env = shutil.which(env_rustc)
        if found_env:
            return found_env
    found_path = shutil.which("rustc")
    if found_path:
        return found_path
    home = Path.home()
    for candidate in (
        home / ".cargo" / "bin" / "rustc",
        home / ".cargo" / "bin" / "rustc.exe",
        Path("/usr/local/cargo/bin/rustc"),
    ):
        if candidate.is_file():
            return str(candidate)
    return None


def _rustc_version(rustc_bin: Path | None = None) -> str:
    resolved = _resolve_rustc_bin(rustc_bin)
    if resolved is None:
        return "unknown"
    try:
        proc = subprocess.run(
            [resolved, "-Vv"],
            capture_output=True,
            text=True,
            check=False,
            timeout=10,
        )
        if proc.returncode == 0 and proc.stdout.strip():
            return proc.stdout.strip()
    except (OSError, subprocess.SubprocessError):
        pass
    return "unknown"


def _parse_int_env(name: str, default: int) -> int:
    raw = os.environ.get(name, "").strip()
    if not raw:
        return default
    try:
        val = int(raw)
        return val if val > 0 else default
    except ValueError:
        return default


def collect_provenance(*, rustc_bin: Path | None = None) -> ProvenanceInfo:
    raw_sha = _git_output(["rev-parse", "HEAD"])
    git_sha = raw_sha if raw_sha else "unknown"
    status_out = _git_output(["status", "--porcelain"])
    # Fail closed if .git is missing or git rev-parse / status fails.
    git_dirty = True if (git_sha == "unknown" or status_out is None) else bool(status_out)
    cargo_lock = REPO_ROOT / "Cargo.lock"
    catalog_json = REPO_ROOT / "tools" / "brepbench" / "catalog_612.json"
    pyo3_python = os.environ.get("PYO3_PYTHON", "").strip() or sys.executable
    rayon_threads = _parse_int_env("RAYON_NUM_THREADS", _parse_int_env("LOOK_THREADS", 1))
    return ProvenanceInfo(
        git_sha=git_sha,
        git_dirty=git_dirty,
        rustc_version=_rustc_version(rustc_bin=rustc_bin),
        rustflags=os.environ.get("RUSTFLAGS", ""),
        cargo_lock_sha256=_sha256_file(cargo_lock),
        pyo3_python=pyo3_python,
        catalog_sha256=_sha256_file(catalog_json),
        hw_fingerprint=_compute_hw_fingerprint(),
        rayon_num_threads=rayon_threads,
    )


def infer_cargo_profile_from_path(so_path: Path | None) -> str | None:
    if so_path is None:
        return None
    parts = [p.lower() for p in so_path.parts]
    for idx in range(len(parts) - 1):
        if parts[idx] == "target" and parts[idx + 1] in ("quick", "release", "debug"):
            return parts[idx + 1]
    if "quick" in parts:
        return "quick"
    return None


def resolve_cargo_profiles(
    requested_profile: str | None,
    so_a: Path | None,
    so_b: Path | None,
) -> tuple[str, str, str]:
    """Return (suite_cargo_profile, arm_a_profile, arm_b_profile).

    Never silently claims ``release`` if a ``target/quick`` binary is supplied.
    """
    inf_a = infer_cargo_profile_from_path(so_a)
    inf_b = infer_cargo_profile_from_path(so_b)
    if requested_profile == "release" and (inf_a == "quick" or inf_b == "quick"):
        raise ValueError(
            "Refusing --cargo-profile release when --so-a or --so-b points to target/quick"
        )
    if requested_profile == "release" and (inf_a == "debug" or inf_b == "debug"):
        raise ValueError(
            "Refusing --cargo-profile release when --so-a or --so-b points to target/debug"
        )
    default_prof = requested_profile or "release"
    prof_a = inf_a or default_prof
    prof_b = inf_b or default_prof
    if prof_a == "quick" or prof_b == "quick":
        suite_prof = "quick"
    elif prof_a == "debug" or prof_b == "debug":
        suite_prof = "debug"
    else:
        suite_prof = default_prof
    return suite_prof, prof_a, prof_b


def validate_out_dir(out_dir: Path, *, allow_tmp_out: bool = False) -> Path:
    """Reject /tmp, /var/tmp, $TMPDIR, and paths outside REPO_ROOT unless allowed."""
    if not allow_tmp_out:
        raw_str = str(out_dir)
        resolved = out_dir.resolve()
        tmp_roots = [Path("/tmp").resolve(), Path("/var/tmp").resolve(), Path(tempfile.gettempdir()).resolve()]
        env_tmpdir = os.environ.get("TMPDIR", "").strip()
        if env_tmpdir:
            tmp_roots.append(Path(env_tmpdir).resolve())
        for root in tmp_roots:
            if resolved == root or root in resolved.parents:
                raise ValueError(
                    f"--out-dir {raw_str!r} resolves under temporary storage ({root}); "
                    "use a project-relative path under outputs/bench/ or pass --allow-tmp-out for tests"
                )
        repo_resolved = REPO_ROOT.resolve()
        if resolved != repo_resolved and repo_resolved not in resolved.parents:
            raise ValueError(
                f"--out-dir {raw_str!r} must be inside repository root {repo_resolved}"
            )
    return out_dir


def format_samples_jsonl_path(samples_path: Path) -> str:
    resolved = samples_path.resolve()
    repo_resolved = REPO_ROOT.resolve()
    if repo_resolved in resolved.parents:
        return resolved.relative_to(repo_resolved).as_posix()
    return str(samples_path)


def case_tolerance(case_id: str) -> float:
    return BENCHY_TOL if case_id == BENCHY_CASE_ID else DEFAULT_CASE_TOL


def case_stratum(case_id: str) -> str:
    entry = CATALOG_612.get(case_id)
    if entry is not None:
        return str(entry.get("category") or entry.get("category_stratum") or case_id.split("/")[0])
    legacy = CASES_BY_ID.get(case_id)
    if legacy is not None:
        return legacy.stratum
    return case_id.split("/")[0] if "/" in case_id else "unknown"


def catalog_reference_va(case_id: str) -> tuple[float | None, float | None]:
    entry = CATALOG_612.get(case_id)
    if not entry:
        return None, None
    v_ref = entry.get("volume_ref")
    a_ref = entry.get("area_ref")
    if isinstance(v_ref, Mapping) and isinstance(a_ref, Mapping):
        v_val = v_ref.get("value")
        a_val = a_ref.get("value")
        if isinstance(v_val, (int, float)) and isinstance(a_val, (int, float)):
            vf, af = float(v_val), float(a_val)
            if math.isfinite(vf) and math.isfinite(af):
                return vf, af
    return None, None


def rel_err(actual: float, expected: float) -> float:
    return abs(actual - expected) / max(abs(expected), 1.0e-12)


def resolve_cases(
    tier: str,
    cases_arg: Sequence[str] | None = None,
    manifest_path: Path | None = None,
) -> list[str]:
    if cases_arg:
        return list(cases_arg)
    if manifest_path is not None:
        raw = json.loads(manifest_path.read_text(encoding="utf-8"))
        if isinstance(raw, list):
            return [str(x) for x in raw]
        if isinstance(raw, Mapping) and isinstance(raw.get("cases"), list):
            out: list[str] = []
            for item in raw["cases"]:
                if isinstance(item, str):
                    out.append(item)
                elif isinstance(item, Mapping) and "case_id" in item:
                    out.append(str(item["case_id"]))
            return out
        raise ValueError(f"Manifest {manifest_path} must be a JSON list of case IDs or {{\"cases\": [...]}}")
    if tier == "2":
        return sorted(CATALOG_612)
    return list(DEFAULT_CASES_BY_TIER[tier])


def _invoke_case_subprocess(
    case_id: str,
    _arm: str,
    so_path: Path | None,
    child_env: dict[str, str],
    timeout_s: float,
) -> dict[str, Any]:
    """Run ``tools/brepbench/run.py run`` in an isolated subprocess with per-child rusage."""
    with tempfile.TemporaryDirectory(prefix="brepbench_ab_") as td:
        td_path = Path(td)
        out_stl = td_path / "out.stl"
        stdout_path = td_path / "stdout.txt"
        stderr_path = td_path / "stderr.txt"
        cmd = [
            sys.executable,
            str(REPO_ROOT / "tools" / "brepbench" / "run.py"),
            "run",
            case_id,
            str(out_stl),
        ]
        if so_path is not None:
            cmd.extend(["--ext", str(so_path)])

        collect_stages = child_env.get("LOOK_STAGE_TIMING") == "1"
        t0 = time.perf_counter()
        timed_out = False
        ru = None
        exit_code = -1

        with stdout_path.open("wb") as fout, stderr_path.open("wb") as ferr:
            proc = subprocess.Popen(
                cmd,
                cwd=REPO_ROOT,
                env=child_env,
                stdout=fout,
                stderr=ferr,
            )

            def _kill_on_timeout() -> None:
                nonlocal timed_out
                timed_out = True
                try:
                    proc.kill()
                except OSError:
                    pass

            timer = threading.Timer(timeout_s, _kill_on_timeout)
            timer.start()
            try:
                if hasattr(os, "wait4"):
                    _, status, ru = os.wait4(proc.pid, 0)
                    exit_code = os.waitstatus_to_exitcode(status)
                    proc.returncode = exit_code
                else:
                    exit_code = proc.wait()
            finally:
                timer.cancel()

        elapsed_s = time.perf_counter() - t0
        stdout_text = stdout_path.read_text(encoding="utf-8", errors="replace")
        stderr_text = stderr_path.read_text(encoding="utf-8", errors="replace")

        cpu_user_ms = float(ru.ru_utime * 1000.0) if ru is not None else 0.0
        cpu_sys_ms = float(ru.ru_stime * 1000.0) if ru is not None else 0.0
        if ru is not None:
            rss_mult = 1 if sys.platform == "darwin" else 1024
            peak_rss_bytes = int(ru.ru_maxrss * rss_mult)
        else:
            peak_rss_bytes = 0

        if timed_out:
            payload: dict[str, Any] = {
                "status": "error",
                "case": case_id,
                "stratum": case_stratum(case_id),
                "refusal_class": "TimeoutExpired",
                "reason": f"timed out after {timeout_s}s",
                "elapsed_s": elapsed_s,
            }
        else:
            payload = {}
            lines = [ln.strip() for ln in stdout_text.splitlines() if ln.strip()]
            if lines:
                try:
                    parsed = json.loads(lines[-1])
                    if isinstance(parsed, dict):
                        payload = parsed
                except json.JSONDecodeError:
                    payload = {}
            if not payload:
                detail = (stderr_text or stdout_text or f"exit={exit_code}").strip()
                payload = {
                    "status": "error",
                    "case": case_id,
                    "stratum": case_stratum(case_id),
                    "refusal_class": "SubprocessError",
                    "reason": f"exit={exit_code}: {detail[-400:]}",
                    "elapsed_s": elapsed_s,
                }

        wall_ms = float(payload.get("elapsed_s", elapsed_s)) * 1000.0
        payload["wall_ms"] = wall_ms
        payload["cpu_user_ms"] = cpu_user_ms
        payload["cpu_sys_ms"] = cpu_sys_ms
        payload["peak_rss_bytes"] = peak_rss_bytes
        if collect_stages:
            payload["stages_ms"] = _parse_stage_timings_ms(stderr_text)
        else:
            payload.setdefault("stages_ms", {})
        return payload


def _invoke_case_inprocess(
    case_id: str,
    _arm: str,
    so_path: Path | None,
    child_env: dict[str, str],
    _timeout_s: float,
) -> dict[str, Any]:
    """Run ``tools.brepbench.run.run_case`` in-process (when --no-subprocess-per-case)."""
    saved_env: dict[str, str | None] = {}
    for k in ("LOOK_STAGE_TIMING", "LOOK_NO_REALIZE_CACHE"):
        saved_env[k] = os.environ.get(k)
        if k in child_env:
            os.environ[k] = child_env[k]
        else:
            os.environ.pop(k, None)
    try:
        ru_before = resource.getrusage(resource.RUSAGE_SELF)
        with tempfile.TemporaryDirectory(prefix="brepbench_ab_inp_") as td:
            res = run_case(case_id, Path(td) / "out.stl", ext_path=so_path, env=child_env)
        ru_after = resource.getrusage(resource.RUSAGE_SELF)
        rss_mult = 1 if sys.platform == "darwin" else 1024
        res["wall_ms"] = float(res.get("elapsed_s", 0.0)) * 1000.0
        res["cpu_user_ms"] = max(0.0, (ru_after.ru_utime - ru_before.ru_utime) * 1000.0)
        res["cpu_sys_ms"] = max(0.0, (ru_after.ru_stime - ru_before.ru_stime) * 1000.0)
        res["peak_rss_bytes"] = int(ru_after.ru_maxrss * rss_mult)
        res.setdefault("stages_ms", {})
        return res
    finally:
        for k, prev in saved_env.items():
            if prev is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = prev


def _compute_va_metrics(
    case_id: str,
    status: str,
    volume: float | None,
    area: float | None,
) -> tuple[float, float, float, float]:
    tol = case_tolerance(case_id)
    if status != "ok":
        return 0.0, 0.0, tol, 0.0
    if (
        volume is None
        or area is None
        or not isinstance(volume, (int, float))
        or not isinstance(area, (int, float))
        or isinstance(volume, bool)
        or isinstance(area, bool)
        or not (math.isfinite(float(volume)) and math.isfinite(float(area)))
    ):
        return 1.0e9, 1.0e9, tol, 1.0e9 / tol
    ref_v, ref_a = catalog_reference_va(case_id)
    if ref_v is None or ref_a is None:
        return 0.0, 0.0, tol, 0.0
    rv = rel_err(float(volume), ref_v)
    ra = rel_err(float(area), ref_a)
    return rv, ra, tol, max(rv, ra) / tol


def _apply_fault_injection(row: dict[str, Any], fault_inject: str) -> dict[str, Any]:
    """Mutate an arm-B sample for Tier-0 positive controls."""
    if fault_inject == "none" or row.get("arm") != "B" or row.get("warmup"):
        return row
    out = dict(row)
    case_id = str(out["case_id"])
    tol = float(out["case_tol"])
    if fault_inject == "slowdown_25pct":
        out["wall_ms"] = float(out["wall_ms"]) * 1.25
    elif fault_inject == "wrong_va":
        vol = out.get("volume")
        base_vol = float(vol) if isinstance(vol, (int, float)) else 1.0
        delta_rel = max(1.0e-5, 2.0 * tol)
        mutated_vol = base_vol * (1.0 + delta_rel) if base_vol != 0.0 else delta_rel
        out["volume"] = mutated_vol
        rv, ra, _, norm_va = _compute_va_metrics(case_id, str(out["status"]), mutated_vol, out.get("area"))
        if norm_va <= 1.0:
            rv = max(rv, delta_rel)
            norm_va = max(rv, ra) / tol
        out["rel_v"] = rv
        out["rel_a"] = ra
        out["norm_rel_va"] = norm_va
    elif fault_inject == "grade_downgrade":
        cur_grade = out.get("grade")
        if cur_grade == "Certified":
            out["grade"] = "Snapped"
        elif cur_grade == "Snapped":
            out["grade"] = "FloatDecided"
        else:
            out["grade"] = None
    elif fault_inject == "mesh_bad":
        out["mesh_closed"] = False
        out["mesh_rel_v"] = max(float(out.get("mesh_rel_v") or 0.0), 0.05)
    elif fault_inject == "ok_to_refused":
        out["status"] = "refused"
        out["refusal_class"] = "RefusalInjectedFault"
        out["exact_available"] = False
        out["grade"] = None
        out["volume"] = None
        out["area"] = None
        out["mesh_closed"] = False
        out["rel_v"] = 0.0
        out["rel_a"] = 0.0
        out["norm_rel_va"] = 0.0
    return out


def _build_sample_row(
    *,
    raw: Mapping[str, Any],
    run_tag: str,
    arm: str,
    pair_idx: int,
    warmup: bool,
    tier: str,
    case_id: str,
    run_mode: str,
    jobs: int,
    subprocess_per_case: bool,
    realize_cache: bool,
    stage_timing: bool,
    cargo_profile: str,
    binary_sha256: str,
    prov: ProvenanceInfo,
    loadavg_1m: float,
    free_mem_gb: float,
    arm_overrides: Mapping[str, Any] | None = None,
) -> dict[str, Any]:
    status = str(raw.get("status") or "error")
    exact_available = bool(raw.get("exact_available", False)) if status == "ok" else False
    raw_vol = raw.get("volume")
    raw_area = raw.get("area")
    vol = float(raw_vol) if isinstance(raw_vol, (int, float)) and not isinstance(raw_vol, bool) else None
    area = float(raw_area) if isinstance(raw_area, (int, float)) and not isinstance(raw_area, bool) else None
    rv, ra, tol, norm_va = _compute_va_metrics(case_id, status, vol, area)

    wall_ms = raw.get("wall_ms")
    if wall_ms is None and "elapsed_s" in raw:
        wall_ms = float(raw["elapsed_s"]) * 1000.0
    wall_ms_f = float(wall_ms) if isinstance(wall_ms, (int, float)) else 0.0

    mesh_rel_raw = raw.get("mesh_volume_rel_err", raw.get("mesh_rel_v", 0.0))
    mesh_rel_v = float(mesh_rel_raw) if isinstance(mesh_rel_raw, (int, float)) else 0.0
    if status != "ok":
        mesh_closed = False
    elif "mesh_closed" in raw:
        mesh_closed = bool(raw.get("mesh_closed"))
    elif "step_fixture" in raw:
        topo = raw.get("topology")
        mesh_closed = bool(topo.get("valid", False)) if isinstance(topo, Mapping) else False
    else:
        mesh_closed = False

    stages_raw = raw.get("stages_ms")
    stages_ms: dict[str, float] = (
        {str(k): float(v) for k, v in stages_raw.items()}
        if isinstance(stages_raw, Mapping)
        else {}
    )

    row: dict[str, Any] = {
        "schema": SCHEMA_VERSION,
        "run_tag": run_tag,
        "arm": arm,
        "pair_idx": pair_idx,
        "warmup": warmup,
        "tier": tier,
        "case_id": case_id,
        "stratum": str(raw.get("stratum") or case_stratum(case_id)),
        "run_mode": run_mode,
        "jobs": jobs,
        "subprocess_per_case": subprocess_per_case,
        "realize_cache": realize_cache,
        "stage_timing": stage_timing,
        "cargo_profile": cargo_profile,
        "git_sha": prov.git_sha,
        "git_dirty": prov.git_dirty,
        "binary_sha256": binary_sha256,
        "rustc_version": prov.rustc_version,
        "rustflags": prov.rustflags,
        "cargo_lock_sha256": prov.cargo_lock_sha256,
        "pyo3_python": prov.pyo3_python,
        "catalog_sha256": prov.catalog_sha256,
        "rayon_num_threads": prov.rayon_num_threads,
        "hw_fingerprint": prov.hw_fingerprint,
        "loadavg_1m": loadavg_1m,
        "free_mem_gb": free_mem_gb,
        "status": status,
        "exact_available": exact_available,
        "refusal_class": raw.get("refusal_class"),
        "grade": normalize_grade(raw.get("grade")),
        "volume": vol,
        "area": area,
        "rel_v": rv,
        "rel_a": ra,
        "case_tol": tol,
        "norm_rel_va": norm_va,
        "mesh_closed": mesh_closed,
        "mesh_rel_v": mesh_rel_v,
        "wall_ms": wall_ms_f,
        "cpu_user_ms": float(raw.get("cpu_user_ms", 0.0)),
        "cpu_sys_ms": float(raw.get("cpu_sys_ms", 0.0)),
        "peak_rss_bytes": int(raw.get("peak_rss_bytes", 0)),
        "stages_ms": stages_ms,
    }
    if arm_overrides:
        row.update(arm_overrides)
    return row


def percentile(values: Sequence[float], q: float) -> float:
    """Linear-interpolated percentile for q in [0.0, 100.0]."""
    if not values:
        return 0.0
    xs = sorted(float(v) for v in values)
    if len(xs) == 1:
        return xs[0]
    pos = (q / 100.0) * (len(xs) - 1)
    lo = int(math.floor(pos))
    hi = int(math.ceil(pos))
    if lo == hi:
        return xs[lo]
    frac = pos - lo
    return xs[lo] * (1.0 - frac) + xs[hi] * frac


def exact_wilcoxon_signed_rank_two_sided(diffs: Sequence[float]) -> float:
    """Exact two-sided Wilcoxon signed-rank p-value via integer-doubled rank DP."""
    nonzero = [float(d) for d in diffs if d != 0.0 and math.isfinite(d)]
    m = len(nonzero)
    if m == 0:
        return 1.0
    sorted_items = sorted((abs(d), d > 0.0) for d in nonzero)
    doubled_ranks: list[int] = []
    pos_flags: list[bool] = []
    idx = 0
    while idx < m:
        end = idx + 1
        while end < m and sorted_items[end][0] == sorted_items[idx][0]:
            end += 1
        # Average 1-based rank over [idx+1 .. end] multiplied by 2 is an exact integer.
        r2 = (idx + 1) + end
        for k in range(idx, end):
            doubled_ranks.append(r2)
            pos_flags.append(sorted_items[k][1])
        idx = end

    s_max = sum(doubled_ranks)
    w_pos = sum(r2 for r2, is_pos in zip(doubled_ranks, pos_flags) if is_pos)
    w_obs = min(w_pos, s_max - w_pos)

    ways = [0] * (s_max + 1)
    ways[0] = 1
    for w in doubled_ranks:
        for s in range(s_max, w - 1, -1):
            ways[s] += ways[s - w]

    tail = sum(ways[: w_obs + 1])
    return min(1.0, (2.0 * tail) / float(1 << m))


def paired_bootstrap_geomean_ci(
    case_log_ratios: Mapping[str, Sequence[float]],
    *,
    n_boot: int = DEFAULT_BOOTSTRAP_RESAMPLES,
    seed: int = DEFAULT_SEED,
) -> tuple[float, float, float]:
    """Return (geomean_speedup, ci_lo, ci_hi) from paired log-ratios."""
    case_lists = [list(v) for v in case_log_ratios.values() if v]
    if not case_lists:
        return 1.0, 1.0, 1.0
    case_means = [sum(vals) / len(vals) for vals in case_lists]
    geomean = math.exp(sum(case_means) / len(case_means))

    all_stratifiable = all(len(vals) >= 2 for vals in case_lists)
    flat_vals = [x for vals in case_lists for x in vals]
    if not all_stratifiable and len(flat_vals) < 2:
        return geomean, geomean, geomean

    rng = random.Random(seed)
    n_cases = len(case_lists)
    boots: list[float] = []
    if all_stratifiable:
        lengths = [len(vals) for vals in case_lists]
        for _ in range(n_boot):
            total_mean = 0.0
            for vals, k in zip(case_lists, lengths):
                total_mean += sum(rng.choices(vals, k=k)) / k
            boots.append(math.exp(total_mean / n_cases))
    else:
        n_flat = len(flat_vals)
        for _ in range(n_boot):
            boots.append(math.exp(sum(rng.choices(flat_vals, k=n_flat)) / n_flat))

    boots.sort()
    ci_lo = percentile(boots, 2.5)
    ci_hi = percentile(boots, 97.5)
    return geomean, ci_lo, ci_hi


def case_level_bootstrap_metrics(
    case_log_ratios: Mapping[str, Sequence[float]],
    *,
    n_boot: int = DEFAULT_BOOTSTRAP_RESAMPLES,
    seed: int = DEFAULT_SEED,
) -> tuple[float, float, float, float]:
    """Return (case_ci_lo, case_ci_hi, median_case_speedup, drop_top2_geomean_speedup)."""
    case_means = [sum(vals) / len(vals) for vals in case_log_ratios.values() if vals]
    if not case_means:
        return 1.0, 1.0, 1.0, 1.0

    case_speedups = [math.exp(m) for m in case_means]
    median_case_speedup = float(statistics.median(case_speedups))
    geomean = math.exp(sum(case_means) / len(case_means))

    n_cases = len(case_means)
    if n_cases >= 3:
        trimmed = sorted(case_means)[:-2]
        drop_top2_geomean_speedup = math.exp(sum(trimmed) / len(trimmed))
    else:
        drop_top2_geomean_speedup = 1.0

    if n_cases < 2:
        return geomean, geomean, median_case_speedup, drop_top2_geomean_speedup

    rng = random.Random(seed)
    boots = [math.exp(sum(rng.choices(case_means, k=n_cases)) / n_cases) for _ in range(n_boot)]
    boots.sort()
    return (
        percentile(boots, 2.5),
        percentile(boots, 97.5),
        median_case_speedup,
        drop_top2_geomean_speedup,
    )


def check_status_conservation(
    samples_a: Sequence[Mapping[str, Any]],
    samples_b: Sequence[Mapping[str, Any]],
) -> tuple[bool, int, dict[str, int]]:
    """Band-compare-style status conservation check across paired A and B samples."""
    by_key_a = {(r["case_id"], int(r["pair_idx"])): r for r in samples_a if not r.get("warmup")}
    by_key_b = {(r["case_id"], int(r["pair_idx"])): r for r in samples_b if not r.get("warmup")}
    ok_to_refused = 0
    counts = {"a_ok": 0, "b_ok": 0, "a_refused": 0, "b_refused": 0, "a_error": 0, "b_error": 0}
    for row in by_key_a.values():
        st = str(row.get("status") or "error")
        counts[f"a_{st}"] = counts.get(f"a_{st}", 0) + 1
    for row in by_key_b.values():
        st = str(row.get("status") or "error")
        counts[f"b_{st}"] = counts.get(f"b_{st}", 0) + 1
    for key, row_a in by_key_a.items():
        row_b = by_key_b.get(key)
        if row_b is None:
            continue
        if row_a.get("status") == "ok" and row_b.get("status") != "ok":
            ok_to_refused += 1
    conserved = ok_to_refused == 0 and counts["a_ok"] == counts["b_ok"]
    return conserved, ok_to_refused, counts


def _is_mesh_bad(row: Mapping[str, Any]) -> bool:
    if row.get("status") != "ok":
        return False
    if row.get("mesh_closed") is not True:
        return True
    mrv = row.get("mesh_rel_v")
    if not isinstance(mrv, (int, float)) or isinstance(mrv, bool) or not math.isfinite(float(mrv)):
        return True
    return float(mrv) > MESH_REL_VOL_TOL


def _is_grade_downgrade(row_a: Mapping[str, Any], row_b: Mapping[str, Any]) -> bool:
    if row_a.get("status") != "ok" or row_b.get("status") != "ok":
        return False
    rank_a = _grade_rank(row_a.get("grade"))
    rank_b = _grade_rank(row_b.get("grade"))
    if rank_a is None or rank_b is None:
        return True
    return rank_b < rank_a


def _pair_estimand_matches(samples_a: Sequence[Mapping[str, Any]], samples_b: Sequence[Mapping[str, Any]]) -> bool:
    if not samples_a or not samples_b:
        return False
    first_a = samples_a[0]
    first_b = samples_b[0]
    for field in ESTIMAND_MATCH_FIELDS:
        va = first_a.get(field)
        vb = first_b.get(field)
        if va != vb:
            return False
        if any(r.get(field) != va for r in samples_a) or any(r.get(field) != vb for r in samples_b):
            return False
    return True


def summarize_samples(
    samples: Sequence[Mapping[str, Any]],
    *,
    tier: str,
    run_mode: str,
    jobs: int,
    subprocess_per_case: bool,
    cargo_profile: str,
    realize_cache: bool,
    stage_timing: bool,
    binary_sha256_a: str,
    binary_sha256_b: str,
    samples_jsonl_path: str,
    prov: ProvenanceInfo,
    gen_gates_passed: bool,
    seed: int = DEFAULT_SEED,
    n_boot: int = DEFAULT_BOOTSTRAP_RESAMPLES,
    max_loadavg: float = DEFAULT_MAX_LOADAVG,
    estimand_match_override: bool | None = None,
) -> dict[str, Any]:
    """Compute the full ``brepbench_ab.bth.toml`` [result_schema] payload from sample rows."""
    measured = [r for r in samples if not bool(r.get("warmup", False))]
    samples_a = [r for r in measured if r.get("arm") == "A"]
    samples_b = [r for r in measured if r.get("arm") == "B"]

    by_case_a: dict[str, dict[int, Mapping[str, Any]]] = {}
    by_case_b: dict[str, dict[int, Mapping[str, Any]]] = {}
    for r in samples_a:
        by_case_a.setdefault(str(r["case_id"]), {})[int(r["pair_idx"])] = r
    for r in samples_b:
        by_case_b.setdefault(str(r["case_id"]), {})[int(r["pair_idx"])] = r

    all_cases = sorted(set(by_case_a) | set(by_case_b))
    case_log_ratios: dict[str, list[float]] = {}
    pair_log_ratios: dict[int, list[float]] = {}
    med_a_by_case: dict[str, float] = {}
    med_b_by_case: dict[str, float] = {}
    unit_max_norm: dict[str, float] = {}

    wrong_va_count = 0
    mesh_bad_count = 0
    grade_downgrades = 0
    ok_to_refused_count = 0
    pair_counts_per_case: list[int] = []

    for cid in all_cases:
        map_a = by_case_a.get(cid, {})
        map_b = by_case_b.get(cid, {})
        common_idxs = sorted(set(map_a) & set(map_b))
        pair_counts_per_case.append(len(common_idxs))

        case_max_norm = 0.0
        wall_a_list: list[float] = []
        wall_b_list: list[float] = []
        lr_list: list[float] = []
        tol = case_tolerance(cid)

        for idx in common_idxs:
            ra = map_a[idx]
            rb = map_b[idx]

            wa = max(float(ra.get("wall_ms", 0.0)), 1.0e-9)
            wb = max(float(rb.get("wall_ms", 0.0)), 1.0e-9)
            wall_a_list.append(wa)
            wall_b_list.append(wb)
            lr = math.log(wa / wb)
            lr_list.append(lr)
            pair_log_ratios.setdefault(idx, []).append(lr)

            pair_wrong_va = False
            for row in (ra, rb):
                nva = float(row.get("norm_rel_va", 0.0))
                if not math.isfinite(nva):
                    nva = 1.0e9
                case_max_norm = max(case_max_norm, nva)
                if row.get("status") == "ok":
                    if row.get("exact_available") is not True:
                        pair_wrong_va = True
                    if nva > 1.0:
                        pair_wrong_va = True
                if _is_mesh_bad(row):
                    mesh_bad_count += 1

            if ra.get("status") == "ok" and rb.get("status") == "ok":
                va = ra.get("volume")
                aa = ra.get("area")
                vb = rb.get("volume")
                ab = rb.get("area")
                if (
                    isinstance(va, (int, float))
                    and isinstance(aa, (int, float))
                    and isinstance(vb, (int, float))
                    and isinstance(ab, (int, float))
                ):
                    ab_norm = max(rel_err(float(vb), float(va)), rel_err(float(ab), float(aa))) / tol
                    case_max_norm = max(case_max_norm, ab_norm)
                    if ab_norm > 1.0:
                        pair_wrong_va = True

            if pair_wrong_va:
                wrong_va_count += 1
            if _is_grade_downgrade(ra, rb):
                grade_downgrades += 1
            if ra.get("status") == "ok" and rb.get("status") != "ok":
                ok_to_refused_count += 1

        if lr_list:
            case_log_ratios[cid] = lr_list
        if wall_a_list:
            med_a_by_case[cid] = statistics.median(wall_a_list)
        if wall_b_list:
            med_b_by_case[cid] = statistics.median(wall_b_list)
        unit_max_norm[cid] = case_max_norm

    ab_samples_n = min(pair_counts_per_case) if pair_counts_per_case else 0
    estimand_match = _pair_estimand_matches(samples_a, samples_b)
    if estimand_match_override is not None:
        estimand_match = estimand_match and bool(estimand_match_override)

    wall_a_all = [float(r.get("wall_ms", 0.0)) for r in samples_a]
    wall_b_all = [float(r.get("wall_ms", 0.0)) for r in samples_b]
    p50_a = percentile(wall_a_all, 50.0)
    p50_b = percentile(wall_b_all, 50.0)
    p95_a = percentile(wall_a_all, 95.0)
    p95_b = percentile(wall_b_all, 95.0)
    max_a = max(wall_a_all) if wall_a_all else 0.0
    max_b = max(wall_b_all) if wall_b_all else 0.0

    if estimand_match:
        geomean_speedup, geomean_ci_lo, geomean_ci_hi = paired_bootstrap_geomean_ci(
            case_log_ratios, n_boot=n_boot, seed=seed
        )
        (
            geomean_case_ci_lo,
            geomean_case_ci_hi,
            median_case_speedup,
            drop_top2_geomean_speedup,
        ) = case_level_bootstrap_metrics(case_log_ratios, n_boot=n_boot, seed=seed)
        sum_med_a = sum(med_a_by_case.values())
        sum_med_b = sum(med_b_by_case.values())
        amdahl_wall_speedup = sum_med_a / max(sum_med_b, 1.0e-9) if sum_med_a > 0.0 else 1.0
        p95_ratio = p95_b / max(p95_a, 1.0e-9) if p95_a > 0.0 else 1.0
        n_cases = len(case_log_ratios)
        if ab_samples_n >= 6 and n_cases >= 1:
            if n_cases >= 6:
                wilcoxon_input = [
                    sum(lrs) / len(lrs) for lrs in case_log_ratios.values() if lrs
                ]
            else:
                wilcoxon_input = [
                    sum(pair_log_ratios[idx]) / len(pair_log_ratios[idx])
                    for idx in sorted(pair_log_ratios)
                    if pair_log_ratios[idx]
                ]
            wilcoxon_applicable = True
            wilcoxon_p = exact_wilcoxon_signed_rank_two_sided(wilcoxon_input)
        else:
            wilcoxon_applicable = False
            wilcoxon_p = -1.0
    else:
        geomean_speedup = 1.0
        geomean_ci_lo = 1.0
        geomean_ci_hi = 1.0
        geomean_case_ci_lo = 1.0
        geomean_case_ci_hi = 1.0
        median_case_speedup = 1.0
        drop_top2_geomean_speedup = 1.0
        amdahl_wall_speedup = 1.0
        p95_ratio = 1.0
        wilcoxon_applicable = False
        wilcoxon_p = -1.0

    # [breakdown] 5 summary columns for max_norm_rel_va
    sorted_units = sorted(unit_max_norm.items(), key=lambda kv: (-kv[1], kv[0]))
    if sorted_units:
        worst_unit, max_norm_rel_va = sorted_units[0]
        second_norm = sorted_units[1][1] if len(sorted_units) >= 2 else 0.0
        median_norm = float(statistics.median(v for _, v in sorted_units))
        n_units = len(sorted_units)
        n_over = sum(1 for _, v in sorted_units if v > 1.0)
    else:
        worst_unit, max_norm_rel_va = "", 0.0
        second_norm, median_norm, n_units, n_over = 0.0, 0.0, 0, 0

    free_mem_vals = [float(r.get("free_mem_gb", 0.0)) for r in measured]
    free_mem_floor_gb = min(free_mem_vals) if free_mem_vals else 0.0

    loadavg_vals = [float(r.get("loadavg_1m", 0.0)) for r in measured]
    max_loadavg_1m = max(loadavg_vals) if loadavg_vals else 0.0
    median_loadavg_1m = float(statistics.median(loadavg_vals)) if loadavg_vals else 0.0
    effective_run_mode = (
        "contended"
        if (
            int(jobs) > 1
            or run_mode == "contended"
            or max_loadavg_1m > float(max_loadavg)
            or any(r.get("run_mode") == "contended" for r in measured)
        )
        else "uncontended"
    )

    per_case_med_s = [
        0.5 * (med_a_by_case[c] + med_b_by_case[c]) / 1000.0
        for c in all_cases
        if c in med_a_by_case and c in med_b_by_case
    ]
    median_case_s = float(statistics.median(per_case_med_s)) if per_case_med_s else 0.0

    return {
        "tier": tier,
        "run_mode": effective_run_mode,
        "jobs": int(jobs),
        "subprocess_per_case": bool(subprocess_per_case),
        "cargo_profile": cargo_profile,
        "git_sha": prov.git_sha,
        "git_dirty": bool(prov.git_dirty),
        "realize_cache": bool(realize_cache),
        "stage_timing": bool(stage_timing),
        "hw_fingerprint": prov.hw_fingerprint,
        "binary_sha256_a": binary_sha256_a,
        "binary_sha256_b": binary_sha256_b,
        "rustc_version": prov.rustc_version,
        "rustflags": prov.rustflags,
        "cargo_lock_sha256": prov.cargo_lock_sha256,
        "pyo3_python": prov.pyo3_python,
        "catalog_sha256": prov.catalog_sha256,
        "samples_jsonl_path": samples_jsonl_path,
        "geomean_speedup": float(geomean_speedup),
        "geomean_ci_lo": float(geomean_ci_lo),
        "geomean_ci_hi": float(geomean_ci_hi),
        "geomean_case_ci_lo": float(geomean_case_ci_lo),
        "geomean_case_ci_hi": float(geomean_case_ci_hi),
        "median_case_speedup": float(median_case_speedup),
        "drop_top2_geomean_speedup": float(drop_top2_geomean_speedup),
        "amdahl_wall_speedup": float(amdahl_wall_speedup),
        "wilcoxon_applicable": bool(wilcoxon_applicable),
        "wilcoxon_p": float(wilcoxon_p),
        "p50_wall_ms_a": float(p50_a),
        "p50_wall_ms_b": float(p50_b),
        "p95_wall_ms_a": float(p95_a),
        "p95_wall_ms_b": float(p95_b),
        "max_wall_ms_a": float(max_a),
        "max_wall_ms_b": float(max_b),
        "p95_ratio": float(p95_ratio),
        "wrong_va_count": int(wrong_va_count),
        "mesh_bad_count": int(mesh_bad_count),
        "grade_downgrades": int(grade_downgrades),
        "ok_to_refused_count": int(ok_to_refused_count),
        "max_norm_rel_va": float(max_norm_rel_va),
        "max_norm_rel_va__worst_unit": str(worst_unit),
        "max_norm_rel_va__second": float(second_norm),
        "max_norm_rel_va__median": float(median_norm),
        "max_norm_rel_va__n_units": int(n_units),
        "max_norm_rel_va__n_over": int(n_over),
        "free_mem_floor_gb": float(free_mem_floor_gb),
        "max_loadavg_1m": float(max_loadavg_1m),
        "median_loadavg_1m": float(median_loadavg_1m),
        "median_case_s": float(median_case_s),
        "estimand_match": bool(estimand_match),
        "ab_samples_n": int(ab_samples_n),
        "gen_gates_passed": bool(gen_gates_passed),
    }


def _write_result_json(result: Mapping[str, Any], out_dir: Path) -> None:
    result_path = out_dir / "result.json"
    result_json = json.dumps(result, indent=2, sort_keys=True) + "\n"
    result_path.write_text(result_json, encoding="utf-8")

    bth_results_env = os.environ.get("BTH_RESULTS_PATH", "").strip()
    if bth_results_env:
        bth_path = Path(bth_results_env)
        bth_path.parent.mkdir(parents=True, exist_ok=True)
        bth_path.write_text(result_json, encoding="utf-8")


def _resolve_summarize_git_provenance(
    rows: Sequence[Mapping[str, Any]],
    verify_clean_commit: str | None,
) -> tuple[str, bool]:
    """Resolve (git_sha, git_dirty) for --summarize-only, failing closed unless verified."""
    sample_shas = [str(r.get("git_sha") or "unknown") for r in rows]
    sample_sha = sample_shas[0] if sample_shas else "unknown"
    any_dirty_or_missing = any(
        (str(r.get("git_sha") or "unknown") == "unknown")
        or (not isinstance(r.get("git_dirty"), bool))
        or bool(r.get("git_dirty"))
        for r in rows
    )
    sample_dirty = True if (sample_sha == "unknown" or any_dirty_or_missing) else False

    if verify_clean_commit is None:
        return sample_sha, sample_dirty

    target = verify_clean_commit.strip()
    if not target:
        return sample_sha, True
    resolved = _git_output(["rev-parse", "--verify", f"{target}^{{commit}}"])
    head_sha = _git_output(["rev-parse", "HEAD"])
    status_out = _git_output(["status", "--porcelain"])
    if resolved and head_sha == resolved and status_out == "":
        return resolved, False
    return sample_sha, True


def _gate_entry_passed(entry: Any) -> bool:
    if entry is True:
        return True
    if isinstance(entry, Mapping):
        for key in ("passed", "gate3_passed", "gate5_passed", "ok"):
            if key in entry:
                return entry[key] is True
    return False


def _validate_gate_artifact(
    base_dir: Path,
    gate_name: str,
    rel_artifact: str,
) -> list[str]:
    reasons: list[str] = []
    art_path = (base_dir / rel_artifact).resolve()
    if base_dir not in art_path.parents:
        return [f"{gate_name}: artifact path escapes gen_gates_dir: {rel_artifact!r}"]
    if not art_path.is_file():
        return [f"{gate_name}: missing artifact file {rel_artifact!r}"]
    try:
        art = json.loads(art_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return [f"{gate_name}: unreadable artifact {rel_artifact!r}: {exc}"]
    if not isinstance(art, Mapping):
        return [f"{gate_name}: artifact {rel_artifact!r} must be a JSON object"]
    if not _gate_entry_passed(art):
        reasons.append(f"{gate_name}: artifact {rel_artifact!r} did not pass")
    if gate_name == "gate3_fresh_seed":
        if art.get("failed_probes", 0) != 0 or art.get("passed_probes", 1) <= 0:
            reasons.append(f"{gate_name}: artifact {rel_artifact!r} has failed or zero probes")
    elif gate_name == "gate4_step_external":
        if "is_external" in art and art.get("is_external") is not True:
            reasons.append(f"{gate_name}: artifact {rel_artifact!r} lacks external reader verification")
        if "external_readers_passed" in art and art.get("external_readers_passed") is not True:
            reasons.append(f"{gate_name}: external_readers_passed != true")
    elif gate_name == "gate5_parity_partition":
        if art.get("expect_cells_ok") is not True:
            reasons.append(f"{gate_name}: expect_cells_ok != true")
        settled = art.get("settled")
        if isinstance(settled, Mapping) and settled.get("wrong_va_count", 0) != 0:
            reasons.append(f"{gate_name}: settled wrong_va_count != 0")
    return reasons


def verify_gen_gates_dir(
    gen_gates_dir: Path,
    *,
    expected_git_sha: str | None = None,
    expected_hw_fingerprint: str | None = None,
    expected_binary_sha256_a: str | None = None,
    expected_binary_sha256_b: str | None = None,
    max_loadavg: float = DEFAULT_MAX_LOADAVG,
) -> tuple[bool, list[str]]:
    """Strictly verify §6 generalization gate artifacts from clean commit + low loadavg."""
    reasons: list[str] = []
    if not gen_gates_dir.is_dir():
        return False, [f"gen_gates_dir does not exist: {gen_gates_dir}"]
    base_dir = gen_gates_dir.resolve()
    summary_path = base_dir / "summary.json"
    if not summary_path.is_file():
        return False, [f"missing required summary manifest: {summary_path}"]
    try:
        summary = json.loads(summary_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return False, [f"invalid summary.json: {exc}"]
    if not isinstance(summary, Mapping):
        return False, ["summary.json must be a JSON object"]

    if summary.get("git_dirty") is not False:
        reasons.append(f"summary git_dirty={summary.get('git_dirty')!r} (must be false)")
    summary_sha = summary.get("git_sha")
    if not isinstance(summary_sha, str) or not summary_sha.strip() or summary_sha == "unknown":
        reasons.append(f"summary git_sha invalid: {summary_sha!r}")
    elif expected_git_sha and expected_git_sha != "unknown" and summary_sha != expected_git_sha:
        reasons.append(f"summary git_sha {summary_sha!r} != run git_sha {expected_git_sha!r}")

    if summary.get("run_mode") != "uncontended":
        reasons.append(f"summary run_mode={summary.get('run_mode')!r} (must be 'uncontended')")

    load_raw = summary.get("max_loadavg_1m", summary.get("loadavg_1m"))
    if (
        not isinstance(load_raw, (int, float))
        or isinstance(load_raw, bool)
        or not math.isfinite(float(load_raw))
    ):
        reasons.append(f"summary missing finite max_loadavg_1m/loadavg_1m: {load_raw!r}")
    elif float(load_raw) > float(max_loadavg):
        reasons.append(f"summary loadavg {float(load_raw):.2f} > max_loadavg {float(max_loadavg):.2f}")

    if expected_hw_fingerprint and summary.get("hw_fingerprint"):
        if summary.get("hw_fingerprint") != expected_hw_fingerprint:
            reasons.append("summary hw_fingerprint mismatch")
    if expected_binary_sha256_a and summary.get("binary_sha256_a"):
        if summary.get("binary_sha256_a") != expected_binary_sha256_a:
            reasons.append("summary binary_sha256_a mismatch")
    if expected_binary_sha256_b and summary.get("binary_sha256_b"):
        if summary.get("binary_sha256_b") != expected_binary_sha256_b:
            reasons.append("summary binary_sha256_b mismatch")

    if not (summary.get("passed") is True or summary.get("gen_gates_passed") is True):
        reasons.append("summary passed/gen_gates_passed != true")

    gates = summary.get("gates")
    if not isinstance(gates, Mapping):
        reasons.append("summary missing 'gates' table")
    else:
        for gname in REQUIRED_GEN_GATES:
            if gname not in gates:
                reasons.append(f"summary missing required gate {gname!r}")
                continue
            entry = gates[gname]
            if not _gate_entry_passed(entry):
                reasons.append(f"gate {gname!r} failed")
            if isinstance(entry, Mapping) and entry.get("artifact") is not None:
                reasons.extend(_validate_gate_artifact(base_dir, gname, str(entry["artifact"])))

    for fname, gname in (("gate3.json", "gate3_fresh_seed"), ("gate5.json", "gate5_parity_partition")):
        cand = base_dir / fname
        if cand.is_file():
            reasons.extend(_validate_gate_artifact(base_dir, gname, fname))

    return len(reasons) == 0, reasons


def _resolve_artifact_backed_gen_gates(
    result: dict[str, Any],
    *,
    gen_gates_dir: Path | None,
    prov: ProvenanceInfo,
    binary_sha256_a: str,
    binary_sha256_b: str,
    max_loadavg: float,
) -> None:
    if gen_gates_dir is None:
        return
    ok, reasons = verify_gen_gates_dir(
        gen_gates_dir,
        expected_git_sha=prov.git_sha,
        expected_hw_fingerprint=prov.hw_fingerprint,
        expected_binary_sha256_a=binary_sha256_a,
        expected_binary_sha256_b=binary_sha256_b,
        max_loadavg=max_loadavg,
    )
    run_clean = not prov.git_dirty and prov.git_sha != "unknown"
    run_low_load = (
        result.get("run_mode") == "uncontended"
        and float(result.get("max_loadavg_1m", 0.0)) <= float(max_loadavg)
    )
    if not run_clean:
        reasons.append("A/B run git tree is dirty or git_sha unknown")
    if not run_low_load:
        reasons.append("A/B run is contended or max_loadavg_1m exceeds threshold")
    if ok and run_clean and run_low_load:
        result["gen_gates_passed"] = True
    else:
        result["gen_gates_passed"] = False
        for msg in reasons:
            print(f"gen-gates-dir check failed: {msg}", file=sys.stderr)


def summarize_only_ab(
    samples_jsonl: Path,
    *,
    out_dir: Path,
    allow_tmp_out: bool = False,
    tier: str | None = None,
    jobs: int | None = None,
    gen_gates_passed: bool = False,
    gen_gates_dir: Path | None = None,
    seed: int = DEFAULT_SEED,
    verify_clean_commit: str | None = None,
    n_boot: int = DEFAULT_BOOTSTRAP_RESAMPLES,
    max_loadavg: float = DEFAULT_MAX_LOADAVG,
) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    """Recompute result.json from an existing look.bth.bench.v1 samples.jsonl."""
    if max_loadavg <= 0.0:
        raise ValueError(f"--max-loadavg must be > 0, got {max_loadavg}")
    validate_out_dir(out_dir, allow_tmp_out=allow_tmp_out)
    if not samples_jsonl.is_file():
        raise FileNotFoundError(f"--summarize-only file not found at {samples_jsonl}")

    all_rows: list[dict[str, Any]] = []
    for lineno, line in enumerate(samples_jsonl.read_text(encoding="utf-8").splitlines(), start=1):
        stripped = line.strip()
        if not stripped:
            continue
        row = json.loads(stripped)
        if not isinstance(row, dict):
            raise ValueError(f"{samples_jsonl}:{lineno}: expected JSON object row")
        schema = row.get("schema")
        if schema is not None and schema != SCHEMA_VERSION:
            raise ValueError(f"{samples_jsonl}:{lineno}: unsupported schema {schema!r}")
        all_rows.append(row)
    if not all_rows:
        raise ValueError(f"--summarize-only file {samples_jsonl} contains no sample rows")

    measured = [r for r in all_rows if not bool(r.get("warmup", False))]
    ref_rows = measured if measured else all_rows
    samples_a = [r for r in ref_rows if r.get("arm") == "A"]
    samples_b = [r for r in ref_rows if r.get("arm") == "B"]
    ref_a = samples_a[0] if samples_a else ref_rows[0]
    ref_b = samples_b[0] if samples_b else ref_rows[0]

    git_sha, git_dirty = _resolve_summarize_git_provenance(ref_rows, verify_clean_commit)
    prov = ProvenanceInfo(
        git_sha=git_sha,
        git_dirty=git_dirty,
        rustc_version=str(ref_a.get("rustc_version") or "unknown"),
        rustflags=str(ref_a.get("rustflags") or ""),
        cargo_lock_sha256=str(ref_a.get("cargo_lock_sha256") or ""),
        pyo3_python=str(ref_a.get("pyo3_python") or ""),
        catalog_sha256=str(ref_a.get("catalog_sha256") or ""),
        hw_fingerprint=str(ref_a.get("hw_fingerprint") or ""),
        rayon_num_threads=int(ref_a.get("rayon_num_threads") or 1),
    )

    resolved_tier = str(tier if tier is not None else (ref_a.get("tier") or "0"))
    resolved_jobs = int(jobs if jobs is not None else (ref_a.get("jobs") or 1))
    resolved_run_mode = str(ref_a.get("run_mode") or ("uncontended" if resolved_jobs == 1 else "contended"))
    resolved_subproc = bool(ref_a.get("subprocess_per_case", True))
    resolved_rcache = bool(ref_a.get("realize_cache", True))
    resolved_timing = bool(ref_a.get("stage_timing", False))

    prof_a = str(ref_a.get("cargo_profile") or "release")
    prof_b = str(ref_b.get("cargo_profile") or prof_a)
    if prof_a == "quick" or prof_b == "quick":
        suite_profile = "quick"
    elif prof_a == "debug" or prof_b == "debug":
        suite_profile = "debug"
    else:
        suite_profile = prof_a

    out_dir.mkdir(parents=True, exist_ok=True)
    out_samples = out_dir / "samples.jsonl"
    if samples_jsonl.resolve() != out_samples.resolve():
        shutil.copyfile(samples_jsonl, out_samples)

    bin_sha_a = str(ref_a.get("binary_sha256") or "")
    bin_sha_b = str(ref_b.get("binary_sha256") or "")
    result = summarize_samples(
        all_rows,
        tier=resolved_tier,
        run_mode=resolved_run_mode,
        jobs=resolved_jobs,
        subprocess_per_case=resolved_subproc,
        cargo_profile=suite_profile,
        realize_cache=resolved_rcache,
        stage_timing=resolved_timing,
        binary_sha256_a=bin_sha_a,
        binary_sha256_b=bin_sha_b,
        samples_jsonl_path=format_samples_jsonl_path(out_samples),
        prov=prov,
        gen_gates_passed=False if gen_gates_dir is not None else gen_gates_passed,
        seed=seed,
        n_boot=n_boot,
        max_loadavg=max_loadavg,
    )
    _resolve_artifact_backed_gen_gates(
        result,
        gen_gates_dir=gen_gates_dir,
        prov=prov,
        binary_sha256_a=bin_sha_a,
        binary_sha256_b=bin_sha_b,
        max_loadavg=max_loadavg,
    )
    _write_result_json(result, out_dir)
    return result, all_rows


def run_ab(
    *,
    tier: str = "0",
    jobs: int = 1,
    subprocess_per_case: bool = True,
    stage_timing: bool = False,
    realize_cache: bool = True,
    interleave: bool = True,
    pairs: int | None = None,
    so_a: Path | None = None,
    so_b: Path | None = None,
    out_dir: Path,
    allow_tmp_out: bool = False,
    cases: Sequence[str] | None = None,
    manifest: Path | None = None,
    requested_cargo_profile: str | None = None,
    gen_gates_passed: bool = False,
    gen_gates_dir: Path | None = None,
    case_timeout: float = 900.0,
    seed: int = DEFAULT_SEED,
    fault_inject: str = "none",
    run_tag: str | None = None,
    case_runner: CaseRunnerFn | None = None,
    provenance: ProvenanceInfo | None = None,
    arm_a_overrides: Mapping[str, Any] | None = None,
    arm_b_overrides: Mapping[str, Any] | None = None,
    n_boot: int = DEFAULT_BOOTSTRAP_RESAMPLES,
    max_loadavg: float = DEFAULT_MAX_LOADAVG,
    rustc_bin: Path | None = None,
) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    """Execute paired interleaved A/B benchmark and write samples.jsonl + result.json."""
    if jobs < 1:
        raise ValueError(f"--jobs must be >= 1, got {jobs}")
    if max_loadavg <= 0.0:
        raise ValueError(f"--max-loadavg must be > 0, got {max_loadavg}")
    resolved_pairs = DEFAULT_PAIRS_BY_TIER[tier] if pairs is None else int(pairs)
    if resolved_pairs < 1:
        raise ValueError(f"--pairs must be >= 1, got {resolved_pairs}")

    validate_out_dir(out_dir, allow_tmp_out=allow_tmp_out)
    for label, so_path in (("--so-a", so_a), ("--so-b", so_b)):
        if so_path is not None and case_runner is None and not so_path.is_file():
            raise FileNotFoundError(f"{label} binary not found at {so_path}")

    suite_profile, prof_a, prof_b = resolve_cargo_profiles(requested_cargo_profile, so_a, so_b)
    selected_cases = resolve_cases(tier, cases, manifest)
    if not selected_cases:
        raise ValueError("No benchmark cases selected")

    prov = provenance if provenance is not None else collect_provenance(rustc_bin=rustc_bin)
    bin_sha_a = _sha256_file(so_a)
    bin_sha_b = _sha256_file(so_b)
    tag = run_tag or out_dir.name

    child_env = os.environ.copy()
    if stage_timing:
        child_env["LOOK_STAGE_TIMING"] = "1"
    else:
        child_env.pop("LOOK_STAGE_TIMING", None)
    if realize_cache:
        child_env.pop("LOOK_NO_REALIZE_CACHE", None)
    else:
        child_env["LOOK_NO_REALIZE_CACHE"] = "1"

    runner_fn = case_runner or (
        _invoke_case_subprocess if subprocess_per_case else _invoke_case_inprocess
    )

    def _run_one(
        case_id: str,
        arm: str,
        so_path: Path | None,
        pair_idx: int,
        warmup: bool,
    ) -> dict[str, Any]:
        loadavg_1m, free_mem_gb = sample_host_metrics()
        sample_run_mode = "contended" if (jobs > 1 or loadavg_1m > max_loadavg) else "uncontended"
        raw = runner_fn(case_id, arm, so_path, dict(child_env), case_timeout)
        arm_prof = prof_a if arm == "A" else prof_b
        bin_sha = bin_sha_a if arm == "A" else bin_sha_b
        overrides = arm_a_overrides if arm == "A" else arm_b_overrides
        row = _build_sample_row(
            raw=raw,
            run_tag=tag,
            arm=arm,
            pair_idx=pair_idx,
            warmup=warmup,
            tier=tier,
            case_id=case_id,
            run_mode=sample_run_mode,
            jobs=jobs,
            subprocess_per_case=subprocess_per_case,
            realize_cache=realize_cache,
            stage_timing=stage_timing,
            cargo_profile=arm_prof,
            binary_sha256=bin_sha,
            prov=prov,
            loadavg_1m=loadavg_1m,
            free_mem_gb=free_mem_gb,
            arm_overrides=overrides,
        )
        return _apply_fault_injection(row, fault_inject)

    def _run_case_schedule(case_id: str) -> list[dict[str, Any]]:
        rows: list[dict[str, Any]] = []
        # 1 unmeasured warmup per arm per case, strictly excluded from statistics.
        rows.append(_run_one(case_id, "A", so_a, -1, True))
        rows.append(_run_one(case_id, "B", so_b, -1, True))
        for pair_idx in range(resolved_pairs):
            order = (("B", so_b), ("A", so_a)) if (interleave and pair_idx % 2 == 1) else (("A", so_a), ("B", so_b))
            for arm, so_path in order:
                rows.append(_run_one(case_id, arm, so_path, pair_idx, False))
        return rows

    all_rows: list[dict[str, Any]] = []
    if jobs == 1:
        for cid in selected_cases:
            all_rows.extend(_run_case_schedule(cid))
    else:
        import concurrent.futures

        with concurrent.futures.ThreadPoolExecutor(max_workers=jobs) as pool:
            for case_rows in pool.map(_run_case_schedule, selected_cases):
                all_rows.extend(case_rows)

    out_dir.mkdir(parents=True, exist_ok=True)
    samples_path = out_dir / "samples.jsonl"
    result_path = out_dir / "result.json"

    with samples_path.open("w", encoding="utf-8") as fh:
        for row in all_rows:
            fh.write(json.dumps(row, sort_keys=True, separators=(",", ":")) + "\n")

    profile_consistent = prof_a == prof_b
    any_contended = jobs > 1 or any(
        r.get("run_mode") == "contended" for r in all_rows if not bool(r.get("warmup", False))
    )
    result = summarize_samples(
        all_rows,
        tier=tier,
        run_mode="contended" if any_contended else "uncontended",
        jobs=jobs,
        subprocess_per_case=subprocess_per_case,
        cargo_profile=suite_profile,
        realize_cache=realize_cache,
        stage_timing=stage_timing,
        binary_sha256_a=bin_sha_a,
        binary_sha256_b=bin_sha_b,
        samples_jsonl_path=format_samples_jsonl_path(samples_path),
        prov=prov,
        gen_gates_passed=False if gen_gates_dir is not None else gen_gates_passed,
        seed=seed,
        n_boot=n_boot,
        max_loadavg=max_loadavg,
        estimand_match_override=profile_consistent,
    )
    _resolve_artifact_backed_gen_gates(
        result,
        gen_gates_dir=gen_gates_dir,
        prov=prov,
        binary_sha256_a=bin_sha_a,
        binary_sha256_b=bin_sha_b,
        max_loadavg=max_loadavg,
    )

    _write_result_json(result, out_dir)
    return result, all_rows


def build_arg_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(
        description="Bathos-backed paired interleaved A/B benchmark harness for BRepBench"
    )
    ap.add_argument("--tier", choices=("0", "1a", "1b", "2"), default=None)
    ap.add_argument("--jobs", type=int, default=None)
    ap.add_argument(
        "--subprocess-per-case",
        action=argparse.BooleanOptionalAction,
        default=True,
        help="Execute each case sample in an isolated subprocess (default: True)",
    )
    ap.add_argument(
        "--timing",
        action="store_true",
        default=False,
        help="Enable LOOK_STAGE_TIMING=1 stage-breakdown capture",
    )
    ap.add_argument(
        "--no-realize-cache",
        action="store_true",
        default=False,
        help="Disable intra-case REALIZE_CACHE via LOOK_NO_REALIZE_CACHE=1",
    )
    ap.add_argument(
        "--interleave",
        action=argparse.BooleanOptionalAction,
        default=True,
        help="Alternate A,B on even pairs and B,A on odd pairs after 1 warmup/arm (default: True)",
    )
    ap.add_argument("--pairs", type=int, default=None)
    ap.add_argument("--so-a", type=Path, default=None)
    ap.add_argument("--so-b", type=Path, default=None)
    ap.add_argument("--out-dir", type=Path, required=True)
    ap.add_argument("--allow-tmp-out", action="store_true", default=False)
    ap.add_argument("--cases", nargs="+", default=None)
    ap.add_argument("--manifest", type=Path, default=None)
    ap.add_argument(
        "--cargo-profile",
        choices=("release", "quick"),
        default=None,
        help="Cargo build profile (default: release; never claims release for target/quick)",
    )
    ap.add_argument(
        "--gen-gates-passed",
        action=argparse.BooleanOptionalAction,
        default=None,
        help="Require --gen-gates-dir; explicitly enable or disable artifact-backed gate flag",
    )
    ap.add_argument(
        "--gen-gates-dir",
        type=Path,
        default=None,
        help="Directory with §6 generalization gate artifacts (summary.json + gate3/gate5 JSONs)",
    )
    ap.add_argument("--case-timeout", type=float, default=900.0)
    ap.add_argument("--seed", type=int, default=DEFAULT_SEED)
    ap.add_argument("--fault-inject", choices=FAULT_CHOICES, default="none")
    ap.add_argument("--run-tag", default=None)
    ap.add_argument(
        "--summarize-only",
        type=Path,
        default=None,
        help="Recompute result.json from an existing look.bth.bench.v1 samples.jsonl",
    )
    ap.add_argument(
        "--verify-clean-commit",
        default=None,
        help="With --summarize-only, allow git_dirty=False only if HEAD == SHA and git status is clean",
    )
    ap.add_argument(
        "--max-loadavg",
        type=float,
        default=DEFAULT_MAX_LOADAVG,
        help="1-minute loadavg threshold above which run_mode is marked contended (default: 4.0)",
    )
    ap.add_argument(
        "--rustc-bin",
        type=Path,
        default=None,
        help="Explicit path to rustc binary for `rustc -Vv` provenance capture",
    )
    return ap


def main(argv: Sequence[str] | None = None) -> int:
    ap = build_arg_parser()
    args = ap.parse_args(argv)
    try:
        if args.gen_gates_passed is True and args.gen_gates_dir is None:
            raise ValueError(
                "--gen-gates-passed requires --gen-gates-dir so gen_gates_passed=true is strictly artifact-backed"
            )
        effective_gen_dir = None if args.gen_gates_passed is False else args.gen_gates_dir
        effective_gen_flag = False if args.gen_gates_passed is False else bool(args.gen_gates_dir)
        if args.summarize_only is not None:
            result, _ = summarize_only_ab(
                args.summarize_only,
                out_dir=args.out_dir,
                allow_tmp_out=args.allow_tmp_out,
                tier=args.tier,
                jobs=args.jobs,
                gen_gates_passed=effective_gen_flag,
                gen_gates_dir=effective_gen_dir,
                seed=args.seed,
                verify_clean_commit=args.verify_clean_commit,
                max_loadavg=args.max_loadavg,
            )
        else:
            result, _ = run_ab(
                tier=args.tier or "0",
                jobs=args.jobs if args.jobs is not None else 1,
                subprocess_per_case=args.subprocess_per_case,
                stage_timing=args.timing,
                realize_cache=not args.no_realize_cache,
                interleave=args.interleave,
                pairs=args.pairs,
                so_a=args.so_a,
                so_b=args.so_b,
                out_dir=args.out_dir,
                allow_tmp_out=args.allow_tmp_out,
                cases=args.cases,
                manifest=args.manifest,
                requested_cargo_profile=args.cargo_profile,
                gen_gates_passed=effective_gen_flag,
                gen_gates_dir=effective_gen_dir,
                case_timeout=args.case_timeout,
                seed=args.seed,
                fault_inject=args.fault_inject,
                run_tag=args.run_tag,
                max_loadavg=args.max_loadavg,
                rustc_bin=args.rustc_bin,
            )
    except (ValueError, FileNotFoundError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    print(json.dumps(result, sort_keys=True, separators=(",", ":")))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
