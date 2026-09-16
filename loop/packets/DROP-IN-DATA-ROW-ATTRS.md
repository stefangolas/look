# WORK PACKET DROP-IN-DATA-ROW-ATTRS â€” answer the recording-era attribute probes from recorded carrier data

The SURVEY-DOOR-ENVELOPE survey (`loop/results/SURVEY-DOOR-ENVELOPE.json`)
classified 4 corner rows (f1/corner_fl, corner_fr, corner_rl,
corner_rr) as blocked by attribute probes the door-side kernel regime
cannot answer: `Face.faces` / `Face.bbox` (survey verb site
`corpus/ttc/trees/f1/src/lib/wheels.py:335`), `Plane.origin`,
`Edge.edge`. OWNER DIRECTIVE (R3 finding F3): these are marshalling
gaps, not geometry gaps â€” the recorded carrier data already contains
everything the probes ask for; the kernel-engine regime must answer
them from that data instead of raising AttributeError.

```yaml
id:          DROP-IN-DATA-ROW-ATTRS
contract:    [DROP-IN-DATA-ROW-ATTRS]
class:       design
crates:      [look]
depends_on:  [DOOR-ENVELOPE-GATE-WIDEN]
write_allow:
  - corpus/ttc/door.py
read_allow:
  - loop/results/SURVEY-DOOR-ENVELOPE.json
  - corpus/ttc/trees
  - docs/TTC_CENSUS_FINAL.md
tests_required: []
anchors:
  - {id: A1, min: 6, cmd: "grep -cE 'unsupported_envelope' corpus/ttc/door.py"}
  - {id: A2, min: 3,  cmd: "grep -cE '_loft_row' corpus/ttc/door.py"}
  - {id: A3, min: 2,  cmd: "grep -cE 'non_canonical_carrier' corpus/ttc/door.py"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchors measured 2026-09-16 (A1=6, A3=2, `_loft_row`=3). Depends on
DOOR-ENVELOPE-GATE-WIDEN because both packets write `corpus/ttc/door.py`
(serial, not merged). Re-measure at dispatch.

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **Marshalling only.** The four probes are answered from the
   already-recorded carrier/node data â€” no new geometry, no new
   kernel facts, no construction. `Face.faces`/`Face.bbox` answer
   from the recorded face carrier the node already carries;
   `Plane.origin` from the recorded plane record; `Edge.edge` from
   the recorded edge carrier.
2. **Drop-in semantics**: each answered probe must return exactly
   what the OCC-regime equivalent returns at that call site (same
   attribute name, same observable shape) so the unmodified corpus
   script continues. Where the OCC shape cannot be replicated from
   recorded data, that specific probe stays a typed refusal and the
   row keeps its honest answer (record in RESULT notes).
3. **No corpus tree edits**: `corpus/ttc/trees/**` read-only;
   `corpus/ttc/door.py` only.
4. **Exercised**: the 4 corner rows re-run through the door after the
   change; RESULT records row -> verdict + wall.

## Done-when

1. `cargo check -p truck123d --tests --locked` green (unchanged tree).
2. The 4 corner rows re-run through the door (`python door.py --engine
   truck trees/f1/src lib.wheels build '[]' <stl>` shape â€” see
   MANIFEST.json entries for exact module/entry), fresh python per
   row, 120 s cap: no AttributeError on the four probes; each row
   CONSTRUCTS or answers a kernel-stage typed refusal.
3. `f1/monocoque` and one canonical row spot-checked unregressed.
4. `RESULT.json` at the worktree root.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS
the queue shim). Do not invoke cargo by absolute path. Do not edit
`corpus/ttc/trees/**` or `truck123d/**`.
