$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;C:\Program Files\PyManager\runtime;" + $env:PATH
$env:CARGO_BUILD_JOBS = "2"
$env:CARGOQ_TIMEOUT = "10800"
$env:CARGO_TARGET_DIR = "C:\Users\stefa\look\loop\target-shared"
Set-Location C:\Users\stefa\look
$LOG = "C:\Users\stefa\look\loop\rz01_rz10_landing_checks.log"
$VERDICT = "C:\Users\stefa\look\loop\rz01_rz10_landing_verdict.txt"
Remove-Item $VERDICT -ErrorAction SilentlyContinue
function Log($m) { Add-Content -LiteralPath $LOG -Value ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
$fail = 0
Log "combined landing checks for merges 1822a117 (RZ-10) + d7f4617b (RZ-01) begin"
foreach ($job in @(
    @{ name = "fmt";       cmd = "cargo fmt --all -- --check" },
    @{ name = "check123d"; cmd = "cargo check -p truck123d --locked --all-targets" },
    @{ name = "checkepi";  cmd = "cargo check -p truck-epistemics --locked --all-targets" },
    @{ name = "probe";     cmd = "cargo test -p truck123d --locked --test deadcode_probe --no-run" },
    @{ name = "tests123d"; cmd = "cargo test -p truck123d --locked --test rz00_stitch_cause --test bo070_ship_mono --test bo060_consumers --test bo061_probe_policy --test bc076_wiring --test bo071_tangency_probe --test gate_lemma" },
    @{ name = "testsepi";  cmd = "cargo test -p truck-epistemics --locked --lib" },
    @{ name = "map";       cmd = "python loop\assembly\check.py --all" }
)) {
    Log ("START " + $job.name + ": " + $job.cmd)
    $out = Invoke-Expression ($job.cmd + " 2>&1") | Out-String
    $code = $LASTEXITCODE
    Log ("DONE " + $job.name + " exit=" + $code)
    if ($code -ne 0) { $fail++; $out | Add-Content -LiteralPath $LOG }
}
if ($fail -eq 0) { Set-Content -LiteralPath $VERDICT -Value "LANDING VERDICT: PASS (merges 1822a117 RZ-10 + d7f4617b RZ-01, all scoped checks green)" }
else { Set-Content -LiteralPath $VERDICT -Value "LANDING VERDICT: FAIL ($fail gates failed - see $LOG)" }
Log "landing checks complete"
