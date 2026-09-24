$ErrorActionPreference = 'Continue'
$log = 'C:\Users\stefa\look\loop\merge_verify.log'
$env:PATH = 'C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;' + $env:PATH
Set-Location -LiteralPath 'C:\Users\stefa\look'

"=== merged-HEAD check $(Get-Date -Format o) ===" | Out-File -FilePath $log -Encoding utf8
$fail = 0
function Run-Cargo {
    param([string]$Name, [string[]]$CargoArgs)
    ">>> $Name" | Out-File -FilePath $log -Append -Encoding utf8
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    & cargo @CargoArgs 2>&1 | Out-File -FilePath $log -Append -Encoding utf8
    $code = $LASTEXITCODE
    $sw.Stop()
    "<<< $Name exit=$code in $([int]$sw.Elapsed.TotalSeconds)s" | Out-File -FilePath $log -Append -Encoding utf8
    if ($code -ne 0) { $fail++ }
}
Run-Cargo 'fmt'    @('fmt','--all','--','--check')
Run-Cargo 'libchk' @('check','-p','truck123d','--locked','--lib')
Run-Cargo 's1new'  @('test','-p','truck123d','--profile','quick','--locked','--test','lp_topo_s1_dodge')
Run-Cargo 'e4new'  @('test','-p','truck123d','--profile','quick','--locked','--test','lp_topo_e4_float')
"=== MERGE CHECK DONE failures=$fail $(Get-Date -Format o) ===" | Out-File -FilePath $log -Append -Encoding utf8
