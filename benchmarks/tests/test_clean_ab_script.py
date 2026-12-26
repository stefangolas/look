from __future__ import annotations

import os
import shutil
import stat
import subprocess
from pathlib import Path

import pytest


REPO_ROOT = Path(__file__).resolve().parents[2]
PREPARE_SCRIPT = REPO_ROOT / "scripts" / "prepare_clean_ab_clone.sh"
RUNNER_SCRIPT = REPO_ROOT / "scripts" / "run_clean_ab_titanix.sh"


def _run(
    cmd: list[str],
    *,
    cwd: Path | None = None,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    merged_env = os.environ.copy()
    if env:
        merged_env.update(env)
    return subprocess.run(
        cmd,
        cwd=str(cwd) if cwd else None,
        env=merged_env,
        capture_output=True,
        text=True,
        check=False,
    )


def _git(repo: Path, *args: str) -> str:
    proc = _run(["git", "-C", str(repo), *args])
    assert proc.returncode == 0, f"git {' '.join(args)} failed: {proc.stderr}"
    return proc.stdout.strip()


def _make_source_repo_with_bundle(tmp_path: Path) -> tuple[Path, Path, str, str]:
    src = tmp_path / "src_repo"
    (src / "scripts").mkdir(parents=True)
    for script in (PREPARE_SCRIPT, RUNNER_SCRIPT):
        dst = src / "scripts" / script.name
        shutil.copy2(script, dst)
        dst.chmod(dst.stat().st_mode | stat.S_IXUSR)

    (src / "README.md").write_text("clean ab test v1\n", encoding="utf-8")
    _git(src, "init", "-q")
    _git(src, "config", "user.email", "test@example.com")
    _git(src, "config", "user.name", "Test User")
    _git(src, "config", "commit.gpgsign", "false")
    _git(src, "add", "-A")
    _git(src, "commit", "-qm", "commit A")
    sha_a = _git(src, "rev-parse", "HEAD")

    (src / "README.md").write_text("clean ab test v2\n", encoding="utf-8")
    _git(src, "add", "README.md")
    _git(src, "commit", "-qm", "commit B")
    sha_b = _git(src, "rev-parse", "HEAD")

    bundle = tmp_path / "look.bundle"
    _git(src, "bundle", "create", str(bundle), "HEAD")
    return src, bundle, sha_a, sha_b


def _make_dummy_rustc(tmp_path: Path) -> Path:
    fake_rustc = tmp_path / "fake_rustc"
    fake_rustc.write_text("#!/usr/bin/env bash\necho 'rustc 1.85.0'\n", encoding="utf-8")
    fake_rustc.chmod(0o755)
    return fake_rustc


def test_clean_ab_scripts_bash_syntax_and_invariants() -> None:
    for script in (PREPARE_SCRIPT, RUNNER_SCRIPT):
        assert script.is_file()
        assert os.access(script, os.X_OK), f"{script} must be executable"
        proc = _run(["bash", "-n", str(script)])
        assert proc.returncode == 0, proc.stderr

    runner_src = RUNNER_SCRIPT.read_text(encoding="utf-8")
    prepare_src = PREPARE_SCRIPT.read_text(encoding="utf-8")
    assert 'MAX_LOADAVG="4.0"' in runner_src
    assert '"--gen-gates-dir" "$GEN_GATES_DIR"' in runner_src
    assert '"--gen-gates-passed"' in runner_src
    assert "summary.json" in runner_src
    assert "/tmp/wt-bathos" in runner_src
    assert "/tmp/wt-bathos" in prepare_src
    assert "--gen-gates-passed" not in prepare_src
    assert "summary.json" not in prepare_src


def test_prepare_clean_ab_clone_from_bundle_and_verify(tmp_path: Path) -> None:
    _, bundle, sha_a, sha_b = _make_source_repo_with_bundle(tmp_path)
    dest = tmp_path / "look-clean-ab"

    # Prepare clean clone at ancestor sha_a from bundle
    res_a = _run(
        [
            "bash",
            str(PREPARE_SCRIPT),
            "--bundle",
            str(bundle),
            "--sha",
            sha_a,
            "--dest",
            str(dest),
        ]
    )
    assert res_a.returncode == 0, res_a.stderr
    assert _git(dest, "rev-parse", "HEAD") == sha_a
    assert _git(dest, "status", "--porcelain") == ""

    # Repeat invocation + --verify-only pass idempotently
    res_verify = _run(
        [
            "bash",
            str(PREPARE_SCRIPT),
            "--sha",
            sha_a,
            "--dest",
            str(dest),
            "--verify-only",
        ]
    )
    assert res_verify.returncode == 0, res_verify.stderr

    # Runner --bundle delegates cleanly into a prepared destination
    fake_rustc = _make_dummy_rustc(tmp_path)
    dest2 = tmp_path / "look-clean-ab-runner"
    dry = _run(
        [
            "bash",
            str(RUNNER_SCRIPT),
            "--bundle",
            str(bundle),
            "--expected-sha",
            sha_b,
            "--clean-clone-dir",
            str(dest2),
            "--so-a",
            str(tmp_path / "a.so"),
            "--so-b",
            str(tmp_path / "b.so"),
            "--out-dir",
            "outputs/bench/test_ab",
            "--dry-run",
        ],
        cwd=REPO_ROOT,
        env={"RUSTC_BIN": str(fake_rustc)},
    )
    assert dry.returncode == 0, dry.stderr
    assert f"git_sha={sha_b} clean=true" in dry.stdout
    assert "max_loadavg=4.0" in dry.stdout
    assert _git(dest2, "rev-parse", "HEAD") == sha_b
    assert _git(dest2, "status", "--porcelain") == ""


def test_prepare_clean_ab_clone_sha_mismatch_rejected(tmp_path: Path) -> None:
    _, bundle, sha_a, sha_b = _make_source_repo_with_bundle(tmp_path)
    missing_sha = "0" * 40
    assert missing_sha not in (sha_a, sha_b)

    dest_missing = tmp_path / "missing-sha-clone"
    res_missing = _run(
        [
            "bash",
            str(PREPARE_SCRIPT),
            "--bundle",
            str(bundle),
            "--sha",
            missing_sha,
            "--dest",
            str(dest_missing),
        ]
    )
    assert res_missing.returncode == 2
    assert "not found in bundle" in res_missing.stderr
    assert not dest_missing.exists()

    # Non-40-char SHA rejected
    res_short = _run(
        [
            "bash",
            str(PREPARE_SCRIPT),
            "--bundle",
            str(bundle),
            "--sha",
            sha_a[:12],
            "--dest",
            str(tmp_path / "short-sha-clone"),
        ]
    )
    assert res_short.returncode == 2
    assert "40-char hexadecimal" in res_short.stderr

    # Existing clone at sha_a fails when sha_b is requested
    dest = tmp_path / "look-clean-ab"
    assert (
        _run(
            [
                "bash",
                str(PREPARE_SCRIPT),
                "--bundle",
                str(bundle),
                "--sha",
                sha_a,
                "--dest",
                str(dest),
            ]
        ).returncode
        == 0
    )
    mismatch = _run(
        [
            "bash",
            str(PREPARE_SCRIPT),
            "--bundle",
            str(bundle),
            "--sha",
            sha_b,
            "--dest",
            str(dest),
        ]
    )
    assert mismatch.returncode == 2
    assert "SHA mismatch" in mismatch.stderr

    # Runner --expected-sha mismatch inside clean clone also fails
    fake_rustc = _make_dummy_rustc(tmp_path)
    runner_mismatch = _run(
        [
            "bash",
            str(dest / "scripts" / "run_clean_ab_titanix.sh"),
            "--expected-sha",
            sha_b,
            "--so-a",
            str(tmp_path / "a.so"),
            "--so-b",
            str(tmp_path / "b.so"),
            "--out-dir",
            "outputs/bench/test_ab",
            "--dry-run",
        ],
        env={"RUSTC_BIN": str(fake_rustc)},
    )
    assert runner_mismatch.returncode == 2
    assert "does not match --expected-sha" in runner_mismatch.stderr


def test_prepare_clean_ab_clone_dirty_tree_rejected_and_recreate_recovers(
    tmp_path: Path,
) -> None:
    _, bundle, sha_a, sha_b = _make_source_repo_with_bundle(tmp_path)
    dest = tmp_path / "look-clean-ab"
    assert (
        _run(
            [
                "bash",
                str(PREPARE_SCRIPT),
                "--bundle",
                str(bundle),
                "--sha",
                sha_a,
                "--dest",
                str(dest),
            ]
        ).returncode
        == 0
    )

    # Dirty both tracked and untracked state
    (dest / "README.md").write_text("dirty edit\n", encoding="utf-8")
    (dest / "untracked.txt").write_text("scratch\n", encoding="utf-8")

    dirty_verify = _run(
        [
            "bash",
            str(PREPARE_SCRIPT),
            "--sha",
            sha_a,
            "--dest",
            str(dest),
            "--verify-only",
        ]
    )
    assert dirty_verify.returncode == 2
    assert "dirty" in dirty_verify.stderr

    dirty_prepare = _run(
        [
            "bash",
            str(PREPARE_SCRIPT),
            "--bundle",
            str(bundle),
            "--sha",
            sha_a,
            "--dest",
            str(dest),
        ]
    )
    assert dirty_prepare.returncode == 2
    assert "dirty" in dirty_prepare.stderr

    fake_rustc = _make_dummy_rustc(tmp_path)
    dirty_runner = _run(
        [
            "bash",
            str(dest / "scripts" / "run_clean_ab_titanix.sh"),
            "--expected-sha",
            sha_a,
            "--so-a",
            str(tmp_path / "a.so"),
            "--so-b",
            str(tmp_path / "b.so"),
            "--out-dir",
            "outputs/bench/test_ab",
            "--dry-run",
        ],
        env={"RUSTC_BIN": str(fake_rustc)},
    )
    assert dirty_runner.returncode == 2
    assert "dirty" in dirty_runner.stderr

    # Explicit --recreate replaces dirty checkout cleanly at sha_b
    recreated = _run(
        [
            "bash",
            str(PREPARE_SCRIPT),
            "--bundle",
            str(bundle),
            "--sha",
            sha_b,
            "--dest",
            str(dest),
            "--recreate",
        ]
    )
    assert recreated.returncode == 0, recreated.stderr
    assert _git(dest, "rev-parse", "HEAD") == sha_b
    assert _git(dest, "status", "--porcelain") == ""


@pytest.mark.parametrize(
    "forbidden_dest",
    [
        "/tmp/wt-bathos",
        "/tmp/wt-bathos/",
        "/tmp/wt-bathos/sub",
        "/tmp",
        "/",
    ],
)
def test_prepare_clean_ab_clone_refuses_wt_bathos_and_unsafe_paths(
    tmp_path: Path, forbidden_dest: str
) -> None:
    _, bundle, sha_a, _ = _make_source_repo_with_bundle(tmp_path)
    for extra in ([], ["--recreate"]):
        res = _run(
            [
                "bash",
                str(PREPARE_SCRIPT),
                "--bundle",
                str(bundle),
                "--sha",
                sha_a,
                "--dest",
                forbidden_dest,
                *extra,
            ]
        )
        assert res.returncode == 2
        assert "refusing" in res.stderr
