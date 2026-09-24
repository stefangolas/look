import io

path = 'loop/STATE.md'
lines = io.open(path, encoding='utf-8').read().splitlines(keepends=True)

# volatile block: line 12 (index 11, "Updated 2026-09-23 evening...") through
# line 87 (index 86, end of Machine facts). Everything from "## Traps paid" onward is kept.
start = 11
assert lines[start].startswith('Updated 2026-09-23 evening'), lines[start][:60]
end = None
for i in range(start, len(lines)):
    if lines[i].startswith('## Traps paid THIS session'):
        end = i
        break
assert end is not None

new_block = '''Updated 2026-09-23 late night, handoff to the OVERNIGHT OPERATOR (HEAD
a3ca084f; TOPO-GATE-1 fully adjudicated and CLOSED; owner theory packet
docs/RECURSIVE_TOPOLOGY_SPEC.md committed; the certified-topology overnight
wave registered and TOPO-PROBE-2 RUNNING in slot 10). Operator has FULL
ADJUDICATION PRIVILEGES (AWAY_MODE newest directive 2026-09-23).

## HANDLE FIRST (in order)

1. **TOPO-PROBE-2 is RUNNING (slot 10)** - the curvature-suspect
   discriminator on the residual hard pairs (D1 FD-vs-analytic D2, D2
   carrier/span, D3 r*-both-ways, D4 89/119 routing provenance, D5 E4-Newton
   revival). DO NOT redispatch or reset it. When its RESULT lands: adjudicate
   the REPORT.md BRANCH VERDICTS per class (evaluator-bug /
   control-data-degenerate / sane / dodge-failure) - they route the whole
   ladder.
2. **The overnight wave order**: TOPO-PROBE-2 -> TOPO-S1-DODGE + TOPO-E4-
   FLOATARM (write sets CLASH - the dispatcher serializes them; that is
   correct) -> TOPO-T3-P2-G1. The BRANCH GUARD stop conditions in the three
   fix packets are LOAD-BEARING: a SPEC_GAP on a control-data-degenerate
   verdict is CORRECT behavior - escalate, never force. Acceptance census
   reruns are part of each packet's done-when (falsifying comparison vs
   TOPO-GATE-1-ACCEPT.json).
3. **Provider wedges are 20-30 min SILENT hangs that often SELF-RECOVER**
   (two observed 2026-09-23). Do not kill before ~30 min; watchdog restart
   budget 3 is the fallback. If switching worker models: list the registry
   first (`cmd /c opencode models`) - never from memory.
4. **Monocoque status (measured, TOPO-GATE-1-ACCEPT.json)**: seed stage 400 s
   wall through the WIRED recursive gate; 12/18 hard pairs close <= 3.4 s;
   6 pairs (89/105/108/119/144/147) remain at 69-126 s, 95% dovetail interval
   exhaustion with ZERO float proposals; 89/119 were never consulted by the
   gate (nodes=0, routing totality violation). The row still refuses
   E_UNSUPPORTED_ENVELOPE at admission (rational-patch flux - a SEPARATE
   layer, gap register section 1). "Monocoque understood" = the curve layer;
   "monocoque renders" still needs the admission-layer packet.
5. **The owner halt is lifted in substance**: the monocoque pathology is
   root-caused AND the fix is landed (gate core + wiring); the residual is
   characterized and the ladder is booked. The 1.6 s per-pair figure is a
   PREDICTION (Theorem C / section 8 of the topology spec), not a gate.

## Where we are

**TOPO-GATE-1 CLOSED DONE** (two attempts, both orchestrator-recovered
pre-commit and independently scoped-verified before commit): attempt 0001 =
the recursive certified gate core + O8 + 7-test suite (f44b785d, merged
66063683); attempt 0002 = production wiring (recursive_gate_partition into
the SCT Subdivide seam), Part B intra-pair per-phase timers, per-pair gate
census, and THE ACCEPTANCE EXPERIMENT (54b0536f, merged 96b4079c; 2 door
runs, counters bit-identical excluding wall-clock). Done-when 3's zero-R bar
MEASURED NOT MET: 6 R leaves on 4 pairs (105: 2, 108: 1, 144: 1, 147: 2),
from Tangential face outcomes at depth <= 3 - that is the recorded FINDING,
not undelivered work. Ledger rows + registry DONE carry the details.

**The owner theory packet is committed**: docs/RECURSIVE_TOPOLOGY_SPEC.md
(certified topology of patch-patch intersection curves). Key deltas vs the
landed gate spec: E2(4) exact cleared control net g = w w'(P-Q) (no evaluator
in the certified path); S3/Theorem C explicit certificate radius r* and leaf
count ~ Lambda/r*; T3 fold leaf; P2/P2-C multi-crossing pairing (the landed
judgement-7 bail-to-R was the safe dodge around its absence); F2 2-face
exclusion; G1 canonical face store; G2 gluing; G3 totality; S1 dense
dovetailed dodge. S2 PROVES directional d is worth at most 6x over the best
coordinate - "Layer B" is WITHDRAWN as a fix (the orchestrator's earlier
endorsement was wrong; the best-coordinate landed T1 is already optimal).

**The epistemics that route the ladder**: |grad q| = O(100) everywhere while
the Hessian eigenvalues of q span 1e12..1e21 with NaNs (probe CSVs) - a C2
field on a unit domain with that profile is not a scaling story. The E2
remark rules out near-zero weights analytically (grad q would scale W^-2;
it does not). Remaining suspects: patch_hessian evaluator defect vs genuinely
degenerate control data. Theorem C's reading: L ~ 1e21 => r* ~ 1e-20 =>
nothing certifies at any budget; L ~ 1e2 => r* ~ 1e-2..-3 => 1e2..1e4 leaves.
S1-C's remark: refusal at depth <= 3 after exactly three Tangential
candidates is the expected behavior of a fixed 3-candidate dodge when
|Bad_k| >= 3 - NOT evidence about the geometry. PROBE-2 decides which.

**The overnight wave** (all lint-clean, registered READY): TOPO-PROBE-2
(the discriminator, RUNNING) -> TOPO-S1-DODGE (dense dodge + G3 totality;
~400-600 expected LOC) + TOPO-E4-FLOATARM (cleared-net derivatives for the
float arm; ~500-700) -> TOPO-T3-P2-G1 (T3/P2/F2/G1 certificate upgrades;
~1000-1500; option to split G1 if it runs long).

## Machine facts

Sleep/hibernate DISABLED. Disk ~32 GB free. RAM: the commit ceiling is still
binding; the AppXSvc leak persists (~2 GB, refuses restart) - the durable
fix remains a reboot between slots, never mid-run. all-targets checks can
die os error 1450 under parallel test-target codegen (paid in GATE-1 0002) -
lib checks + named test targets are the accepted bar. Worker + operator
model deepseek/deepseek-flash (registry renamed earlier in the program; the
runner's stale deepseek-v4-flash id was repaired 2026-09-23). cargoq /
watchdog / heartbeat alive - verify pids on pickup; heartbeat's runner-
revive is active and noisy; read watchdog.log before manual dispatch. The
operator runner (loop/operator_runner.ps1) was RESTARTED at this handoff;
its agent reads loop/OPERATOR_CHARTER.md fresh each cycle.

'''

lines[start:end] = [new_block]
io.open(path, 'w', encoding='utf-8', newline='').writelines(lines)
print('STATE.md volatile section rewritten;', len(new_block.splitlines()), 'lines')
