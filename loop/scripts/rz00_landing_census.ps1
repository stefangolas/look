$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;C:\Program Files\PyManager\runtime;" + $env:PATH
$env:CARGO_BUILD_JOBS = "2"
$env:CARGOQ_TIMEOUT = "10800"
$env:CARGO_TARGET_DIR = "C:\Users\stefa\look\loop\target-shared"
$env:LOOK_FIXTURE_DUMP = "C:\Users\stefa\look\loop\fixtures\realize\leaf"
Set-Location C:\Users\stefa\look
$LOG = "C:\Users\stefa\look\loop\rz00_landing_checks.log"
$VERDICT = "C:\Users\stefa\look\loop\rz00_landing_verdict.txt"
Remove-Item $VERDICT -ErrorAction SilentlyContinue
function Log($m) { Add-Content -LiteralPath $LOG -Value ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
$fail = 0
Log "landing checks for merge 84c33089 (RZ-00 stitch cause) begin"
foreach ($job in @(
    @{ name = "fmt";    cmd = "cargo fmt --all -- --check" },
    @{ name = "check";  cmd = "cargo check -p truck123d --locked --all-targets" },
    @{ name = "tests";  cmd = "cargo test -p truck123d --locked --lib rz00 --test rz00_stitch_cause --test bo070_ship_mono --test bo061_probe_policy --test bc076_wiring" }
)) {
    Log ("START " + $job.name + ": " + $job.cmd)
    $out = Invoke-Expression ($job.cmd + " 2>&1") | Out-String
    $code = $LASTEXITCODE
    Log ("DONE " + $job.name + " exit=" + $code)
    if ($code -ne 0) { $fail++; $out | Add-Content -LiteralPath $LOG }
}
if ($fail -eq 0) { Set-Content -LiteralPath $VERDICT -Value "LANDING VERDICT: PASS (merge 84c33089 RZ-00, all scoped checks green)" }
else { Set-Content -LiteralPath $VERDICT -Value "LANDING VERDICT: FAIL ($fail gates failed - see $LOG)"; exit 1 }
Log "landing checks complete; launching the RZ-00 census (the stitch-cause reveal)"
python loop\scripts\census_row_driver.py --row f1/monocoque `
    --out loop\results\RZ-00-RUN1.json --id RZ-00-RUN1 `
    --ceiling 120 --runs 2 *> loop\rz00_census_run.log
$code = $LASTEXITCODE
Add-Content -Path loop\rz00_census_run.log -Value "driver-exit=$code"
Add-Content -LiteralPath $LOG -Value ("[{0}] census driver exit={1}" -f (Get-Date -Format 'HH:mm:ss'), $code)
Log "census complete"

