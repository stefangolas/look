# Edge-case catalogue: F1 + hypercar (2026-11-08 .. 2026-11-22)

Status: working analysis, 2026-11-22. Sources: the commit messages on
`session/cover-domain` (each records cause and evidence), the STATE.md
handoff blocks, and session memory notes. "Cost" is a rough measure of how
long a case held a row: **S** under a few hours, **M** most of a day or
several commits, **L** multiple days or a dead-end detour first.

The point of the catalogue is the last section: the cases that took longest
mostly share a handful of shapes, and those shapes suggest structural fixes
rather than more one-off repairs.

---

## 1. The cases

### A. One geometric thing, two representations (identity / duplication)

| # | Where | Symptom | Root cause | Fix | Cost |
|---|---|---|---|---|---|
| A1 | F1 corners, many members | R3 slits, R6 "edge used 3x" | Two ids at one point: seed and arc point, or seeds of two leaves, within rounding but not unified | 5b235b10, 354f062b, 944db9e1, 93413788 (S9a: 1e-6 mm is one point) | L |
| A2 | F1 overlay (corner_fl m015, m022) | R4 "partner leaf" losses | One id placed at two uvs on one face (the tracer's uv vs the exact placement, 1e-5..1.2e-3 mm apart) | 5ef5ddd3 `unify_face_placements` | M |
| A3 | F1 details, steering_rack | R3 duplicate cells | A re-trace of an already-seeded arc kept as a second curve | 6d4768d0, ffcc8240 | M |
| A4 | F1 corners rear | R3 | Arcs against two coplanar partner faces are one curve, kept twice | c929b63f, 27d53809 | M |
| A5 | F1 drivetrain m031/m035/m036 | R6 at x = -3400 | A curved loft section edge became a straight chord on the host while the coplanar cap carried the true curve: one edge, chord vs curve | 5427591c (exact curved chords default) | L |
| A6 | F1 suspension_front | R4 | A cut merged from coincident copies of one curve must flip every leaf the copies came from (partner sets) | 4cc4aa38 | M |
| A7 | hypercar wheels | R1 "runs do not chain" | Arc endpoints recomputed from angles vs the neighbour line's authored endpoint (ulps apart; chaining is exact identity) | 0e1b2545 (S9a weld of arc ends) | S |
| A8 | hypercar powertrain | R6 | Two cylinder banks' coplanar end caps cut the block top along one line: two arcs for one line, never merged (the T-junction that would have joined them was dropped, see F2) | 43821553 | M |
| A9 | hypercar lighting | R1 "cap ring not simple" | Several spline runs concatenated into one trim curve, and the end lines recorded again as the profile: the ring retraced itself | 858cfe98 | S |
| A10 | hypercar interior, lighting, chassis | R1 / wrong volume | A face built as a half plus its mirror lists both halves the same direction | 5bce85ef, 1ed48a1a (ring order, exact net reversal) | M |
| A11 | hypercar aero, chassis | R3 stalls, seeds 1-58 mm off | Mirrored spline kept the other half's `tangents=`; and with tangent-true nets the kernel still has a samples-only interpolant elsewhere (one curve, two interpolants) | bf37425a (mirror fix; tangent nets opt-in, booked) | L |
| A12 | hypercar body (open) | R3 unpaired with curved overlay | A loft cap's curved rim and the band face sharing that edge disagree (0.5 mm and 14 mm) | open | L |

### B. Exact test applied to rounding-level data (tolerance scale)

| # | Where | Symptom | Root cause | Fix | Cost |
|---|---|---|---|---|---|
| B1 | F1 corners m007 (all four) | R2/R3 | An edge-face root a few ulps past a face's parameter seam failed a strict [0,1]^2 test; the README hypothesis named a stage four steps downstream | ae225757 | L |
| B2 | F1 corner m007, drivetrain m016 | R3 | A march that moves less than rounding from its seed is a point contact (1e-8 uv threshold too tight) | 83376ead, 2f55b908 | M |
| B3 | F1 several | R2 | Newton sitting on the curve at the rounding floor never "converged" (`near2` 1e-12) | 3a068f13 | S |
| B4 | F1 corner_fl/fr m015 | R3 | Coplanar join limit 1e-3 mm absolute; needed chord-relative (sag) | c5636569 | M |
| B5 | F1 sliver cells | R3 | Weld radius fixed in mm instead of relative to magnitude | 06281950 | S |
| B6 | hypercar body | R3 max_steps | March budget 2000 steps x 0.5 mm = 1 m; vehicle-scale planes are 4 m | 0e1b2545 (MAX_STEPS 20000) | S |
| B7 | F1 corner_rl m011 | regression | A 5e-2 sag ratio merged a real thin lens: coincidence tolerances must be rounding-level | reverted / documented | M |

### C. Degenerate or ill-conditioned parameterization

| # | Where | Symptom | Root cause | Fix | Cost |
|---|---|---|---|---|---|
| C1 | F1 airbox | R2 | Normal undefined at a degenerate chart corner (three collinear corners) | eddd4174 (limit normal), 3daf4f5f | M |
| C2 | F1 prism caps | R3 | A cap triangle carried as a quad with a collapsed edge | 0aee0ffa (affine triangle net) | M |
| C3 | hypercar chassis, aero | R3 step-floor stalls | A loft cap's ruled ear chart folds (or comes within a degree of folding) where the rim tangent leaves near the ear's chord | 7f8c0264 (re-clip folded caps); aero's all-fold cap was really A11 | L |
| C4 | hypercar chassis | R3 | March stalls on a near-degenerate partner chart; three solver-side fixes tried, none moved it, the fold was upstream | reverted, then C3 | L |

### D. Coincident / coplanar / edge-on-face geometry (positive-dimensional contact)

| # | Where | Symptom | Root cause | Fix | Cost |
|---|---|---|---|---|---|
| D1 | F1 drivetrain m012-14, power_unit m012 | R3/R4 | Coplanar facets traced as if transversal | 3c954379, 4ed61b02 (identity by construction for coplanar faces) | L |
| D2 | F1 airbox m000 (P6b) | R6 "edge used 3x" | Two leaves share an authored edge (duct rim = lip station); the border_both arc was dropped so no cell flipped | 4d2f1889 (four-face crossing test) | L |
| D3 | F1 synthetic grid | R4 | Exact contact of two solids (touching faces) | 6635d300, 2908bf64 | M |
| D4 | F1 m017 | R3 | Coincident runs cut by border rounding | c5b4719b, add0dddb | M |
| D5 | hypercar body, aero | R4 / R6 | `extrude(f,-d) + extrude(f,d)`: two prisms sharing their whole base cap | 817768b7 (record as one symmetric prism) | S |
| D6 | hypercar suspension_front | R3/R4 | Plate minus bolt-hole prisms that share both cap planes; same-slab unions of lobes | 5bed9b23 (sweep tools/operands past the slab: exact identity) | M |
| D7 | hypercar glazing, body | R4 T3 cycle conflict | An authored edge lying on a CURVED host face was not recognised (the facet test sees the corner quad) | d9453884 (exact-surface retry) | M |
| D8 | hypercar glazing, body (open) | R6 | Outer and inset inner loft share an end-station plane: coplanar caps with curved rims (overlay stage 2) | open (A12 is its first defect) | L |

### E. Recording / door fidelity (silent wrong geometry)

| # | Where | Symptom | Root cause | Fix | Cost |
|---|---|---|---|---|---|
| E1 | hypercar details (+3 rows) | R6 empty / misplaced parts | `align=` silently ignored | 8c7c1927 | S |
| E2 | hypercar glazing | panes empty (volume 36%) | A clockwise face extruded along its winding normal; build123d uses the plane normal | 1ed48a1a | M |
| E3 | hypercar body | R1 | Negative extrude amount refused | 0e1b2545 | S |
| E4 | hypercar powertrain, chassis | wrong curve | `tangents=` not recorded / not rotated with frames / not scaled like build123d | e89eab57, then A11 | M |
| E5 | hypercar hinge | R6 empty | Intersections wholly outside a clip kept by optimistic record facts | 6bc37bb3 (disjoint intersect = empty) | S |
| E6 | hypercar brakes | not recordable | Compound placement over boolean children | 0e1b2545 | S |
| E7 | F1 cockpit | input | A grip corner radius larger than half its width (bad source data) | e2002bb8 (corpus repair, owner-approved) | M |

### F. Cover-pass bookkeeping

| # | Where | Symptom | Root cause | Fix | Cost |
|---|---|---|---|---|---|
| F1 | F1 several | R3 slits | An edge split on one face not applied to the arc's copy on the other face | dcdba937, e1436fa3, df78f56a, 0388e1e2 | M |
| F2 | hypercar powertrain | R6 | Several T-junctions on one segment: inserts keyed by the original id pair, so every insert after the first was silently dropped | 43821553 | M |
| F3 | hypercar glazing | ~1900 off-surface points | A border spike placed on every face carrying an edge without checking the point is on that face's copy of it | 18f060c0 | M |
| F4 | hypercar brakes | regression | The K6X split producer moved no row and broke brakes (bisected) | 41bfd22e (removed) | M |

### G. Measurement and oracle traps (cost time without being kernel bugs)

| # | What happened | Lesson |
|---|---|---|
| G1 | Stored OCC reference volumes for hypercar were stale (wheels 19.4e6 vs real 340.1e6) | Regenerate references from the current tree before trusting a ratio |
| G2 | OCC's own ruled loft (chassis tub) is 22% below its sections' integral; OCC's right mirror stalk 37% below the left | OCC is not an oracle on its own failure modes; check per solid and against first principles |
| G3 | The faceted volume measure under-measures curved bodies by ~1-2% (F1 cockpit m161 ~30%) | Surface-aware measure (booked) |
| G4 | `fastbuild.sh` copied a stale exe on a failed build; two diagnostic runs used an old kernel | Fixed: a failed build copies nothing |
| G5 | A recorder imported the main checkout's door, not the worktree's | Fixed: default to the tree's own door |
| G6 | A numpy B-spline check I wrote showed nets missing their samples; OCC's exact point-curve distance showed 0 | Verify the instrument before the hypothesis |
| G7 | README/handoff hypotheses wrong (F1 m007 named the wrong stage; the "edge chord 2573" name was a coplanar chord) | Bin with data before reading code |
| G8 | A synthetic fixture passed with the fix disabled (vacuous test); `X=` empty still counts as set | Prove each test fails without the fix |

---

## 2. Patterns across the cases

**1. Most of the long cases are the same defect: one geometric entity
represented twice, and sameness decided by distance at a later stage.**
A1-A12 plus D1, D2 and D8 are this. The twin can be two ids at one point
(A1, A2), two curves for one curve (A3, A4, A8, A11), a curve and its chord
(A5), two copies of a face boundary (A10, A12), or a recorded datum and a
recomputed one (A7, A11). Each repair so far recognised one more twin after
the fact. That is why they feel similar: they are the same missing
invariant, "an authored entity has exactly one representation, and every
consumer reads that one", surfacing in a new place.

**2. The expensive ones combine pattern 1 with geometry that is not
transversal.** Coplanar, coincident, tangent, edge-on-face and shared-edge
contact (D1-D8) is where twins appear naturally, because two leaves really
do own the same curve or surface patch. The transversal machinery (seed,
march, split) then meets data it can only resolve by tolerance.

**3. Tolerance failures (B) come in two opposite kinds.** Too tight: an exact
test on data that is only rounding-accurate (B1-B3, B6). Too loose: a
tolerance large enough to merge real features (B7). Both disappear when the
coincidence comes from construction rather than from a distance test, which
is what the booked identity-by-construction work does.

**4. Several kernel-looking failures were recording errors (E), and those are
the most dangerous: they construct.** Ignored `align=`, the clockwise face,
unreflected tangents and duplicated profile edges either refused far
downstream or produced a wrong solid that constructs. Glazing and chassis
"constructed" with wrong shapes before the fidelity audit caught them.

**5. Fixes in this territory regress at a distance.** A routing change in one
arc kind broke a pass 1000 lines later (F1 6e05e2ec); the K6X producer broke
brakes (F4). Bookkeeping passes that each own a slice of identity (F1-F3)
interact.

**6. The time sinks were frequently instruments, not geometry (G).** Stale
references, OCC failures, a stale exe and a wrong evaluator each cost hours,
and each pushed toward a wrong fix.

---

## 3. What the patterns suggest doing

Corrected 2026-11-22 after owner review: the authorities exist; the gap is
consumers that bypass them.

1. **Audit consumers that bypass the existing edge authority.** One curve per
   authored edge already exists at R1 (a loft ring's `segments`, read by its
   bands and caps), and downstream the overlay's `Plan.supports` (per-edge
   split lists) and the IdentityTable (points, shared-edge stretches) are the
   authorities. The repeat offenders were code that re-derived edge geometry
   instead of reading them: the samples-only spline interpolant beside
   tangent-true nets (A11), the straight host chord before curved chords
   (A5), recomputed arc ends (A7). The work is to find every remaining
   re-derivation and route it to the authority, not to build a new table.
   A12 (cap rim vs band, 14 mm) should be re-diagnosed in this light: both
   faces are meant to read the same `segments`.
2. **Finish identity by construction: the recipe-derived half.** Steps 1-2
   are in place (coincident-face classes, collinear runs, shared vertex
   classes, the IdentityTable, authored-vertex classes, the exact planar
   path, exact coincident cells). Not built: coincidence inferred from the
   recipe's parameters and carried as the constraint manifest (SamePoint,
   PointOn, SameCarrier, Collinear/EdgeIn, Crosses). Booked by the owner
   2026-11-21 as future work. The B cases are still handled by the graded
   1e-6 rule rather than by recipe reasons.
3. **Record-time invariants in the door.** Cheap checks that would have
   caught E1-E4, A9 and A10 at record time: options transformed with their
   points (frames and mirrors), profile rings simple and singly-covered,
   face normal vs ring winding, no dropped keyword arguments.
4. **Fidelity against a fresh oracle in every row run.** Regenerate the OCC
   volumes from the current tree and compare per solid, flagging OCC
   anomalies (G1, G2) rather than trusting the total.
5. **Keep the runtime invariants on in diagnosis** (K-counters, G2 residual
   bins, K6X): they located D7, D8 and F3 faster than reading code.
