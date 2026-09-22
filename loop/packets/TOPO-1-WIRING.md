# WORK PACKET TOPO-1-WIRING — the SCT B4 gate before the direction dovetail

TOPO-SEED-1 integration packet 1 (docs/TOPO_SEED_1_INTEGRATION_MAP.md, theorem
sections 10-12). Wires the landed SCT-CONE decision procedure into the
characteristic leaf path immediately before the direction dovetail, consumes
the landed CERT-ATLAS `DerivativeBounds` fact for the Jacobian, adds the
routing counters, and preserves the dovetail byte-identically as the fallback.
Owner directive 2026-09-21: ship the monocoque/engine_cover speedup.

```yaml
id:          TOPO-1-WIRING
contract:    [TOPO-1-WIRING]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-W4-SCT-CONE, LP-W4-CERT-ATLAS]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_w4_sct_cone.rs
read_allow:
  - docs/TOPO_SEED_1_INTEGRATION_MAP.md
  - docs/EXCLUSION_FIRST_WAVE_END_READOUT.md
  - docs/EXCLUSION_FIRST_BUILD_SPEC.md
  - truck123d/src/atlas/tangent_cone.rs
  - truck123d/src/atlas/patch_atlas.rs
  - truck123d/src/atlas/margin.rs
tests_required: [truck123d/tests/lp_w4_sct_cone.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn seed_pair_inner' truck123d/src/atlas/characteristic.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'tangent_cone::decide_sct\(' truck123d/src/atlas/characteristic.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'FactKind::DerivativeBounds' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn format_sct_route_diag' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 3, cmd: "grep -cE 'census.dovetail_entered = 1' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 24, ctx_tokens: 70000}
```

## Provenance (recorded)

The diff was implemented by the MAIN SESSION per the owner's explicit
"ship them now" directive (2026-09-21), then formalized through this packet:
the packet gates (anchors, scope guard, write_allow, done-when) are evaluated
against the main-session diff exactly as they would be against a worker's.
This is an operator-style full-adjudication landing (the SIGMA-MIN precedent);
TOPO-2 and onward return to worker authoring.

## Pre-made judgements

1. **NoCurve rides the landed certified-empty channel.** `decide_sct` returns
   NoCurve only with regularity + NLT witness + exhaustive transverse boundary
   + roots == 0: no curve, no closed loop, and (by regularity) no interior
   critical points can exist. Returning `SeedSet{boundary: [], critical: []}`
   with `leaf_excluded_certified = 1` (the A3 absence channel) is sound and
   the pair accounting is unchanged.
2. **k=1 keeps the dovetail.** A single-component leaf can still contain an
   interior critical seed (a fold with two boundary crossings), and with the
   tracer unwired the pipeline cannot emit a fold-free certificate without
   searching. Skipping the dovetail on k=1 risks a certified-set SHRINK
   (candidate 43's two seeds), so k=1 counts `cone_k1` + `dovetail_entered`
   and proceeds unchanged.
3. **Harness compat**: the `tangent_cone` module declaration and every
   consumer are `cfg(not(test))` with inline qualified paths (the SIGMA-MIN /
   E5 pattern) — the established `#[path]` spine harnesses compile this leaf
   without `atlas::margin`, so test builds keep the landed arm byte-identical.
4. **The Hull fact stays unwired at this seam** (recorded): `pair.hull_prune`
   is the T2 no-loop device, not a no-curve hull separation — wrong premise
   semantics for `hull_separated`; the front gate upstream is its consumer.
   `DerivativeBounds` IS wired: it is the leaf Jacobian, and a
   transversal-certified ancestor enclosure is decisive for every descendant
   (enclosure over a superset is valid on subsets; `contains_node` is the
   meet).
5. **Refusal vocabulary untouched**: `SeedDirectionUnresolved` and every typed
   refusal keep their meaning; the gate only converts previously-refused
   leaves into certified-empty leaves (equal-or-grown).

## Done-when

1. `cargo fmt --all -- --check`; `cargo check -p truck123d --locked
   --all-targets`; `cargo clippy -p truck123d --locked --lib` green.
2. The suite gains `the_sct_gate_is_wired_before_the_dovetail` (source pins +
   the gate-precedes-dovetail ordering assertion), green.
3. Existing suites green UNMODIFIED; `--lib` green with the interpreter
   directory on PATH (the recorded python314.dll trap).
4. The routing counters are additive through `accumulate_seed_census`,
   mirrored into `PairProjectionCensus` (mirror + merge), and emitted
   per-pair-immediately as `sct_route_diag` in BOTH the certified and refused
   arms.
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT). Acceptance re-run: `f1/monocoque` + `f1/engine_cover` census rows
   post-landing, with `sct_route_diag` visible on the trace.

## Stop conditions

- `certified_shrink`: any fixture's certified set shrinks - STOP immediately.
- `refusal_drift`: a typed refusal class changes meaning - STOP.
- `anchor_mismatch`: any anchor below min - STOP.
- `scope_guard`: >350 production LOC - STOP and record.

## House rules

H-3 same-line opt-outs; `vendor/truck/**` untouched; RESULT.json at the
worktree root, committed before writing it.
