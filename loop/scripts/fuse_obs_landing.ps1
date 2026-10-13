$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;" + $env:PATH
$env:CARGO_BUILD_JOBS = "2"
$env:CARGO_TARGET_DIR = "C:\Users\stefa\look\loop\target-shared"
Set-Location C:\Users\stefa\look
$LOG = "C:\Users\stefa\look\loop\fuse_obs_landing_checks.log"
$VERDICT = "C:\Users\stefa\look\loop\fuse_obs_landing_verdict.txt"
Remove-Item $VERDICT -ErrorAction SilentlyContinue
function Log($m) { Add-Content -LiteralPath $LOG -Value ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
$fail = 0
Log "landing checks for merge 537b68f7 (FUSE-OBS-1) at merged HEAD begin"
foreach ($job in @(
    @{ name = "fmt";    cmd = "cargo fmt --all -- --check" },
    @{ name = "check";  cmd = "cargo check -p truck123d --locked --all-targets" },
    @{ name = "tests";  cmd = "cargo test -p truck123d --locked --lib bd_bridge::tests::fuse_obs_diag --test bo070_ship_mono --test bc076_wiring" }
)) {
    Log ("START " + $job.name + ": " + $job.cmd)
    $out = Invoke-Expression ($job.cmd + " 2>&1") | Out-String
    $code = $LASTEXITCODE
    Log ("DONE " + $job.name + " exit=" + $code)
    if ($code -ne 0) { $fail++; $out | Add-Content -LiteralPath $LOG }
}
if ($fail -eq 0) { Set-Content -LiteralPath $VERDICT -Value "LANDING VERDICT: PASS (merge 537b68f7 FUSE-OBS-1, all scoped checks green)" }
else { Set-Content -LiteralPath $VERDICT -Value "LANDING VERDICT: FAIL ($fail gates failed - see $LOG)" }
Log "landing checks complete"
