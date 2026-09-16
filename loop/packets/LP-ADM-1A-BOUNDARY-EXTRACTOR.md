# WORK PACKET LP-ADM-1A-BOUNDARY-EXTRACTOR — neutral certified loft boundary extraction (inert refactor)

Theory: `LP-ADM-1` (owner-authored). This is part 1 of 2: the
extraction refactor with ZERO behavior change. The boolean-admission
widening is LP-ADM-1B (separate packet, this one lands first).

Fact established at scoping: `spline_loft_volume_rows`
(bd_bridge.rs) already emits `Vec<crate::python::binding::VolumeRow>`
— exactly the funnel's patch representation — and the single-solid
arm `certified_spline_loft_volume` consumes them THROUGH THE PYTHON
BINDING (`crate::python::binding::volume_facts(row)`, one interpreter
round-trip per row). This packet makes the decomposition a neutral
internal extractor with two consumers and removes the Python hop.

```yaml
id:          LP-ADM-1A-BOUNDARY-EXTRACTOR
contract:    [LP-ADM-1A-BOUNDARY-EXTRACTOR]
class:       design
crates:      [truck123d]
depends_on:  [MEM-3-FUNNEL-ORDERING]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lpadm_boundary_extractor.rs
read_allow:
  - docs/RATIONAL_PATCH_FLUX_DESIGN.md
  - truck123d/src/binding.rs
tests_required: [truck123d/tests/lpadm_boundary_extractor.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bfn spline_loft_volume_rows\\b' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE '\\bfn certified_spline_loft_volume\\b' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE '\\bfn cell_flux_certified\\b' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'pub struct VolumeRow' truck123d/src/binding.rs"}
budget:      {turns: 50, ctx_tokens: 150000}
```

Anchors measured 2026-09-16 at the MEM-2/GATE-WIDEN merge HEAD
(A1=1, A2=1, A3=1, A4=1). Re-measure at dispatch.

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **One extractor, two consumers.** Refactor
   `spline_loft_volume_rows` into `spline_loft_boundary_rows`
   returning the row list PLUS the structural metadata the boolean
   path needs (per-row provenance: loft span index, section span
   index, role side/cap, edge ids per the LP-ADM-1 section 9
   `EdgeId = (LoftId, station/span, section span, role)`). The
   single-solid arm `certified_spline_loft_volume` becomes a consumer
   of the same extractor. NO second decomposition algorithm.
2. **The Python hop is removed from the certification path.**
   `certified_spline_loft_volume` currently calls
   `crate::python::binding::volume_facts(row)` per row (an
   interpreter round-trip). Replace with the internal per-row patch
   volume certification the binding itself calls
   (`certify_patch_form` / the landed per-row path — the same
   computation `cell_flux_certified` uses). The single-solid volume
   bracket must be **bit-identical or provably tighter** (obligation
   3 below); if bit-identity cannot be preserved because the binding
   path rounds differently, STOP and record a QUESTION.md — that
   would be a soundness-relevant divergence, not a refactor detail.
3. **Cap rows materialized (LP-ADM-1 section 7).** The end caps,
   today a scalar flux term, are materialized as oriented planar cap
   rows decomposed from the recorded section `SpanPoly3` loops
   (pairwise interior-disjoint, union = the cap region), carried in
   the extractor's output with their own provenance. The single-solid
   arm KEEPS using the scalar cap term (inert; its regression oracle
   is obligation 4). The boolean consumer (1B) will use the rows.
4. **Structural seam provenance.** Adjacent side rows derived from the
   same source section-span curve carry matching EdgeIds with
   opposite induced orientation (LP-ADM-1 section 9). No numerical L4
   re-derivation for native seams; L4 remains available for imported
   edges.
5. **Row schema unchanged.** `VolumeRow` stays in binding.rs with its
   current fields; the extractor produces those structs directly
   (no JSON, no Value round-trips — the MEM-2 discipline). If the
   provenance metadata needs a home, add a SEPARATE parallel output
   struct; do not alter `VolumeRow`.
6. **Inert at the door.** No behavior change for any corpus row or
   facade consult. The door probe rows of MEM-2 must produce
   identical verdicts.

## Done-when

1. `cargo check -p truck123d --tests --locked` green.
2. `cargo test -p truck123d --test lpadm_boundary_extractor --locked`
   green, covering: (a) extractor output equals the old
   `spline_loft_volume_rows` rows bit-for-bit on synthetic loft
   sections (line profiles AND spline profiles), (b) cap rows tile the
   cap region with the recorded loop winding and reproduce the scalar
   cap flux within the certified bracket (the section-8 regression
   oracle), (c) every internal seam EdgeId matches its partner with
   opposite orientation, (d) provenance round-trips.
3. The single-solid loft volume bracket is **bit-identical** to the
   pre-change value on a corpus of synthetic lofts (line-line,
   spline-line, spline-spline sections; open AND a closed case
   refusing `open_smooth_loft` as today), and the Python-binding hop
   no longer appears in the certification path (assert: the binding's
   volume_facts is not called by the arm — a code-structure test or
   the removal itself).
4. Existing suites green unmodified (facts_cache, membership,
   membership_subdivision, the loft/loft-volume tests the tree
   carries).
5. `cargo fmt -p truck123d -- --check`; `cargo clippy -p truck123d
   --lib --locked` clean on the diff.
6. `RESULT.json` at the worktree root.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS
the queue shim). Do not invoke cargo by absolute path. H-3: float
comparisons in tests take a same-line `// H-3` opt-out. Do not edit
`vendor/truck/**` or `corpus/ttc/**`.
