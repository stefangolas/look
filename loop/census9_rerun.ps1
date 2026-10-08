# Census 9 Part D re-run (post LP-SEPARATED-RECORDS-1, session 71).
# mono + EC armed with the separated-record amendment landed at 81af55e9.
# Expect: leaves_folded > 0 on BOTH rows, the straddle population collapsed
# for eligible tasks, mono wall <= 79.2s, EC wall meaningfully < 248.6s.

$ErrorActionPreference = "Continue"
$log = "C:\Users\stefa\look\loop\census9_rerun.log"
function Log($m) { Add-Content -Path $log -Value ("[{0}] {1}" -f (Get-Date -Format o), $m) }

Set-Location C:\Users\stefa\look
$env:PATH = "C:\Users\stefa\look\loop\cargoq;" + $env:PATH

Log "re-run start (pid $PID)"

$env:LOOK_CURVE_FLUX = "1"
Log "mono armed re-run: ceiling 1200"
python loop\scripts\census_row_driver.py --row f1/monocoque --out loop\results\CENSUS9R-MONOCOQUE-CURVEFLUX.json --id CENSUS9R-MONOCOQUE-CURVEFLUX --ceiling 1200 --runs 2 *>> $log
Log "mono exit=$LASTEXITCODE"

Log "engine cover armed re-run: ceiling 1800"
python loop\scripts\census_row_driver.py --row f1/engine_cover --out loop\results\CENSUS9R-ENGINE-COVER.json --id CENSUS9R-ENGINE-COVER --ceiling 1800 --runs 2 --skip-build *>> $log
Log "engine cover exit=$LASTEXITCODE"

Remove-Item Env:\LOOK_CURVE_FLUX
Log "re-run done"
