# WORK PACKET SPLINE-TRIM-EXTRUDE-ADMIT — admit the recorded mixed line+spline closed outline in the trim-extrude arm

Measured 2026-09-16 (fresh release pyd at HEAD, serial door runs, installed
pyd untouched):

- `hypercar/interior` refuses `E_UNSUPPORTED_ENVELOPE` / `non_canonical_carrier`
  at **phase: admission**, carrier `trim_prism`, verb `extrude`, via the
  record-time kernel consult (0.1 s). The row's blocking verb is
  `interior.py:820`: `_floor() -> bd.extrude(bd.Plane.XY.offset(FLOOR_BOT) *
  _floor_outline(), ...)` — a planar profile whose closed outline MIXES
  polyline and spline segments (reached from `build()` at `interior.py:985`).
- The door records such an extrude as one `trim_prism` row: `profile` (the
  line segments) + `trim_curve` (the closed outline samples) +
  `tolerance 1e-3` (`corpus/ttc/door.py:3617-3639`).
- The landed FHC-TRIM arm (`SolidSpec::TrimPrism` ->
  `trim_prism_spans(profile, trim_curve, trim_net)`, `bd_bridge.rs:871-885`
  and `:1459-1473`) refuses this recorded form at its admission/extraction
  gate. The register's category-4 note names the missing admission: "the
  corpus profile mixes Polyline + Spline so the door records a trim_prism
  row" (`loop/results/SURVEY-DOOR-ENVELOPE.json`, hypercar/interior).

```yaml
id:          SPLINE-TRIM-EXTRUDE-ADMIT
contract:    [SPLINE-TRIM-EXTRUDE-ADMIT]
class:       design
crates:      [truck123d]
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/spline_trim_extrude.rs
read_allow:
  - docs/F1_HYPERCAR_GAP_REGISTER.md
  - loop/results/SURVEY-DOOR-ENVELOPE.json
tests_required: [truck123d/tests/spline_trim_extrude.rs]
anchors:
  - {id: A1, min: 4, cmd: "grep -cE 'trim_prism_spans' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 8, cmd: "grep -cE 'SolidSpec::TrimPrism' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 20, cmd: "grep -cE 'trim_curve' truck123d/src/bd_bridge.rs"}
budget:      {turns: 40, ctx_tokens: 130000}
```

Anchors measured 2026-09-16 at HEAD `237851bd` (A1=6, A2=11, A3=36).
Re-measure EVERY anchor at dispatch (the kernel chain is landing into
`bd_bridge.rs` ahead of this packet).

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **Mixed outline admitted as recorded.** The trim-extrude extraction
   admits a closed outline whose segments mix line edges and spline edges
   (the recorded `profile` + `trim_curve` form), reusing the landed
   per-edge reconstruction — the chord-length clamped cubic through the
   recorded samples (`SpanPoly3` machinery, the same convention the lathe
   arm and the loft arms reconstruct with) for the spline segments, and the
   landed line-segment reconstruction for the line segments. The outline is
   NEVER resampled, flattened, or approximated; a segment count or
   parameterization mismatch across the reconstruction refuses typed naming
   the open carrier.
2. **Already-admitted trim prisms are untouched.** Every trim_prism row
   that certifies today must certify with bit-identical facts. The widened
   vocabulary engages only where the arm today refuses the mixed form.
3. **Exactness of the extracted 2-cycle.** The extracted tensor-Bernstein
   2-cycle (the profile loop and its normal offset, the landed FHC-TRIM
   discipline) stays exact through the mixed reconstruction; the planar
   cap/cap-flux forms stay the landed closed forms.
4. **Refusals stay typed and named.** A non-closed outline, a degenerate
   segment (zero length), non-finite samples, or a downstream
   `volume_facts` refusal refuses typed through the landed vocabulary —
   never a guess, never a silent fallback to approximation.
5. **No public-signature changes.** `bd_facts` JSON-in/JSON-out stays;
   `trim_prism_spans` may gain internal capability but its contract for
   existing rows is unchanged.
6. **If the recorded interior row's actual structure differs from this
   description** (the worker READS the recorded node through the door arm
   cited above before coding), record the measured deviation in RESULT and
   proceed only while staying inside judgement 1's scope: same carrier,
   same recorded discipline, wider admitted vocabulary. A fix that needs a
   NEW carrier vocabulary is out of scope — stop and record typed evidence.

## Done-when

1. `cargo check -p truck123d --tests --locked` green; `cargo fmt --all --
   --check` clean.
2. New suite `truck123d/tests/spline_trim_extrude.rs` green (NEW FILE: no
   `unwrap`/`expect` in helpers without a same-line justification):
   (a) a synthetic mixed line+spline closed outline (>= 2 spline segments,
   >= 2 line segments) extrudes through the trim-extrude arm and its facts
   match an independent prism-moment derivation (the landed
   moment-derivation test pattern);
   (b) an all-line trim prism takes the existing path with bit-identical
   facts (regression pin);
   (c) a spline-segment boundary point lands exactly on the reconstructed
   curve (exactness assert, `// H-3` only on the float-equality form);
   (d) a non-closed outline refuses typed.
3. Existing suites green unmodified: `trim_prism_extrude_admission`,
   `trim_extrude_envelope`, `facts_cache`.
4. Door probe re-run (fresh python, serial, staged release pyd), recorded
   in RESULT: `hypercar/interior` — the `phase: admission` refusal must be
   GONE: the row either CONSTRUCTS or refuses typed from a LATER stage,
   with the wall recorded.
5. `RESULT.json` at the worktree root. **COMMIT the work BEFORE writing
   RESULT.json.**

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the
queue shim). Do not invoke cargo by absolute path. H-3: float comparisons
in tests take a same-line `// H-3` opt-out. Do not edit `vendor/truck/**`
or `corpus/ttc/**`. Door runs are serial, never concurrent.
