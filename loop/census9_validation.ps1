# Census 9 Part D validation runner (session 71, orchestrator).
# Sequential: (1) f1/monocoque with LOOK_CURVE_FLUX=1 (the bridge's Part D
# validation - expects CONSTRUCT with leaves_folded > 0), (2) f1/engine_cover
# post-elevation (E4NET-DEG-1 landed; expects the non_bicubic 512 class gone).
# Released via WMI so an escape cannot kill it.

$ErrorActionPreference = "Continue"
$log = "C:\Users\stefa\look\loop\census9_validation.log"
function Log($m) { Add-Content -Path $log -Value ("[{0}] {1}" -f (Get-Date -Format o), $m) }

Set-Location C:\Users\stefa\look
$env:PATH = "C:\Users\stefa\look\loop\cargoq;" + $env:PATH

Log "runner start (pid $PID)"

# Row 1: monocoque, armed.
$env:LOOK_CURVE_FLUX = "1"
Log "mono run: LOOK_CURVE_FLUX=1 ceiling 1200"
python loop\scripts\census_row_driver.py --row f1/monocoque --out loop\results\CENSUS9-MONOCOQUE-CURVEFLUX.json --id CENSUS9-MONOCOQUE-CURVEFLUX --ceiling 1200 --runs 2 *>> $log
Log "mono run exit=$LASTEXITCODE"
Remove-Item Env:\LOOK_CURVE_FLUX

# Row 2: engine cover, post-elevation (knob unset).
Log "engine cover run: post-elevation, ceiling 1800"
python loop\scripts\census_row_driver.py --row f1/engine_cover --out loop\results\CENSUS9-ENGINE-COVER.json --id CENSUS9-ENGINE-COVER --ceiling 1800 --runs 2 --skip-build *>> $log
Log "engine cover exit=$LASTEXITCODE"

Log "runner done"
