# Row census over all CANONICAL corpus rows - booked as LP-ROW-CENSUS-WAVEEND
# (registry BLOCKED row). Run at the wave-end composed HEAD, after the Wave III/IV
# landings, per owner directive 2026-09-21. Prices the Amdahl unknowns (d0, p, g,
# k>=2 fraction) and feeds LP-W4-BASELINE-REANCHOR scoping. The readout does NOT
# gate shipping (owner directive).
#
# Rows are the canonical subset of corpus/ttc/MANIFEST.json as of 2026-09-21
# (14 rows). Re-derive from the MANIFEST if rows are enrolled/retired before this
# runs. One release build (first row), then --skip-build for the rest; the driver
# enforces the two-run determinism bar per row (census_row_driver.py).

$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$log = 'C:\Users\stefa\look\loop\row_census.log'
Set-Content -Path $log -Value "=== ROW CENSUS start $(Get-Date -Format o) ==="

$rows = @(
  'falcon_heavy/nozzle_assembly', 'falcon_heavy/chamber_assembly', 'falcon_heavy/thrust_structure',
  'falcon_heavy/turbopump_assembly', 'falcon_heavy/gas_generator_assembly', 'falcon_heavy/turbine_exhaust_assembly',
  'falcon_heavy/feed_assembly', 'falcon_heavy/harness_assembly', 'falcon_heavy/engine_prototype',
  'falcon_heavy/mvac', 'falcon_heavy/second_stage', 'falcon_heavy/fairing',
  'falcon_heavy/vehicle', 'hypercar/wheels'
)

$first = $true
foreach ($r in $rows) {
    $safe = $r -replace '/', '__'
    $out = "C:\Users\stefa\look\loop\results\ROWCENSUS-$safe.json"
    $skip = ''
    if (-not $first) { $skip = '--skip-build' }
    Add-Content $log "ROW $r start $(Get-Date -Format HH:mm:ss) skip=$($first -eq $false)"
    python loop\scripts\census_row_driver.py --row $r --out $out --id "ROWCENSUS-$safe" --ceiling 600 $skip *> "$env:TEMP\opencode\rowcensus_$safe.out"
    Add-Content $log "ROW $r exit $LASTEXITCODE $(Get-Date -Format HH:mm:ss)"
    $first = $false
}
Add-Content $log "=== ROW CENSUS done $(Get-Date -Format o) ==="
