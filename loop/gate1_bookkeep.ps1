$ErrorActionPreference = 'Stop'
$root = 'C:\Users\stefa\look'

# 1. LEDGER row append (UTF8 no BOM)
$ledger = Join-Path $root 'loop\LEDGER.jsonl'
$row = @'
{"id": "TOPO-GATE-1", "verdict": "ACCEPTED", "commit": "f44b785d", "merge": "66063683", "attempts": 1, "fault": "PARTIAL", "note": "Part 1 (the gate core) ACCEPTED AS DELIVERED: recursive_certified_gate (amended DFS, E/T/R verdicts, GateFaceClass four-way from A3', validated split m/m+/-w over 8 with shifted_split root-dodging composed, split-plane FaceKey cache, K(L) R-tags on NodeKey), residual_box_around (O8), and the required suite lp_gate1_recursive (7 tests, done-when 2 fixtures); spec s11 implementation note. The worker exited pre-commit citing a commit guardrail with all work uncommitted in the slot wt - orchestrator committed AS DELIVERED per doctrine (CTE-007 class). Independently scoped-verified at the slot wt before the commit: fmt/check green, lp_gate1_recursive 7/7, lp_gate0_face_complete 4/4, lp_topo_probe1 green incl. the P6 sphere fixtures (done-when 4), lp_topo_local_m12 102/102. Diff-stat matches the write set exactly (characteristic.rs +527, spec +16, new suite +594; bd_bridge.rs untouched). FAULT=PARTIAL, disclosed via worker stop conditions (unlike GATE-0): production wiring into the SCT Subdivide seam, Part B intra-pair timers, and the done-when 3 acceptance census (18 hard pairs, ZERO R leaves, wall vs the 340.9 s refusal walk, 1.6 s target) are NOT delivered. The FIRST-1 per-chain budget supersession lands with the wiring (remaining scope, packet amended in place 2026-09-23).", "ts": "2026-09-23T22:30:00+00:00}
'@
$row = $row.Trim()
Add-Content -Path $ledger -Value $row -Encoding UTF8

# 2. PACKETS.jsonl registry note update for TOPO-GATE-1 (JSON round-trip, status stays READY)
$regPath = Join-Path $root 'loop\PACKETS.jsonl'
$lines = [System.IO.File]::ReadAllLines($regPath)
$idx = -1
for ($i = 0; $i -lt $lines.Length; $i++) {
    if ($lines[$i] -match '"id":\s*"TOPO-GATE-1"') { $idx = $i; break }
}
if ($idx -lt 0) { throw 'TOPO-GATE-1 row not found' }
$addendum = ' | ATTEMPT 0001 ADJUDICATED 2026-09-23: Part 1 (gate core + O8 + suite) ACCEPTED AS DELIVERED - f44b785d merged 66063683, independently scoped-verified at the slot wt (gate1 7/7, gate0 4/4, probe1 P6 green, m12 102/102); worker exited pre-commit, orchestrator-committed. FAULT=PARTIAL (disclosed): wiring + Part B timers + acceptance census remain; packet amended in place with the remaining scope. Status stays in flight.'
$obj = $lines[$idx] | ConvertFrom-Json
$obj.note = $obj.note + $addendum
$lines[$idx] = $obj | ConvertTo-Json -Compress -Depth 10
[System.IO.File]::WriteAllLines($regPath, $lines)

# verify row parses back
$n = ([System.IO.File]::ReadAllLines($regPath) | Where-Object { $_ -match '"id":\s*"TOPO-GATE-1"' } | ConvertFrom-Json)
Write-Output ("row-ok id=" + $n.id + " status=" + $n.status + " note-tail=" + $n.note.Substring($n.note.Length - 60))
Write-Output 'ledger+registry updated'
