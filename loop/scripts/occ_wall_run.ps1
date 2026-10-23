$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;C:\Program Files\PyManager\runtime;" + $env:PATH
$env:CARGO_TARGET_DIR = "C:\Users\stefa\look\loop\target-shared"
Set-Location C:\Users\stefa\look
# OCC wall-clock baselines: the door's legacy (build123d/OCC) path per row.
# LOOK_REALIZE=0 keeps every kernel/pyd interaction out; the staged pyd from
# V7 satisfies --skip-build but is never imported. Diagnostics only, never a
# gate (owner directive 2026-10-10). Record occ_wall_s beside the reference
# facts for the over-the-hill target line.
$env:LOOK_REALIZE = "0"
$env:LOOK_DOOR_TIMEOUT = "1800"
$LOG = "C:\Users\stefa\look\loop\occ_wall_run.log"
function Log($m) { Add-Content -LiteralPath $LOG -Value ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
Log "OCC wall baselines begin (LOOK_REALIZE=0, ceiling 1800, 1 run per row)"
foreach ($row in @(@('f1/monocoque','f1__monocoque'), @('f1/engine_cover','f1__engine_cover'), @('hypercar/body','hypercar__body'), @('f1/track_rod_left','f1__track_rod_left'))) {
    Log ("row: " + $row[0])
    $out = Invoke-Expression ("python loop\scripts\census_row_driver.py --row " + $row[0] + " --ceiling 1800 --runs 1 --skip-build --out loop\results\OCC-WALL-" + $row[1] + ".json --id OCC-WALL-" + ($row[1] -replace '__','-') + " 2>&1") | Out-String
    Log ($row[0] + " done rc=" + $LASTEXITCODE)
    $out | Add-Content -LiteralPath ($LOG + ".detail")
}
Log "OCC wall baselines complete"
