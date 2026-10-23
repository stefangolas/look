# WORK PACKET TT-4 — the certified face arrangement: adoption (D6 Option B) + the A2 partition driver

Status: **READY, HELD** (authored 2026-10-23; dispatches when TT-3 +
TQ8 land — their write sets overlap this packet's). Governing:
docs/TRACE_TOPOLOGY_THEORY.md TT-3 Addendum (A1–A5 binding) + §5
(partition identity) + §12 (cell regularity); D6/Option B is the owner
ruling. Base: current integration/kernel-bg.

```yaml
id: TT-4
class: mechanical
crates: [truck-shapeops, truck123d]
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/arrangement.rs
  - vendor/truck/truck-shapeops/src/boolean/mod.rs
  - vendor/truck/truck-shapeops/src/boolean/nary.rs
  - vendor/truck/truck-shapeops/src/boolean/cert_check.rs
  - vendor/truck/truck-shapeops/src/boolean/contact.rs
  - truck123d/src/atlas/arrangement.rs
  - truck123d/src/atlas/trace_tube.rs
  - truck123d/src/atlas/trace_march.rs
links: [B3-contact, R2-contact]
target_level: 3
island: false
```

## Contract

D6/Option B: the oracle-side arrangement machinery moves into production
by E0-move + domain proof, conditioned on the soundness gates — all now
satisfied: GO-2 (PZ-73, landed), GO-4 (TQ8, landing), GO-1 (D6, ruled).
The moved modules are named exactly: `atlas/arrangement.rs::build`
(projected traces with certified tubes -> faces + Euler check),
`trace_tube`, `trace_march`. The checker-first rule holds: TT-3's
`check_graph`/`check_partition`/`check_exclude` are the admission
authority for everything the adopted engine emits.

## Task

1. **The E0-move + adapters**: move the three named modules into
   `truck-shapeops/src/boolean/arrangement.rs` (new; H-1 deny; the
   module is the adopted engine). Bodies move unaltered (E0); the
   adapters convert at the seam: the engine's trace-polyline input comes
   from the landed CertifiedTraceChain/GraphCell data (NOT re-derived);
   the engine's faces + Euler-check output feeds the partition driver.
   The atlas originals become `pub use` re-export shims or are deleted —
   the oracle keeps its differential value for everything NOT moved.
2. **The A2 partition driver**: over each crossed face pair's domain,
   produce the finite closed-cell cover with EXACTLY one LeafKind per
   leaf {Exclude, Graph, TypedU}: Exclude leaves via the landed
   Bernstein/Krawczyk Nonzero predicates; Graph leaves from TT-3's
   GraphCells; TypedU leaves with certified enclosures for the residue.
   Closed cells with explicit boundary ownership (an almost-everywhere
   cover is rejected — A2). Every emitted leaf passes `check_partition`;
   every Graph leaf passes `check_graph`.
3. **The face-arrangement outcome (the build spec's TT-4 test)**: the
   mono pair's crossed faces subdivide into certified cells whose
   boundary cycles close and whose union recovers the face. The Euler
   check runs per face. TraceFold vertices per the F2 narrowing (scalar
   folds; full-projection degeneracies are singular charts).
4. **Differential + anchors**: the analytic box row stays bit-identical;
   the mono census histograms stay unchanged in their classes (the
   partition ADDS cell data; it never alters acceptance/refusal
   decisions); determinism 2x.
5. **Honest scoping**: the projection theorem (A3) is NOT this packet —
   the 4D-complete arrangement and the 2D face arrangement are related
   by the A3 obligations, which this packet's outcome table treats as
   follows: cells are certified in the PAIR domain; the face-domain
   projection claims wait for A3 and are not made here.

## Pre-registered outcome table

| Observation | Meaning | Next move |
|---|---|---|
| The engine adopts; the mono pair's crossed faces partition with all leaves checked; Euler closes | TT-4 done; R3's cover can go Complete on the partition identity | book TT-6 (the vertical slice) |
| The moved engine's predicates disagree with the landed chain data on the real pair | the oracle and production measure differently — a soundness-class finding | STOP; differential diagnosis before any further tranche |
| The partition cannot close (residual leaves stay TypedU on the real pair) | the honest measured frontier: which regions refuse certification | report the TypedU share; TT-7 commissioning becomes an owner decision with numbers |
| An adopted helper fails GO-2/GO-4 conditions on real inputs | the adoption gates bite on data the oracle never saw | STOP; the helper is fixed under its E-class before anything builds on it |

## Done-when

- The three modules live in truck-shapeops with E0-move provenance; the
  adapters compile against the landed chain types.
- The partition driver emits the A2 cover on the real mono pair; every
  leaf passes its checker; the boundary-cycle + union-recovers-face test
  passes per crossed face (or the TypedU residue is itemized).
- Analytic row bit-identical; mono histograms class-unchanged;
  determinism 2x; fmt/check green; shapeops + truck123d lib green.
- RESULT.json at the worktree root; no file outside write_allow touched.
