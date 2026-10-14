$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;C:\Program Files\PyManager\runtime;" + $env:PATH
$env:CARGO_BUILD_JOBS = "2"
$env:CARGO_TARGET_DIR = "C:\Users\stefa\look\loop\target-shared"
Set-Location C:\Users\stefa\look
$LOG = "C:\Users\stefa\look\loop\wire1_landing_checks.log"
$VERDICT = "C:\Users\stefa\look\loop\wire1_landing_verdict.txt"
Remove-Item $VERDICT -ErrorAction SilentlyContinue
function Log($m) { Add-Content -LiteralPath $LOG -Value ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
$fail = 0
Log "landing checks for merge 3840cd14 (WIRE-EMIT-1 re-anchored resolution) begin"
foreach ($job in @(
    @{ name = "fmt";    cmd = "cargo fmt --all -- --check" },
    @{ name = "check";  cmd = "cargo check -p truck123d --locked --all-targets" },
    @{ name = "tests";  cmd = "cargo test -p truck123d --locked --lib bc076_wiring_block --test bc076_wiring" }
)) {
    Log ("START " + $job.name + ": " + $job.cmd)
    $out = Invoke-Expression ($job.cmd + " 2>&1") | Out-String
    $code = $LASTEXITCODE
    Log ("DONE " + $job.name + " exit=" + $code)
    if ($code -ne 0) { $fail++; $out | Add-Content -LiteralPath $LOG }
}
if ($fail -eq 0) { Set-Content -LiteralPath $VERDICT -Value "LANDING VERDICT: PASS (merge 3840cd14 WIRE-EMIT-1, all scoped checks green)" }
else { Set-Content -LiteralPath $VERDICT -Value "LANDING VERDICT: FAIL ($fail gates failed - see $LOG)"; exit 1 }
Log "landing checks complete; launching the FACTS-ROUTE-1 census (the mono verdict)"
# The census: the real monocoque row through the door at merged HEAD (FACTS-ROUTE-1
# + WIRE-EMIT-1). Pre-registered table governs: ceiling 120, 2 runs. Out is a NEW
# file - BO-070-RUN1.json holds the archived census-3 evidence and is not clobbered.
python loop\scripts\census_row_driver.py --row f1/monocoque `
    --out loop\results\FACTS-ROUTE-1-RUN1.json --id FACTS-ROUTE-1-RUN1 `
    --ceiling 120 --runs 2 *> loop\fr1_census_run.log
$code = $LASTEXITCODE
Add-Content -Path loop\fr1_census_run.log -Value "driver-exit=$code"
Add-Content -LiteralPath $LOG -Value ("[{0}] census driver exit={1}" -f (Get-Date -Format 'HH:mm:ss'), $code)
Log "census complete"
