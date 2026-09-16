# WORK PACKET DOOR-ENVELOPE-GATE-WIDEN â€” stop refusing rows the kernel can already answer

The SURVEY-DOOR-ENVELOPE survey (filed, `loop/results/SURVEY-DOOR-ENVELOPE.json`)
classified 10 F1 rows as `STALE_GATE`: their door-level construction
gates refuse `unsupported_envelope` even though the machinery behind
the gates has since landed. The rows: beam_wing, drs_actuator,
drs_flap, power_unit, rear_wing, steering_rack, track_rod_left,
track_rod_right, front_wing, halo. OWNER DIRECTIVE: these are valid
parts; the door must stop pre-refusing and let the kernel decide.

```yaml
id:          DOOR-ENVELOPE-GATE-WIDEN
contract:    [DOOR-ENVELOPE-GATE-WIDEN]
class:       design
crates:      [look]
depends_on:  [MEM-1-SUBDIVISION-HIERARCHY]
write_allow:
  - corpus/ttc/door.py
read_allow:
  - loop/results/SURVEY-DOOR-ENVELOPE.json
  - docs/TTC_CENSUS_FINAL.md
  - docs/HANG_DIAGNOSIS_MEMBERSHIP_PROFILING.md
  - corpus/ttc/trees
tests_required: []
anchors:
  - {id: A1, min: 6, cmd: "grep -cE 'unsupported_envelope' corpus/ttc/door.py"}
  - {id: A2, min: 3,  cmd: "grep -cE 'trim_prism' corpus/ttc/door.py"}
  - {id: A3, min: 3,  cmd: "grep -cE '_loft_row' corpus/ttc/door.py"}
  - {id: A4, min: 2,  cmd: "grep -cE 'non_canonical_carrier' corpus/ttc/door.py"}
budget:      {turns: 50, ctx_tokens: 150000}
```

Anchors measured 2026-09-16 at the MEM-1 merge HEAD (A1=6, A2=3,
A3=3, A4=2). Re-measure at dispatch.

## The three gate sites (from the survey; verify each before editing)

1. **`door.py:3668` â€” `def loft(...)` / the loft recording arm**, and
   **`door.py:3709` â€” `_loft_row`** including the closed-loop seam
   gate (`closed=True` answered only when the recorded section
   sequence is loop-closing). The kernel loft row machinery is landed
   (MONO-2 canonical convention) and the membership funnel that
   consumes lofted operands is landed (MEM-1). The gate must consult
   the kernel regime instead of refusing from the door's own carrier
   list: hand the recorded loft row to the kernel facts path and let
   ITS typed refusal (if any) be the row's answer. Halo's
   closed-loop seam case: widen only the door-side pre-refusal; the
   kernel's own seam handling decides.
2. **`door.py:3632` â€” the trim_prism extrude admission**
   (`_kernel_facts(... verb="extrude", carrier="trim_prism", ...)`) â€”
   the swept-pair admission it consults is landed
   (FHC-G17-TRIM-PRISM-EXTRUDE-ADMISSION) and MONO-8 widened the
   facade consult. Where the door still pre-refuses a trim_prism
   extrude before this call, remove the pre-refusal and let the
   `_kernel_facts` admission answer.
3. **The row-level `unsupported_envelope` gate** (the
   `{"case": "unsupported_envelope", "envelope": "non_canonical_carrier"}`
   refusals, 15 sites): for each of the 10 survey rows, the row's
   first blocking verb must stop answering `unsupported_envelope` and
   instead emit the recorded row so the kernel engine evaluates it.

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **Widening is conservative**: a widened gate REMOVES a door-side
   pre-refusal and lets the kernel answer; it never asserts a row
   will construct. Kernel-stage typed refusals are valid outcomes and
   are recorded verbatim.
2. **No corpus tree edits**: `corpus/ttc/trees/**` is read-only. Only
   `corpus/ttc/door.py` changes.
3. **The door's recording semantics are untouched**: recording arms
   keep recording the same node shapes; only the refusal decisions
   widen. A refusal the KERNEL emits keeps its full typed payload
   (the door's `_augment_refusal` threading stays).
4. **Per-gate verification before widening**: for each of the three
   sites, confirm the landed machinery it consults (MONO-2 loft, FHC-G17
   trim_prism admission, MEM-1 funnel) actually handles the surveyed
   carriers â€” if a carrier is genuinely unsupported by landed
   machinery, do NOT widen that case; leave the typed refusal and
   record it in RESULT notes as still-stale (honest negative).
5. **Every edited gate is exercised**: the 10 rows are re-run through
   the door after widening; the RESULT records row -> verdict + wall.

## Done-when

1. `cargo check -p truck123d --tests --locked` green (unchanged tree;
   the gate is that nothing else broke).
2. The 10 rows re-run through the door (`python door.py --engine truck
   <tree> <module> <entry> <args_json> <stl>`, fresh python per row,
   serial, 120 s cap): NO row answers `unsupported_envelope` anymore.
   Each row: CONSTRUCTS (ok + STL + facts), or a kernel-stage typed
   refusal, or a 120 s ceiling record (a ceiling record on any row is
   a FAIL of this packet's headline obligation and must be called out
   in RESULT notes).
3. The rows that construct: walls recorded. The rows that refuse:
   refusal case recorded verbatim.
4. No other row regressed: spot-check f1/monocoque (must still answer
   its MEM-1-era verdict) and one canonical row (must stay green).
5. `RESULT.json` at the worktree root.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS
the queue shim). Do not invoke cargo by absolute path. Do not edit
`corpus/ttc/trees/**` or `truck123d/**` â€” this packet is door.py only.
