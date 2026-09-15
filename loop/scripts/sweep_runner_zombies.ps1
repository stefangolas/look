$cutoff = (Get-Date).AddMinutes(-5)
$procs = Get-CimInstance Win32_Process -Filter "Name='powershell.exe' OR Name='cmd.exe' OR Name='opencode.exe' OR Name='bun.exe' OR Name='node.exe'" |
  Where-Object { $_.CommandLine -match "operator_runner|OPERATOR_CHARTER" -and $_.CreationDate -lt $cutoff -and $_.ProcessId -ne $PID }
foreach ($p in $procs) {
  Write-Output ("KILL {0} {1} {2}" -f $p.ProcessId, $p.Name, $p.CreationDate)
  Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue
}
if (-not $procs) { Write-Output "no stale runner/agent processes found" }
