# RATIONAL-PATCH-FLUX — formal problem statement and design scope (2026-09-16)

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Owner directive: monocoque and engine_cover are valid parts and must
CONSTRUCT. Today they refuse `E_UNSUPPORTED_ENVELOPE` on the
`spline_loft*spline_loft` carrier cell, after burning the funnel work
budget. This document states the formal problem and the design needs
for the packet that admits that cell. It is the design-scoping input;
the packet text follows once the open questions in section 5 are
settled.

## 1. What is already landed (the machinery inventory)

- **Single-solid loft volume certifies.** `certified_spline_loft_volume`
  (bd_bridge.rs) calls `spline_loft_volume_rows(sections)` — the lofted
  boundary IS decomposed into per-station rational tensor patch rows —
  runs each row through the per-row patch volume certification
  (`volume_facts`), sums the brackets, and adds exact planar end-cap
  terms. The extraction, the rational flux machinery
  (`cell_flux_certified`: unit-weight exact path, rational
  reciprocal-power path per Theorem 5.2, planarity router), and the
  seam/cap handling all exist **for the single-solid volume problem**.
- **The boolean funnel** consumes operands as `VolumeRow` patch sets
  and certifies a boolean's volume through the gate order extraction →
  transversality → solver (MONO-8's fixed gate order), with per-cell
  flux brackets (`cell_flux_bracket`), the membership classifier
  (MEM-1 subdivision funnel), and the retirement visit.
- **The ADM lemmas** (all landed): L1 extraction, L2 product, L3
  normal cone, L4 deflate-seam, L5 reciprocal (Theorem 5.2's
  reciprocal-power integral with the certified tail).

## 2. The gap, precisely

For a boolean `A op B` where A and B are `SolidSpec::Loft` carriers
with spline sections (`CarrierClass::Swept` per bd_bridge.rs:4345):

- The swept-pair extraction adapter (MONO-8) produces the operands'
  patch 2-cycles for translational swept carriers, but NOT for the
  multi-station spline interpolation surface of a Loft. The pair is
  therefore refused `E_UNSUPPORTED_ENVELOPE` /
  `NonCanonicalCarrier` at the facade/bd_bridge admission consult
  (bd_bridge.rs:828/864 class) — after the membership funnel has
  burned its work budget on a pair whose answer is decided by the
  gate.
- The per-row patch decomposition needed to consume a loft in the
  boolean funnel ALREADY EXISTS in the volume path
  (`spline_loft_volume_rows`). The boolean path simply never calls it.

So the problem is not new mathematics. It is: **route the loft's
landed patch decomposition into the boolean funnel's extraction
stage, and let the landed per-cell rational flux certify the rest.**

## 3. Formal problem statement

Let `A` and `B` be solids whose boundaries are given by the landed
certified smooth-loft arm: each boundary is a finite union of oriented
rational tensor-product Bernstein patches

    P_k: [0,1]^2 -> R^3,   P_k(u,v) = A_k(u,v) / W_k(u,v),

with `W_k > 0` (certified positive weight hulls per cell), plus planar
end caps, such that `spline_loft_volume_rows` + `volume_facts` yields
a certified bracket `[V_lo, V_hi]` for `Vol(A)` and `Vol(B)`.

**Problem.** For `op ∈ {union, subtract, intersect}`, compute a
certified bracket `[F_lo, F_hi]` for `Vol(A op B)` such that:

1. `Vol(A op B) ∈ [F_lo, F_hi]` — soundness is the existing funnel's
   (no new certification mathematics: the same per-cell flux brackets,
   the same membership/transversality gates, the same outward-rounding
   substrate);
2. the bracket is computed by the standard funnel gate order
   (extraction → transversality → solver), i.e. the operands enter as
   `VolumeRow` patch sets exactly like swept carriers do;
3. every refusal is typed and names its stage (extraction,
   transversality, weight-hull, seam, budget), and fires BEFORE
   unbounded work (MEM-3's ordering rule).

Decomposition of the requirement:

- **(E) Extraction adapter**: `Loft` operands enter the funnel by
  producing their patch rows via the SAME `spline_loft_volume_rows`
  decomposition the volume path uses (both operands, per MONO-8's
  "extract both operands' patch 2-cycles"), including the planar end
  caps as cap rows, with outward orientation signs consistent with
  the single-solid arm.
- **(T) Transversality gates**: the classifier (MEM-1) runs on the
  extracted rows; L3 normal cones supply the surface-regime evidence
  the transversality gate already consumes.
- **(F) Flux**: per patch cell, `cell_flux_certified` — unit-weight
  cells exact, rational cells via the reciprocal-power enclosure
  (L5), with L2 composing numerator/weight enclosures and L4
  certifying seam adjacency so the summed boundary integral does not
  leak across station seams.
- **(S) Summation**: the per-cell brackets sum with orientation
  signs into each operand's boundary flux; the boolean's volume
  bracket comes from the funnel's solver as it does for swept pairs
  today.

## 4. Design needs (the build inventory)

1. **The extraction adapter** (`Loft -> VolumeRow`s in the boolean
   path): call `spline_loft_volume_rows` (or its row-level refactor)
   from the funnel's extraction stage for `SolidSpec::Loft` operands;
   carry the end-cap rows; preserve orientation. Expected small — the
   decomposition exists; the work is the adapter + the admit consult
   widening (facade consult already admits funnel carriers).
2. **Cap rows**: the planar caps are exact (the volume arm already
   computes them); emit them as rows the funnel consumes.
3. **Seam evidence**: L4 deflate-seam certificates that adjacent
   station patches share their boundary curve within the certified
   tolerance — needed so the per-patch flux sum is the boundary
   integral. If the smooth arm's rows already satisfy the seam
   predicate (they do for the volume sum today), this is a
   re-export, not new math.
4. **Gate wiring**: the pair consult (`swept_pair_is_admitted` /
   bd_bridge admission) accepts the `Loft`-carrier cell once
   extraction succeeds; MEM-3's ordering guarantees the consult runs
   before any budget.
5. **Tests**: (a) analytic pairs — a loft that interpolates to a
   canonical shape (cylinder/cone equivalent sections) cut by a
   canonical solid must match the canonical funnel's bracket
   bit-for-bit at the same geometry; (b) the monocoque/engine_cover
   door rows construct under the 120 s ceiling with brackets; (c)
   soundness obligations re-run (hull superset, positivity
   inheritance); (d) every refusal path typed and named.

## 5. Open questions for the authoring session

1. Does `spline_loft_volume_rows` produce rows consumable as
   `VolumeRow`s directly (schema match), or is there a row-shape
   translation? (Determines whether this is an adapter or a
   refactor.)
2. Self-intersection / near-degenerate station geometry: the smooth
   arm refuses some shapes today (`open_smooth_loft`); the funnel
   inherits those refusals — confirm the refusal vocabulary maps.
3. Performance: the extracted patch count for corpus lofts (monocoque
   has two multi-station spline lofts) — the funnel's per-cell cost is
   measured; confirm the total stays under the 120 s ceiling with
   MEM-2's caches.
4. Whether the `RationalWeights` membership refusal (bd_bridge.rs:9157)
   blocks the classifier on these patches — the membership arm admits
   the non-rational carrier; if the loft rows carry non-unit weights,
   the classifier's rational arm must be exercised (it exists for the
   volume path; confirm the membership path shares it).

## 6. Expected size

Adapter + wiring + tests: **~600-900 LOC** (most of it tests and the
row-shape translation), provided section 5.1 answers "adapter" rather
than "refactor".
