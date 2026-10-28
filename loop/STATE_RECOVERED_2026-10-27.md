# STATE text lost to the register_claims.py splice bug (recovered 2026-10-27)

`loop/register_claims.py` overwrote, after its splice, as many STATE lines
following the register as it had inserted (fixed 2026-10-27: the slice now
uses the pre-splice register length). The lines below are every line the
two affected commits REMOVED from loop/STATE.md, verbatim, per hunk, in
file order. Some hunks also carry intended edits (the -/+ hunks at the
register), so a few removed lines here were deliberately replaced, not
lost; the register entries themselves are intact in STATE. Fragments still
in STATE (e.g. a stray "discipline.)" line after the staleness notice) are
the tails of blocks recovered here.

## e5e6af4e - claims architecture commit (RZ-75, RZ-76, TT-6 registered)

### hunk `-5,10 +4,0` (pure deletion)

````text
**STALENESS NOTICE (2026-10-26, rule 8): C-3, C-4, C-5, C-6, C-7 and
C-10 cite arrangement.rs / carrier_bspline.rs at 16bb12b5; RZ-75
changed both files (merge 7bce4dbc). Those claims drop to
Inconclusive(stale) until re-read. Substance guidance: C-6 (the
natural-interval-extension predicate) is also SUPERSEDED in substance
- the drive now uses the sub-net hull (C-13); C-10 (the existing
RationalPatch::enclose) needs a fresh read before anyone cites it;
C-3/C-4/C-5 described the pre-fix drive walk and matter only as
history. C-2/C-8 carry M_ARTIFACT format warnings (cosmetic lint
debt; the artifacts are the committed RESULTs).**
````

### hunk `-132,4 +159,0` (pure deletion)

````text
**ROADMAP SOUNDNESS AUDIT + RZ-75 AMENDMENT 1 (2026-10-25 evening, main
session, owner-requested). Read before adjudicating TT-6 or dispatching
RZ-75.** No source edits; read-only audit of the code, RZ-72/73 and TT-5
results, and TT-6's live journal.
````

### hunk `-137,17 +161,10` (mixed: 10 lines added in the same hunk)

````text
1. **rho_f = 1.0 is ONE cell.** Measured from RZ-73-RESIDUE.json by 4D
   measure, not count: residue #0 = `[0, 0.9999999] x [0,1]^3`, measure
   0.9999999; the other 81 cells total ~1e-7 and all lie in the slab
   u in [0.9999999, 1]. Every count-based read so far (82 TypedU, "81/82
   regular-but-unexcluded", 2.36% leaf share) describes ~1e-7 of the
   domain. RZ-73's classification is correct for those 81 cells and
   irrelevant to the wall.
2. **Cell #0's "boundary" label is an instrument artifact.** The drive
   DID visit it (TT-5 @8192: cells_evaluated 16457 = 2x8192 + 73 initial
   pieces; cells_subdivided 8192 — budget fully spent; cell #0 is one of
   the 73, sorted first, fair FIFO). `partition_pair` carves TypedU only
   by Exclude/Graph leaves, never by drive residues, so ~4.9k terminal
   drive cells inside cell #0 coalesce into one uncarved partition cell;
   `census_pair` (arrangement.rs ~3074-3086) finds no single drive
   residue covering it and falls back to `Boundary`. (I first read the
   label as "the drive never visited cell #0" — REFUTED by this audit
   before it reached a packet; recorded per the fifth-correction
````

### hunk `-224,16 +240,0` (pure deletion)

````text
**Distance, honestly:** the pair-level wall is one predicate + possibly
one producer, not open mathematics. One real pair at rho_f ~ 0: ~1-2
packet cycles under D5a, ~3-4 under D5b. The sweep's cost on the real
domain is UNMEASURED (TT-5's 154-pair sweep tripped its 5x STOP while
effectively excluding only slivers; 124-pair sweep: 46,170 TypedU
partition leaves, rho_f = 1.0). Then multi-face, R4-R9 (never exercised
on real data), mono end to end; hypercar (1494 crossed faces),
engine_cover (RZ-74), track_rod (TT-8, owner-gated) after.

**NEXT (in order) — SUPERSEDED by the decision tree below: do the
in-session M1/M2 probe BEFORE RZ-75 dispatches.** (1) let TT-6 finish;
adjudicate at the whole-domain-hole row; (2) free disk; (3) M1 + M2
in-session; (4) RZ-75 dispatches on the branch the probe selects; (5)
census V8 only after RZ-75, reading rho_f, never leaf share.

### THE MEASURE-WALL DECISION TREE (for packet authoring; 2026-10-25)
````

## 2fa50bcf - TT-6B + RZ-77 bookkeeping

### hunk `-247,23 +282,0` (pure deletion)

````text
**A. KNOWN FOR CERTAIN (code read + recorded data; do not re-litigate):**

| # | Fact | Evidence |
|---|---|---|
| K1 | Cell #0 carries 0.9999999 of the 4D measure; the other 81 TypedU cells total ~1e-7, all in the slab. rho_f=1.0 IS cell #0. | volumes summed from loop/results/RZ-73-RESIDUE.json |
| K2 | The drive EVALUATED cell #0 (it was one of 73 initial pieces, sorted first, fair FIFO; budget fully spent). | TT-5 counters @8192: cells_evaluated 16457 = 2x8192 + 73; cells_subdivided 8192; `drive` and `partition_pair` subtract the same Graph boxes (arrangement.rs ~2851-2926, ~2327-2390) |
| K3 | Cell #0's "boundary" cause label is a FALLBACK artifact: partition TypedU is carved only by Exclude/Graph leaves, never by drive residues, so ~4.9k drive residues inside cell #0 coalesce into one partition cell; `census_pair` finds no single covering drive residue and labels it `Boundary`. | arrangement.rs ~3074-3086 |
| K4 | The drive's "Bernstein" predicate is the NATURAL INTERVAL EXTENSION sum_i w_i P_i [B_i(u)][B_j(v)] (basis ranges taken independently), NOT a control-net hull. Width scales with absolute coordinate magnitude; not translation-invariant. Sound (over-wide), weak. bernstein_exclusions = 0 of 16457. | carrier_bspline.rs `bernstein_exclusion` ~1590 -> `interval_jacobian` ~923 -> `RationalPatch::interval_jet` ~513; TT-5.json counters |
| K5 | The Krawczyk wrap is SOUND for any preconditioner (mean-value argument) but structurally weak on wide 4D cells: J is 3x4, so I - A J(Q) keeps a unit eigenvalue along ker J. All 3388 exclusions are Krawczyk, all in the slab. | carrier_bspline.rs `krawczyk_exclusion` ~1620; TT-5.json |
| K6 | All 6 Graph cells (the traced chain) lie in the slab. | Graph priority 1 > TypedU 0 in `partition_pair`; cell #0 is an uncarved box, so no Graph box overlaps its interior |
| K7 | Cell #0 is rank-definite (all four 3x3 DF minors exclude 0) and its residual enclosure touches/straddles 0 (gap_sq_lo = -3e-323). No tangency on this pair; TT-7 not needed here. | RZ-73-RESIDUE.json residue 0 |
| K8 | The correct enclosure already exists: de Casteljau restriction of each homogeneous net to the cell + per-coordinate hull. | truck123d/tests/coincidence_diagnostic.rs `restrict_matrix` ~1409, `bernstein_hull` ~760, `patch_box` ~1469, `certified_residual` ~1486 |
| K9 | TT-6's real-face accept is near-vacuous: `rho_f=0.9999999985`, five stages accept, all 6 graph cells overlap the hole projection; cell #0 projects onto ~the whole left face. | slot 4 events.jsonl (TT6 probe lines) |
| K10 | Theory (TT-3 + A3 Addenda, GO-5) and build spec show no defect; they specify Bernstein-HULL exclusion. | docs/TRACE_TOPOLOGY_THEORY.md, docs/TRACE_TOPOLOGY_BUILD_SPEC.md §7 TT-5 |

**B. NOT KNOWN — what must be measured (all on this one pair; cheap):**

- **M1 — is the weak predicate sufficient to explain cell #0?** Take
  cell #0's sub-cells at the drive's actual resolution (~7 levels deep,
  ~1/4 per axis; also one level finer). For each, compute (i) the
  drive's `interval_jet` residual enclosure, (ii) RZ-73's sub-net hull
  enclosure. Report: fraction excludable by each, by measure and count;
  the ratio of enclosure widths.
````

### hunk `-278,13 +290,0` (pure deletion)

````text
**C. DISCRETE OUTCOMES:**

- M1-A: the hull excludes most of cell #0 at the current depth -> the
  predicate is THE cause; porting the hull is the main fix.
- M1-B: the hull also fails at that depth -> the sheets are close
  relative to cell size; the hull is necessary but insufficient;
  refinement order/budget becomes the problem.
- M1-C: (after the port) a cell with a certified positive hull bound
  still refuses -> admission plumbing (D3); fix in scope.
- M2-X: the curve lies in/along the u = 1 edge slab -> cell #0's interior
  is curve-free; exclusion alone can drive rho_f to a thin band at the
  edge.
- M2-Y: the curve crosses cell #0's interior -> the chain certifies only
````

