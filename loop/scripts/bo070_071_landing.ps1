$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;" + $env:PATH
$env:CARGO_BUILD_JOBS = "2"
$env:CARGO_TARGET_DIR = "C:\Users\stefa\look\loop\target-shared"
Set-Location C:\Users\stefa\look
$LOG = "C:\Users\stefa\look\loop\bo070_071_landing_checks.log"
$VERDICT = "C:\Users\stefa\look\loop\bo070_071_landing_verdict.txt"
Remove-Item $VERDICT -ErrorAction SilentlyContinue
function Log($m) { Add-Content -LiteralPath $LOG -Value ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
$fail = 0
Log "landing checks for merges f3f276fe (BO-070) + c7f431b2 (BO-071) begin"
foreach ($job in @(
    @{ name = "check";  cmd = "cargo check -p truck123d --locked --all-targets" },
    @{ name = "tests";  cmd = "cargo test -p truck123d --locked --test bo070_ship_mono --test bo071_tangency_probe --test bo030_stitch --test bo060_consumers --test bo061_probe_policy --test bo010_honesty --test bc076_wiring" },
    @{ name = "fmt";    cmd = "cargo fmt --all -- --check" }
)) {
    Log ("START " + $job.name + ": " + $job.cmd)
    $out = Invoke-Expression ($job.cmd + " 2>&1") | Out-String
    $code = $LASTEXITCODE
    Log ("DONE " + $job.name + " exit=" + $code)
    if ($code -ne 0) { $fail++; $out | Add-Content -LiteralPath $LOG }
}
if ($fail -eq 0) { Set-Content -LiteralPath $VERDICT -Value "LANDING VERDICT: PASS (merges f3f276fe BO-070 + c7f431b2 BO-071, all scoped checks green)" }
else { Set-Content -LiteralPath $VERDICT -Value "LANDING VERDICT: FAIL ($fail gates failed - see $LOG)" }
Log "landing checks complete"
