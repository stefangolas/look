# THE DECISIVE ARMED CENSUS (session 71): the fold is wired, entitled, and instrumented.
# Expect: leaves_folded > 0, straddle collapse on eligible tasks, bracket agreement
# with the disarmed run, phase_wall_diag on every exit, the ClosedCertified split.

$ErrorActionPreference = "Continue"
$log = "C:\Users\stefa\look\loop\census_decisive.log"
function Log($m) { Add-Content -Path $log -Value ("[{0}] {1}" -f (Get-Date -Format o), $m) }

Set-Location C:\Users\stefa\look
$env:PATH = "C:\Users\stefa\look\loop\cargoq;" + $env:PATH

Log "decisive census start (pid $PID)"

$env:LOOK_CURVE_FLUX = "1"
Log "mono armed: ceiling 1200"
python loop\scripts\census_row_driver.py --row f1/monocoque --out loop\results\CENSUS-DECISIVE-MONOCOQUE.json --id CENSUS-DECISIVE-MONOCOQUE --ceiling 1200 --runs 2 *>> $log
Log "mono exit=$LASTEXITCODE"

Log "engine cover armed: ceiling 1800"
python loop\scripts\census_row_driver.py --row f1/engine_cover --out loop\results\CENSUS-DECISIVE-ENGINE-COVER.json --id CENSUS-DECISIVE-ENGINE-COVER --ceiling 1800 --runs 2 --skip-build *>> $log
Log "engine cover exit=$LASTEXITCODE"

Remove-Item Env:\LOOK_CURVE_FLUX
Log "decisive census done"
