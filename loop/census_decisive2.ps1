# THE DECISIVE ARMED CENSUS, attempt 2: the observability is now in the tree
# (the install-audit recovery landed). One pass = verdict + dump + phase walls.

$ErrorActionPreference = "Continue"
$log = "C:\Users\stefa\look\loop\census_decisive2.log"
function Log($m) { Add-Content -Path $log -Value ("[{0}] {1}" -f (Get-Date -Format o), $m) }

Set-Location C:\Users\stefa\look
$env:PATH = "C:\Users\stefa\look\loop\cargoq;" + $env:PATH

Log "decisive census attempt 2 start (pid $PID)"

$env:LOOK_CURVE_FLUX = "1"
$env:LOOK_FLUX_DUMP = "C:\Users\stefa\look\probe_out\flux_dump_decisive\flux_dump.txt"
Log "mono armed + dump: ceiling 1200"
python loop\scripts\census_row_driver.py --row f1/monocoque --out loop\results\CENSUS-DECISIVE2-MONOCOQUE.json --id CENSUS-DECISIVE2-MONOCOQUE --ceiling 1200 --runs 2 *>> $log
Log "mono exit=$LASTEXITCODE"

Log "engine cover armed + dump: ceiling 1800"
python loop\scripts\census_row_driver.py --row f1/engine_cover --out loop\results\CENSUS-DECISIVE2-ENGINE-COVER.json --id CENSUS-DECISIVE2-ENGINE-COVER --ceiling 1800 --runs 2 --skip-build *>> $log
Log "engine cover exit=$LASTEXITCODE"

Remove-Item Env:\LOOK_CURVE_FLUX
Remove-Item Env:\LOOK_FLUX_DUMP
Log "decisive census attempt 2 done"
