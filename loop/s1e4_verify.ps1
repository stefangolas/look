$ErrorActionPreference = 'Continue'
$log = 'C:\Users\stefa\look\loop\s1e4_verify.log'
$env:PATH = 'C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;' + $env:PATH

"=== S1+E4 adjudication verify $(Get-Date -Format o) ===" | Out-File -FilePath $log -Encoding utf8
$script:fail = 0

function Run-Cargo {
    param([string]$Name, [string]$Wt, [string[]]$CargoArgs)
    ">>> $Name [$Wt]" | Out-File -FilePath $log -Append -Encoding utf8
    Push-Location -LiteralPath $Wt
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & cargo @CargoArgs 2>&1 | Out-File -FilePath $log -Append -Encoding utf8
    $code = $LASTEXITCODE
    $sw.Stop()
    Pop-Location
    "<<< $Name exit=$code in $([int]$sw.Elapsed.TotalSeconds)s" | Out-File -FilePath $log -Append -Encoding utf8
    if ($code -ne 0) { $script:fail++ }
}

$s10 = 'C:\Users\stefa\look\loop\slots\10\wt'
$s3  = 'C:\Users\stefa\look\loop\slots\3\wt'

# S1 (slot 10): fmt, lib, new suite, landed scoped set
Run-Cargo 's1.fmt'    $s10 @('fmt','--all','--','--check')
Run-Cargo 's1.libchk' $s10 @('check','-p','truck123d','--locked','--lib')
Run-Cargo 's1.new'    $s10 @('test','-p','truck123d','--profile','quick','--locked','--test','lp_topo_s1_dodge')
Run-Cargo 's1.scoped' $s10 @('test','-p','truck123d','--profile','quick','--locked','--test','lp_gate1_recursive','--test','lp_gate0_face_complete','--test','lp_topo5_subdiv','--test','lp_topo3_ledger','--test','lp_topo_local_m12')

# E4 (slot 3): fmt, lib, new suite, landed scoped set
Run-Cargo 'e4.fmt'    $s3 @('fmt','--all','--','--check')
Run-Cargo 'e4.libchk' $s3 @('check','-p','truck123d','--locked','--lib')
Run-Cargo 'e4.new'    $s3 @('test','-p','truck123d','--profile','quick','--locked','--test','lp_topo_e4_float')
Run-Cargo 'e4.scoped' $s3 @('test','-p','truck123d','--profile','quick','--locked','--test','lp_gate1_recursive','--test','lp_gate0_face_complete','--test','lp_topo5_subdiv','--test','lp_topo3_ledger','--test','lp_topo_local_m12','--test','lp_topo_probe2')

"=== VERIFY DONE failures_nonzero_exit=$script:fail $(Get-Date -Format o) ===" | Out-File -FilePath $log -Append -Encoding utf8
