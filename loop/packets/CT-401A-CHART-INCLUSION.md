# WORK PACKET CT-401A-CHART-INCLUSION — the Krawczyk chart certificate C1 (P7, first obligation)

Build-spec Wave 4. One obligation: given a seed point on a certified
transversal contact curve, produce a Krawczyk inclusion certificate
proving a unique curve branch passes through a parameter box — the C1
chart. This adapts the LANDED BG-CK Krawczyk machinery (interval
Newton on the contact system F(x, y, t) = 0 built from the CT-000
residual model) to the three-variable contact setting; the worker
churns, the mathematics is fixed by spec §8 (parametric certified
graph charts) and the house Krawczyk conventions.

```yaml
id:          CT-401A-CHART-INCLUSION
contract:    [CT-401A-CHART-INCLUSION]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-000-ATLAS-CONTRACT-SHIM]
write_allow:
  - truck123d/src/atlas/chart_inclusion.rs
  - truck123d/tests/atlas_chart_inclusion.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_chart_inclusion.rs]
anchors:
  - {id: A1, min: 1,  cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 7,  cmd: "grep -cE 'TraceSpanResidual' truck123d/src/atlas/contract.rs"}
  - {id: A3, min: 27, cmd: "grep -cE '\\bpub (struct|enum|fn|trait)\\b' truck123d/src/atlas/scheduler.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchors measured 2026-09-15 against the tree with CT-000/101/201/202/
220/300 landed. **Re-measure at dispatch.**

## Pre-made judgements

1. **The chart domain is the parameter box; the certificate is the
   Krawczyk operator containment.** `K(X) ⊆ interior(X)` proves a
   unique branch point in X; the interval Jacobian ∂F/∂(x,y,t) is
   evaluated outward-rounded over X; the preconditioner is the interval
   midpoint inverse (house convention — do NOT invent a new
   preconditioner).
2. **Marching-coordinate selection is deterministic** (spec: the
   coordinate with the largest interval midpoint derivative magnitude;
   ties broken by index order). The chart records its marching
   coordinate — CT-402's continuation consumes this record.
3. **The seed's validity is the caller's problem**: this packet's API
   takes a certified seed (a point where F = 0 is already proven, e.g.
   from the admission path) and certifies the LOCAL branch. Seed
   discovery is not an obligation here.
4. **Degenerate Jacobians refuse**: if the interval midpoint inverse
   contains a zero or the Krawczyk test fails, the answer is
   `NoChartCertificate` — never a smaller-box retry loop inside this
   packet (the CALLER may subdivide and re-ask; that loop is CT-402's).

## Done-when

1. `cargo test -p truck123d --test atlas_chart_inclusion --locked`
   green: (a) two transversally-intersecting boxes certify a chart
   through a known intersection edge — the certificate's containment
   is asserted; (b) a tangential contact (curves merging) refuses with
   `NoChartCertificate` — the adversarial fixture; (c) determinism:
   the same seed certifies to the bit-identical box on repeated runs;
   (d) a known plane-plane line intersection certifies with the
   marching coordinate = the line direction's dominant axis (checked
   explicitly).
2. fmt clean; `clippy -p truck123d --lib` clean on the diff.
3. `RESULT.json` AT THE WORKTREE ROOT, including the observed
   containment ratio (Krawczyk box / seed box) per fixture — the
   tightness telemetry the sizing law consumes.
