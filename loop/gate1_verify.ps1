$ErrorActionPreference = 'Continue'
$wt  = 'C:\Users\stefa\look\loop\slots\10\wt'
$log = 'C:\Users\stefa\look\loop\gate1_verify.log'
$env:PATH = 'C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;' + $env:PATH
Set-Location -LiteralPath $wt

"=== GATE-1 scoped verify @ slot10 wt $(Get-Date -Format o) ===" | Out-File -FilePath $log -Encoding utf8

$script:fail = 0

function Run-Cargo {
    param([string]$Name, [string[]]$CargoArgs)
    ">>> $Name" | Out-File -FilePath $log -Append -Encoding utf8
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & cargo @CargoArgs 2>&1 | Out-File -FilePath $log -Append -Encoding utf8
    $code = $LASTEXITCODE
    $sw.Stop()
    "<<< $Name exit=$code in $([int]$sw.Elapsed.TotalSeconds)s" | Out-File -FilePath $log -Append -Encoding utf8
    if ($code -ne 0) { $script:fail++ }
}

Run-Cargo 'fmt'      @('fmt','--all','--','--check')
Run-Cargo 'check'    @('check','-p','truck123d','--locked','--all-targets')
Run-Cargo 'gate1'    @('test','-p','truck123d','--locked','--test','lp_gate1_recursive','--','--nocapture')
Run-Cargo 'gate0'    @('test','-p','truck123d','--locked','--test','lp_gate0_face_complete')
Run-Cargo 'probe1'   @('test','-p','truck123d','--locked','--test','lp_topo_probe1')
Run-Cargo 'm12'      @('test','-p','truck123d','--locked','--test','lp_topo_local_m12')

"=== VERIFY DONE failures_nonzero_exit=$script:fail $(Get-Date -Format o) ===" | Out-File -FilePath $log -Append -Encoding utf8
