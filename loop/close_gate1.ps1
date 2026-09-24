$ErrorActionPreference = 'Stop'
$path = 'C:\Users\stefa\look\loop\PACKETS.jsonl'
$lines = [System.IO.File]::ReadAllLines($path)
$idx = -1
for ($i = 0; $i -lt $lines.Length; $i++) {
    if ($lines[$i] -match '"id":\s*"TOPO-GATE-1"') { $idx = $i; break }
}
if ($idx -lt 0) { throw 'row not found' }
$obj = $lines[$idx] | ConvertFrom-Json
$obj.status = 'DONE'
$obj.note = $obj.note + ' | CLOSED 2026-09-23: remaining scope (wiring, Part B timers, acceptance census) DELIVERED by attempt 0002 and merged (96b4079c); done-when 3''s zero-R bar MEASURED NOT MET (6 R leaves on 4 pairs) - that is the recorded finding, not undelivered work; the fix ladder is booked as TOPO-PROBE-2 -> TOPO-S1-DODGE / TOPO-E4-FLOATARM -> TOPO-T3-P2-G1.'
$lines[$idx] = $obj | ConvertTo-Json -Compress -Depth 10
[System.IO.File]::WriteAllLines($path, $lines)
$n = ([System.IO.File]::ReadAllLines($path) | Where-Object { $_ -match '"id":\s*"TOPO-GATE-1"' } | ConvertFrom-Json)
Write-Output ("TOPO-GATE-1 status=" + $n.status)
