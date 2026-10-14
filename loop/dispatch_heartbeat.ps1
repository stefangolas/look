# Mechanical dispatch heartbeat - runs dispatch_ready every 10 minutes, logs, repeats.
# No LLM, no judgment: dispatch_ready has its own preflights, write-set clash checks,
# and slot ground truth. Landings remain the driver's job.
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;C:\Program Files\PyManager\runtime;" + $env:PATH
Set-Location C:\Users\stefa\look
while ($true) {
    $ts = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
    $out = python loop\dispatch_ready.py --max-workers=4 2>&1 | Out-String
    Add-Content -Path loop\dispatch_heartbeat.log -Value "===== $ts =====`r`n$out"
    Start-Sleep -Seconds 600
}

