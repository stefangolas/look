"""BO sweep: composed battery at merged HEAD, then the 40-row census on PASS.

Battery: cargo check (both crates, all targets) + every wave suite together
(bo010/020/030/040/050/060 + the BC pins). On PASS: the 40-row census at the
120s owner cap (mono 2 runs for determinism), prefix BO-SWEEP, fresh pyd from
HEAD (the staged pyds predate the construction wave).
"""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(r"C:\Users\stefa\look")
LOG = REPO / "loop" / "bo_sweep.log"


def log(msg):
    stamp = time.strftime("%H:%M:%S")
    line = f"[{stamp}] {msg}"
    print(line, flush=True)
    with open(LOG, "a", encoding="utf-8") as fh:
        fh.write(line + "\n")


def run(cmd, timeout=7200):
    env = dict(os.environ)
    env["PATH"] = str(REPO / "loop" / "cargoq") + os.pathsep + env.get("PATH", "")
    # The shared target is the healthy one (every worker used it; the
    # repo-root target carries stale/corrupt gnullvm std metadata).
    env["CARGO_TARGET_DIR"] = str(REPO / "loop" / "target-shared")
    # The combined two-package --all-targets check OOMs rustc (measured:
    # 'memory allocation failed' ICEs at ~4 GB free RAM). The workers ran
    # per-package checks all night on this machine - match that.
    env["CARGO_BUILD_JOBS"] = "2"
    t0 = time.time()
    p = subprocess.run(cmd, cwd=str(REPO), env=env, capture_output=True, text=True,
                       timeout=timeout)
    log(f"exit={p.returncode} in {time.time()-t0:.0f}s: {' '.join(cmd[:6])}...")
    if p.returncode != 0:
        (REPO / "loop" / "bo_sweep_fail.log").write_text(
            (p.stdout or "") + "\n=== STDERR ===\n" + (p.stderr or ""), encoding="utf-8")
    return p.returncode


def main():
    log("=== composed battery at HEAD ===")
    rc = 0
    rc |= run(["cargo", "check", "-p", "truck123d", "--locked",
               "--all-targets"], timeout=5400)
    rc |= run(["cargo", "check", "-p", "truck-shapeops", "--locked",
               "--all-targets"], timeout=5400)
    if rc == 0:
        for suite in ("bo010_honesty", "bo030_stitch", "bo110_cover_perf",
                      "bo060_consumers", "bc076_wiring"):
            rc |= run(["cargo", "test", "-p", "truck123d", "--locked",
                       "--test", suite], timeout=3600)
        for suite in ("bo020_shim", "bo040_lift_contact", "bo050_split_wiring",
                      "bo060_classify", "bc050_trim", "bc060_decision"):
            rc |= run(["cargo", "test", "-p", "truck-shapeops", "--locked",
                       "--test", suite], timeout=3600)
    log(f"battery verdict: {'PASS' if rc == 0 else 'FAIL'}")
    if rc != 0:
        log("census NOT run (battery failed) - see loop/bo_sweep_fail.log")
        return 1

    log("=== 40-row census, ceiling 120, fresh pyd ===")
    driver = REPO / "loop" / "scripts" / "census_row_driver.py"
    manifest = json.loads((REPO / "corpus" / "ttc" / "MANIFEST.json")
                          .read_text(encoding="utf-8"))["rows"]
    row_ids = [r["id"] for r in manifest
               if r["id"].startswith("f1/") or r["id"].startswith("hypercar/")]
    env = dict(os.environ)
    env["PATH"] = str(REPO / "loop" / "cargoq") + os.pathsep + env.get("PATH", "")
    t0 = time.time()
    for i, row_id in enumerate(row_ids):
        out = REPO / "loop" / "results" / f"BO-SWEEP-{row_id.replace('/', '__')}.json"
        if out.exists():
            log(f"[{i+1}/{len(row_ids)}] {row_id}: already done, skipping")
            continue
        args = [sys.executable, str(driver), "--row", row_id, "--out", str(out),
                "--id", "BO-SWEEP", "--ceiling", "120", "--runs",
                "2" if row_id == "f1/monocoque" else "1"]
        if i > 0:
            args.append("--skip-build")
        log(f"[{i+1}/{len(row_ids)}] {row_id} ...")
        p = subprocess.run(args, cwd=str(REPO), env=env, capture_output=True, text=True,
                           timeout=1800)
        verdict = "?"
        try:
            d = json.loads(Path(out).read_text(encoding="utf-8"))
            verdict = d.get("verdict", "?")
        except Exception:
            pass
        log(f"    {row_id}: rc={p.returncode} verdict={verdict}")
    log(f"census complete in {(time.time()-t0)/60:.0f} min")
    return 0


if __name__ == "__main__":
    sys.exit(main())
