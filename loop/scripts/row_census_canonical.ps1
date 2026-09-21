# Row census over all CANONICAL corpus rows PLUS the F1 census-construct rows -
# booked as LP-ROW-CENSUS-WAVEEND (registry BLOCKED row). Run at the wave-end
# composed HEAD, after the Wave III/IV landings, per owner directive 2026-09-21
# (F1 extension added per owner directive the same day: monocoque, engine_cover,
# sidepods). Prices the Amdahl unknowns (d0, p, g, k>=2 fraction) and feeds
# LP-W4-BASELINE-REANCHOR scoping. The readout does NOT gate shipping (owner
# directive).
#
# Rows are the canonical subset of corpus/ttc/MANIFEST.json as of 2026-09-21
# (14 rows) plus four F1 rows enrolled as staged skips for the DOOR/reference
# path but valid for the census-construct path (CW1 lineage; expect exit 2
# typed-refusal or exit 4 reference-mismatch on F1 rows - the counter harvest
# is the deliverable, the reference gate stays honest). Re-derive from the
# MANIFEST if rows are enrolled/retired before this runs. One release build
# (first row), then --skip-build for the rest; the driver enforces the
# two-run determinism bar per row (census_row_driver.py).

$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$log = 'C:\Users\stefa\look\loop\row_census.log'
Set-Content -Path $log -Value "=== ROW CENSUS start $(Get-Date -Format o) ==="

$canonicalRows = @(
  'falcon_heavy/nozzle_assembly', 'falcon_heavy/chamber_assembly', 'falcon_heavy/thrust_structure',
  'falcon_heavy/turbopump_assembly', 'falcon_heavy/gas_generator_assembly', 'falcon_heavy/turbine_exhaust_assembly',
  'falcon_heavy/feed_assembly', 'falcon_heavy/harness_assembly', 'falcon_heavy/engine_prototype',
  'falcon_heavy/mvac', 'falcon_heavy/second_stage', 'falcon_heavy/fairing',
  'falcon_heavy/vehicle', 'hypercar/wheels'
)
$f1Rows = @('f1/monocoque', 'f1/engine_cover', 'f1/sidepod_left', 'f1/sidepod_right')

$first = $true
foreach ($r in ($canonicalRows + $f1Rows)) {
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
