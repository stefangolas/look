$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;C:\Program Files\PyManager\runtime;" + $env:PATH
$env:CARGO_BUILD_JOBS = "2"
$env:CARGOQ_TIMEOUT = "10800"
$env:CARGO_TARGET_DIR = "C:\Users\stefa\look\loop\target-shared"
Set-Location C:\Users\stefa\look
# V4 finding: hypercar/body's run 2 hit the 600s ceiling before completing its
# typed refusal - the verdict "nondeterministic" was the ceiling, not the row.
$env:CENSUS_CEILING_S = "1800"
$LOG = "C:\Users\stefa\look\loop\census_v5_run.log"
function Log($m) { Add-Content -LiteralPath $LOG -Value ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
Log "Census V5 (post-RZ-46/47/48, --realize, witnesses expected via RZ-47, ceiling 1800s) begin"
Log "row 1 of 4: f1/monocoque (builds the release pyd)"
$out = Invoke-Expression ("python loop\scripts\census_row_driver.py --row f1/monocoque --realize --ceiling 1800 --out loop\results\CENSUS-V5-f1__monocoque.json --id CENSUS-V5-MONO 2>&1") | Out-String
Log ("mono done rc=" + $LASTEXITCODE)
$out | Add-Content -LiteralPath ($LOG + ".detail")
foreach ($row in @(@('f1/engine_cover','f1__engine_cover'), @('hypercar/body','hypercar__body'), @('f1/track_rod_left','f1__track_rod_left'))) {
    Log ("row: " + $row[0] + " (skip-build)")
    $out = Invoke-Expression ("python loop\scripts\census_row_driver.py --row " + $row[0] + " --realize --ceiling 1800 --skip-build --out loop\results\CENSUS-V5-" + $row[1] + ".json --id CENSUS-V5-" + ($row[1] -replace '__','-') + " 2>&1") | Out-String
    Log ($row[0] + " done rc=" + $LASTEXITCODE)
    $out | Add-Content -LiteralPath ($LOG + ".detail")
}
Log "Census V5 complete"
