$ErrorActionPreference = 'Stop'
$root = 'C:\Users\stefa\look'

# 1. AWAY_MODE: append tonight's directive (newest dated grant wins)
$away = Join-Path $root 'loop\AWAY_MODE'
$line = '2026-09-23 ~23:30 local - owner away overnight; FULL ADJUDICATION PRIVILESES remain active (charter directive 2026-09-18 stays the operative grant: done_with_recorded_adaptation landings + hand adjudication, verification bar unchanged; FIRED stop conditions still escalate). Overnight wave context: TOPO-PROBE-2 running (slot 10); TOPO-S1-DODGE + TOPO-E4-FLOATARM unblock when it lands (write sets clash - dispatcher serializes them, fine); TOPO-T3-P2-G1 when S1 lands. Land in dependency order per ledger notes. The BRANCH GUARD stop conditions in the three fix packets are LOAD-BEARING: a packet that stops with SPEC_GAP on a control-data-degenerate probe verdict is CORRECT behavior - do not force it, escalate. Acceptance reruns (census recipes) are part of each packet''s done-when.'
Add-Content -Path $away -Value $line -Encoding UTF8

# 2. operator_runner.ps1: repair the stale model id (session-59 registry-rename
#    trap: deepseek-v4-flash stopped resolving; deepseek-flash is the same
#    generation - alias repair, no measurement confound)
$runner = Join-Path $root 'loop\operator_runner.ps1'
$txt = [System.IO.File]::ReadAllText($runner)
$txt = $txt.Replace('deepseek/deepseek-v4-flash', 'deepseek/deepseek-flash')
[System.IO.File]::WriteAllText($runner, $txt)
Write-Output ('runner model fixed: ' + ([regex]::Matches($txt, 'deepseek/deepseek-flash')).Count + ' occurrences')
