$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$log = 'loop\a2_landing_checks.log'
"=== A2 merged-HEAD landing checks start $(Get-Date -Format o) ===" | Out-File $log -Encoding utf8

function Step($name, $cargoArgs) {
  "STEP $name start $(Get-Date -Format HH:mm:ss)" | Out-File $log -Append -Encoding utf8
  python loop\cargoq\cargoq.py @cargoArgs 2>&1 | Out-File "$log.$name" -Encoding utf8
  "STEP $name exit $LASTEXITCODE" | Out-File $log -Append -Encoding utf8
  return $LASTEXITCODE
}

$r = @{}
$r.fmt        = Step 'fmt'        @('fmt','--all','--','--check')
$r.check      = Step 'check'      @('check','-p','truck123d','--locked','--lib')
$r.new_suite  = Step 'new_suite'  @('test','--profile','quick','-p','truck123d','--test','lp_topo_atlas_a2','--','--test-threads=1')
$r.spine_a    = Step 'spine_a'    @('test','--profile','quick','-p','truck123d','--test','lp_topo_adm_wire','--test','lp_topo_integration_cost','--test','lp_topo3_ledger','--','--test-threads=1')
$r.spine_b    = Step 'spine_b'    @('test','--profile','quick','-p','truck123d','--test','lp_topo_local_c','--test','lp_topo_e4_float','--','--test-threads=1')

"=== SUMMARY $(Get-Date -Format o) ===" | Out-File $log -Append -Encoding utf8
$verdict = 'GREEN'
foreach ($k in $r.Keys) {
  "$k = $($r[$k])" | Out-File $log -Append -Encoding utf8
  if ($r[$k] -ne 0) { $verdict = 'RED' }
}
"VERDICT $verdict" | Out-File $log -Append -Encoding utf8
