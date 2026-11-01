# Possibility atlas — the predefined bins for every Boolean-pipeline measurement

Status: **current** (authored 2026-10-31, owner-directed). It complements
`loop/GEOMETRY_PATTERNS.md`. The register lists what bit us. This atlas
lists everything that *can* happen, layer by layer, as a finite set of
cells. Each register row is one cell here (§9). GM packets measure rows
*into* these cells. `loop/geomap/<row>.json` is a row's instance of the
atlas, and GM-2's coverage matrix is all rows' instances side by side.

## 0. The claim and its two caveats

**Claim.** Every configuration the pipeline can meet is a finite
combination of symbols: cells, carriers, charts, incidences, contact types
and orientation signs. So the possibility space is finitely enumerable, and
*no observation is a surprise*. It lands in a predefined cell, or in the
cell `OUT` (outside the atlas), which is itself predefined.

**Caveat A — finite relative to declared bounds.** The enumeration is
complete up to the bounds in §1 (degree, contact order, coincidence count).
A configuration beyond a bound lands in that layer's `OUT` cell. That cell
always exists and is always counted; it is the enumeration reporting its
own edge. Hitting `OUT` is an atlas defect: add the cell before the next
packet on that line (same rule as GEOMETRY_PATTERNS).

**Caveat B — exact symbols, numerical membership.** Which cell a real
configuration belongs to is decided numerically (tangent vs a crossing at
0.01 degrees; a gap of 1e-13 vs 0). So every binned value carries a grade
(`Certified` / `Snapped{eta}` / `FloatDecided`, CSG spec §16), and every
pair of cells that touch at a threshold has an explicit `AMBIG(X|Y, scale)`
bin. A misidentified cell is the remaining failure mode. AMBIG bins make it
visible, and are never folded into X or Y.

## 1. Bounds (the atlas is complete under these)

| bound | value | why |
|---|---|---|
| carrier types | plane, cylinder, cone, sphere, torus, NURBS (rational or not) | the leaf builders' `Surface` enum; anything else -> `OUT` at L0 |
| NURBS degree | p, q <= 3 recorded (cubic x linear on mono) | contact order between two patches is bounded by degree (Bezout); orders above 2p*q -> `OUT` |
| coincidences per local configuration | <= 3 independent conditions | codimension >= 4 local models -> `OUT` (expected empty; the count is a measurement) |
| scale | `tau_in` (0.1 model units on mono), POINT_TOL 1e-12 in charts | defines every AMBIG bin |

## 2. The alphabet and the generators

The atlas is the **closure** of three generators. It is not a list of
incidents:

1. **Representation closure (L0/L1):** generated from the data types. Each
   field's value set is a bin set (every `Option`, every enum, the D4 chart
   relation). Each pair of fields that must agree (chart vs surface; an
   edge as evaluated from its two faces; the σ signs) is a relation with
   bins agree / AMBIG / disagree.
2. **Contact closure (L2):** generated from cell-dimension pairs (§4).
3. **Image closure (L3–L6):** each later layer's local types are images of
   1 and 2. An arrangement vertex exists because of some L2 cell. A
   non-manifold result is `E_in_F` or `V_on_F` with the two solids on the
   same side.

Only continuous data (angles, distances, gaps) is not symbolic. It decides
membership, and the AMBIG bins carry it.

The symbols:

- **Cells:** V (vertex), E (edge / 1-cell), F (face / 2-cell), S (shell), B (solid).
- **Carriers:** `Plane | Cyl | Cone | Sph | Tor | Nurbs(p,q,rational)`.
- **Chart relation g ∈ D4:** the symmetry of the unit square that maps a
  face's trim chart onto its surface's own parameterization: `id, rot90,
  rot180, rot270, flipU, flipV, transpose, antitranspose`. Exactly 8
  values. **P1 (the transposed trim that cost G-2..G-2C) is `transpose`.
  The other six non-identity elements are bins we have not yet
  measured.**
- **Orientation signs σ (four, independent):**
  σ_n (parameter normal vs outward normal), σ_loop (trim loop direction vs
  the face's side), σ_op (the operand's sign in the Boolean: difference
  inverts B), σ_refl (handedness under a model symmetry, §8). Each is ±1;
  each can be wrong independently.
- **Contact types:** listed in §4, with their codimension.
- **Grades:** C (Certified), S (Snapped, with eta), F (FloatDecided).

## 3. L0/L1 — input leaves (R0 normalize, R1 leaf)

**Object:** each leaf is a B-rep: cells, carriers, charts.
**Invariants:** closed (every E used by exactly 2 F); manifold vertex links;
Euler χ = 2 − 2·genus per shell; σ_n coherent across every shared E.

| field | bins |
|---|---|
| face.carrier | the 6 carriers; `OUT` |
| face.chart_relation | the 8 elements of D4; `AMBIG(g|g')` when the corner gap does not separate them; `OUT` (the chart is not a square symmetry: skewed/reparameterized) |
| face.net | present / netless (P3) / not applicable (analytic) |
| face.shape | quad / triangle / n-gon (P4) / trimmed-composition (P5) |
| face.periodicity | none / u / v / uv; for each periodic direction: seam is an authored edge / seam is interior / recorded as clamped (P6) |
| face.degeneracy | none / pole at side k (k = 1..4) / collapsed edge / zero-area corner (P8); `AMBIG` by min Jacobian vs scale |
| face.bbox | encloses net / excess (P2) |
| edge.agreement | the two faces' evaluations agree / side gap in AMBIG(tau) / disagree (P1 side gap) |
| edge.orientation | opposite (correct) / same (P7) |
| leaf.closure | closed / open sheet / non-2 edge use (T2) |
| leaf.euler | matches the declared genus / not |
| tree.duplicates | none / duplicate leaf digest (T1) |

## 4. L2 — contact between two operands (R2): the generated cell-pair closure

**Object:** every pair (σ of A, τ of B) of cells, where σ, τ ∈ {V, E, F},
and their intersection set in R³.
**Invariant:** every traced point lies on both carriers (residual <= the
grade's bound).

**Generation rule (no measurement used).** Generically,
`dim(σ ∩ τ) = dim σ + dim τ − 3` (empty if negative). The only things
that can happen are: empty; the expected dimension; or an **excess** (the
intersection is larger than expected). Tangency adds a contact order k,
which is bounded by the carriers' degrees (Bezout). Every local
configuration at a point p is the pair (lowest cell of A containing p,
lowest cell of B containing p) together with its row below. Six pair
types, each with a finite list:

| pair | expected | generic bin | non-generic bins (excess / tangency) | AMBIG bins |
|---|---|---|---|---|
| F×F | 1 | `X` transversal curve | `T0` isolated tangent point; `T1` tangent along a curve (shared ruling, S9); `K2` coincident patch (C3) | `AMBIG(X|T, angle)`; `AMBIG(T1|K2, tau)` |
| F×E | 0 | `seed_E` (edge pierces face) | `E_tan_F` (edge tangent to face); `E_in_F` (edge lies in face: the curve runs along an edge, C1/S8) | `AMBIG(seed_E|E_in_F, tau_in)` |
| F×V | ∅ | — | `V_on_F` | `AMBIG(∅|V_on_F, tau_in)` |
| E×E | ∅ | — | `EE_cross` (edges meet at a point: C4 `seed_EE`); `EE_overlap` (collinear overlap) | `AMBIG(∅|EE_cross, tau_in)`; `AMBIG(EE_cross|EE_overlap)` |
| E×V | ∅ | — | `V_on_E` | `AMBIG(∅|V_on_E, tau_in)` |
| V×V | ∅ | — | `VV` (coincident vertices) | `AMBIG(∅|VV, tau_in)` |

Plus `miss` (broadphase dropped a non-empty pair, C5) and `OUT` (contact
order above the degree bound, or a configuration with more than 3
independent coincidences at one point).

**Derived, not added:** the earlier "boundary relation" list is this table.
`seed_V` (the curve through a vertex) is F×F `X` together with F×V
`V_on_F` at the same point. `along_E` is F×E `E_in_F`. `along_E_V` is
`E_in_F` with `V_on_E`. In CAD the excess rows are the COMMON ones:
mirrored halves meet at the centreline (`VV`, `EE_overlap`), flush faces
(`K2`), bosses whose edges sit on the skin (`E_in_F`).

**Retrodiction check:** every past incident in GEOMETRY_PATTERNS must land
in a generated cell (§9). One that does not is a missing symbol in the
generator, not a new kind of geometry.

## 5. L3 — arrangement in each face's chart (R3 split)

**Object:** a planar arrangement per face (sides + arcs).
**Invariants:** I-ID (canonical identities), I-INC (every 1-cell used
exactly twice), every vertex of degree >= 2, Euler of each face's planar
complex.

| field | bins |
|---|---|
| vertex.kind | side-side corner / arc-side / arc-arc crossing / arc endpoint at a corner / seam vertex / `OUT` |
| vertex.cluster | singleton / merged within POINT_TOL / chained (H3; never widen) |
| edge.kind | side / arc / arc lying on a side (`along_E` seen in the chart) |
| edge.anomaly | none / free end / slit (out-and-back) / duplicate / crosses a seam |
| slit.cause | S1..S9 (GM-3 table) / `OUT` |
| face.split | unsplit / split into n fragments / sliver fragment (area < tau²) |

## 6. L4 — classification (R4)

**Object:** in/out labels χ_j on fragments, propagated over adjacency.
**Invariant:** consistent parity around every cycle (spec §19.3, A1 / A2' / A3).

| field | bins |
|---|---|
| trace_cell.separating | yes / no (a dangling or along-edge arc) |
| trace_cell.partner J(e) | recorded / missing |
| fragment.connected | one open 2-cell (A1) / several regions / touches the other leaf inside |
| seed | certified (enclosure-disjoint) / none available |
| conflict.cause | C1..C5 (GM-3 table) / `OUT` |

## 7. L5 — selection and assembly (R5/R6), and L6 output (R7/R8)

**Invariants:** the result is closed and oriented; every E is used by 2 F.

| field | bins |
|---|---|
| result.vertex_link | disk (manifold) / two cones (touching at a vertex) / `OUT` |
| result.edge_use | 2 / 4 (touching along an edge) / odd (a hole: failure) |
| result.face | normal / sliver / vanished (all fragments discarded) |
| result.shells | count; nesting (outer + voids) |
| result.volume | within reference ± chordal bound / outside (C6) |
| tessellation.chordal | below feature scale / `AMBIG` vs P9 |

## 8. Cross-cutting

- **Symmetry G.** Detect the model's symmetry group (mono: the mirror
  y -> −y). Every bin count must be G-invariant: a cell occupied on one
  side of an orbit and not on its image is a **broken orbit**, a bug
  detector with no reference needed. A reflection flips σ_refl, so an
  orientation-sign bug shows up on ONE side. Faces 140/153 fail
  identically, which is evidence against an orientation cause there.
- **Scale (P9).** Every AMBIG bin is defined relative to `tau_in`.
  Smallest feature / tau_in is itself a binned field (comfortable /
  comparable / below).
- **Instruments (I1–I3).** Each field states its formula and passes a
  known-answer control placing a synthetic case in each of its bins. A
  field whose bins have never all been exercised is not trusted.

## 9. Map from the register to the atlas, and what is still unmeasured

| register | atlas cell |
|---|---|
| P1 | L0 `face.chart_relation = transpose` |
| P2 | L0 `face.bbox = excess` |
| P3 | L0 `face.net = netless` |
| P4, P5 | L0 `face.shape` |
| P6 | L0 `face.periodicity = clamped` |
| P7 | L0 `edge.orientation = same`, σ_n |
| P8 | L0 `face.degeneracy` |
| P9 | §8 scale |
| P10 | L4 seed proxy deviation |
| T1, T2 | L0 `tree.duplicates`, `leaf.closure` |
| C1 | L2 F×E `E_in_F` (and its AMBIG) |
| C2 | L2 `AMBIG(X|T)`, `T0` |
| C3 | L2 `K2` |
| C4 | L2 E×E `EE_cross`; `X`+`V_on_F` |
| C5 | L2 `miss` |
| C6 | L6 `result.volume` |
| S1–S3 | hand-off invariants between layers |

**Cells nothing has measured yet (GM-2 must bin these on every row):**
D4 chart relations other than `id` and `transpose`; L2 `T1` (tangent along
a curve), `E_tan_F`, `E_in_F`, `V_on_F`, `EE_overlap`, `V_on_E` and `VV`
(only `X`, `seed_E`, `EE_cross` and `K2` have been measured); L3 seam crossings and
sliver fragments; L4 `trace_cell.separating`; all of L5 (non-manifold
results, vanished faces, shell nesting); σ_loop, σ_op and σ_refl; symmetry
orbits.

## 10. How packets use the atlas

1. A GM packet's fields are atlas fields, with their bins as written here,
   including `AMBIG` and `OUT`. A new field adds its bins here first.
2. A design packet's outcome table is keyed by atlas cells. Its "the
   measurement is incomplete" row is the `OUT` cell of the layer it
   touches.
3. Every bin count is reported with its grade mix (C / S / F).
4. A row's first unpassed stage is the first layer whose invariant fails.
5. **Images across layers (learned GM-3, 2026-11-01).** A failure seen at
   layer k must be binned against layer k's cells AND the images of every
   lower layer's cells (rule §2.3). GM-3's slit table listed L2/L3 causes
   only; the real cause was an L0 `edge.agreement` disagreement (0.335
   model units) whose L3 image is a free arc end. It landed in S7 although
   the atlas had the cell. Every outcome table enumerates the lower-layer
   images explicitly.
   Its cause is the cell the failure falls in.

## 10e. The measurement table: every quantity, pre-tabulated (2026-11-01)

The owner asked for a pre-tabulation of every measurement that is
comprehensive across quantities, dimensions and relations. It is generated,
not listed. A measurement is a tuple **(entity, relation, quantity) at a
layer**. The table is complete when every entity type is crossed with every
relation that applies to it. A GM packet then takes a slice of this table;
it does not invent fields.

### 1. Entities: the cells of every layer

| layer | entities |
|---|---|
| L0/L1 | V, E, F, shell, leaf, of each operand |
| L2 | contact cells (§4): seeds (F×E points), arcs (F×F curves), V/E/F incidences on the other operand |
| L3 | per-face arrangement: DCEL vertices, DCEL edges, fragments |
| L4 | fragment labels χ_j, propagation paths, seeds |
| L5/L6 | result V/E/F/shells, tessellation |

### 2. Relations: six kinds, each crossed with every entity it applies to

**R-REP: representation agreement (the one we never enumerated).** Every
entity is held by the code in k representations. Measure all k(k−1)/2 pairs.
P1 was the pair (trim, surface); the slit end is (chord, curve). The
representations the code holds today:

| entity | representations | pairs |
|---|---|---|
| V | stored point; S_f(uv_f) for each incident face f; the endpoint of each incident edge's curve and chord | all pairs: **vertex gap** |
| E | **no edge object exists** (`LeafBoundary` = vertices + faces; type audit 2026-11-01). An edge is held implicitly, once per incident face: the chord between its vertices; its side on face f's net; the same on face g's net; face f's per-side `CarrierClass` label; face g's label; its uv segment in each trim | curve–chord (**sagitta**), side_f–side_g (**T0(b)**), label_f = label_g (**discrete**: the band says spline, the cap says Line; this is the H4 cap class), trim–surface side (**D4 / chart**) |
| F | surface; net; fan / polygon proxy (P10); trim loop; bbox | surface–fan (**proxy deviation**), net–surface, trim–surface corners (**T0(a)**), bbox–net (P2) |
| seed | position from face f's surface; from face g's; from the edge's chord; from its curve; the identity assigned on f's side and on g's side | position pairs (**I-SEED gap**), identity_f = identity_g (**I-SEED**) |
| arc | polyline; its residual on surface A; on surface B; its uv images on both faces | residuals; the uv image's lift vs the polyline |
| DCEL vertex | uv; its lift to the model; canonical identity | lift vs the source entity's position |
| fragment | uv polygon; model polygon; area by each | area_uv · J vs area_model (chordal) |
| result face | carrier + trim; tessellation | chordal error |

**R-INC: incidence.** Each boundary relation (V ∈ ∂E, E ∈ ∂F, F ∈ ∂B;
arc end ∈ seed; DCEL edge ∈ fragment boundary) holds in every
representation. Quantity: the residual of the incidence in each
representation. Discrete checks: degree, use count (every E used twice),
Euler per face complex and per shell.

**R-CON: contact (§4).** Every cross-operand cell pair σ×τ, by dimension:
F×F, F×E, F×V, E×E, E×V, V×V. Quantities: the gap, the angle between
normals or tangents, the contact order. This table is §4.

**R-IMG: lineage across layers.** Every cell at layer k has generators at
layers < k (rule 5). Quantities:
- the generator is recorded (yes/no);
- the cell's position vs its generator's position (an R-REP pair across
  layers);
- identity is preserved (the same canonical id along the chain).

**R-SYM: symmetry orbit (§8).** For each detected symmetry g: the cell's
image under g exists, has the same bins, and has residual |g(x) − x'|.

**R-RUN: implementation (learned FV-1).**
- determinism: the same input in two processes gives byte-identical output;
- isolation: a sub-computation's value equals its value computed alone;
- key completeness: a memo entry's key encodes every input its value
  depends on.

### 3. Quantities and their bins (one binning rule for everything)

| quantity type | bins |
|---|---|
| distance (model) | log2 bins in units of tau_in: [0, 2^-20), …, [0.25,0.5), [0.5,1) = AMBIG, [1,2), …, [64,256), ≥ 256 = OUT |
| distance (uv) | the same rule in units of POINT_TOL and of the chart's tau_in pullback (both reported) |
| angle | [0,1°) = AMBIG(tangent), [1°,10°), [10°,45°), [45°,90°] |
| identity equality | equal / unequal / AMBIG (positions within POINT_TOL, ids differ) |
| count / degree / use | the expected value / each other value seen / OUT |
| sign σ | +1 / −1 / AMBIG (a normal or tangent too small to decide) |
| D4 element | 8 elements / AMBIG / OUT |
| grade | C / S{eta} / F |

### 4. Size, and how it is produced

The table is (entity types ≈ 15) × (applicable relations ≈ 3 to 5) ×
(representation pairs ≈ 1 to 6): about 150 measured fields, each a
histogram over a row's cells. It is produced by ONE exporter per pipeline
version (GM-4's dump; `schema gm4/1` is its first slice) plus binning
scripts. A new question that falls inside the table is a script, not a
packet. A question outside it is a missing entity, representation or
relation: add it here first (rule 1).

**What it would have caught.** P1: R-REP F (trim–surface), at L0. The slit
end: R-REP E (curve–chord) and seed (identity_f vs identity_g). The 356 cap
gaps: R-REP E (side_f–side_g). The fold bug: R-RUN isolation. All four are
(entity, relation) cells of this table. None of them needed a theory we did
not have; they needed the cross product to be written down.

## 10f. Is the table a correct enumeration? (what is proved, what is not)

**Definitions.** The pipeline is R1..R8. Stage Rk has a **pass theorem**
Θ_k: (H_k,1 ∧ … ∧ H_k,m) ⇒ Rk passes and its output satisfies invariant I_k,
correctly, at the stated grade. A table cell is **nominal** when its
quantity lies in the bin the hypotheses require (e.g. side gap <= tau_in,
identity equal, D4 = id).

**Theorem (relative completeness).** Assume:
- (C1) every stage has a pass theorem Θ_k;
- (C2) every hypothesis H_k,i is a conjunction of "cell (e, r, q) is
  nominal" for cells in the table;
- (C3) the code computes each stage's function as Θ_k states it
  (conformance);
- (C4) the input is inside the bounds of §1, or it lands in an OUT bin.

Then if every table cell on a row is nominal, every stage passes and the
result is correct at its grade. Equivalently, any refusal or wrong output
implies at least one of: a non-nominal cell; a C3 conformance failure; an
OUT bin.

*Proof.* By induction on k. R1's input is the authored tree. Assume Rk's
input satisfies I_{k−1}. By C2 and nominality every H_k,i holds, so by
Θ_k, Rk passes with I_k. The output then feeds R(k+1). ∎

The theorem is trivial. Its value is that the table's completeness reduces
to four checkable conditions, so the gaps can be named instead of
discovered.

**Status of each condition (2026-11-01):**

| condition | status |
|---|---|
| C4 bounds | **holds by construction**: OUT is a bin in every field |
| §4's contact list (L2) | **a real theorem, not a list.** Local configurations of two piecewise-algebraic surfaces of bounded degree are classified by the cell-dimension pair, the dimension excess and the contact order (stratification / transversality; contact order bounded by Bezout). Under §1's bounds the 13 cells plus OUT exhaust L2. |
| C2 for R1 (Euler, closure, T0(a), T0(b)), R4 (Lemma T3: A1, A2', A3, A4') | **holds**: every hypothesis is a table cell |
| C1 for R2 | **holds**: the trace is complete if R2a–R2d (`loop/STAGE_CONTRACTS.md`); R2c (no interior closed loops) is a table cell but unmeasured |
| C1 for R3 | **stated, not proved**: STAGE_CONTRACTS R3a–R3d are plausible sufficient conditions for "fragments are disks and I-INC holds"; no proof is written |
| C1 for R5/R6 | **sketched (W1–W3), not proved**; non-manifold results (§7 two cones, edge use 4) have no theorem |
| C1 for R7/R8 | **contracts only** (§19.4); the chordal bound is not derived |
| R-REP completeness (C2's representation side) | **mechanically checkable**: a type audit maps every struct field that holds a position, a parameter or an identity to an (entity, representation). Done by hand for `LeafBoundary`, `LeafFace` and `FragmentGeometry` (found the per-side carrier label). To do: float_cover's `RawArc`/`FaceArc`/DCEL and the arrangement certificates; then a lint that fails when a new geometric field appears unmapped. |
| C3 conformance | **outside geometry.** R-RUN covers determinism, isolation and key completeness only. A stage can have nominal hypotheses and still misbehave (the slit may be exactly this). GM-4's M1 is the test: if no dumped field separates the slit ends, either a representation is missing (R-REP gap) or the code departs from the theorem (C3). |

**Conclusion.**
- The table is a **proved-complete enumeration for L2 contacts, R1 and
  R4**.
- It is a **conditionally complete** enumeration for R2 and R3 (pending
  R2c and an R3 proof).
- It is **not yet** complete for R5–R8, because their theorems do not
  exist.

"Nothing is a surprise" holds exactly where C1–C3 hold.

## 10g. How much of the space the monocoque occupies, and what is built for it

Symbolic cells only (the AMBIG/OUT bins and distance bins are handled by
§10d). Counts follow §3–§7 plus the carrier-label pair, about 101 cells.

- **Occupancy** comes from GM-1, GM-3, GM-3B and G-8.
- **Coverage on the graded path** comes from a code reading (FloatDecided;
  GM-4 M0 makes occupancy exact). Its values:
  - **built**: a mechanism decides the cell;
  - **refused**: the code stops with a typed refusal;
  - **none**: no mechanism found.

| layer | cells | occupied on mono | measured empty on mono | unmeasured on mono | built | refused (typed) | none |
|---|---|---|---|---|---|---|---|
| L0/L1 representation (§3) | 45 | ~20 | ~18 | ~7 | ~25 (check_leaf, enclosures, nets) | ~6 (netless, non-closed, duplicates) | ~14 (other D4 elements, periodic seams on the graded path, poles) |
| L2 contact (§4) | 13 | 2–3 (`X`, `seed_E`; `EE_cross` likely: 4 degree-3 seeds) | 4 (`T0`, `T1`, `K2`, `miss`) | 6 (`E_tan_F`, `E_in_F`, `V_on_F`, `EE_overlap`, `V_on_E`, `VV`) | 2–3 | 2 (tangency → `Singular`; coincidence ends as `NoCurve`/`Degenerate`, typed but misnamed) | **8** |
| L3 arrangement (§5) | 19 | ~11 | ~4 | ~4 | ~12 | ~2 (`Arrangement`, `NoFaces`) | ~5 (seams, along-edge arcs, slit repair) |
| L4 classify (§6) | 9 | 7 | 0 | 2 | 7 (Lemma T3) | 1 (cycle conflict) | 1 (several-region fragment) |
| L5/L6 assemble, output (§7) | 15 | 0 (never reached) | 0 | 15 | ~5 (G-3B WIP: manifold closed shell) | ~2 | **~8** (non-manifold vertex/edge, vanished faces, shell nesting, curved result G-7, chordal bound) |
| **total** | **~101** | **~40 (40%)** | ~26 | ~34 | **~51 (50%)** | ~13 | **~36 (36%)** |

**Reading it:**
- The monocoque exercises about 40% of the symbolic space. Another third is
  unmeasured on it, almost all of that in L5/L6 (never reached) and in the
  L2 excess contacts.
- **About a third of the space has nothing built for it.** The gap is
  concentrated, not spread:
  - L2's excess contacts (`E_in_F`, `V_on_F`, `VV`, `EE_overlap`,
    `V_on_E`, `E_tan_F`, plus true tangency and coincidence handling).
    These are the COMMON cases in CAD (§4: mirrored halves, flush faces,
    bosses on a skin), and the 14 grown bodies of the full monocoque row
    will hit them (§19.5);
  - L5/L6 non-manifold and curved-result cells.
- The cut being worked on (`skin − cavity`) is the generic corner of the
  space: transversal, no coincidence. The rest of the monocoque row, and
  every other row, live largely in the unbuilt third. **GM-2 against this
  table, on every row, is the measurement that turns "~36% unbuilt" into
  "these cells, on these rows, block these renders".**

## 10b. The atlas and the correctness infrastructure

- **Lemma coverage is a matrix.** For each cell × stage, the entry is
  exactly one of: covered by lemma L (its hypotheses hold on the cell);
  handled by a graded mechanism M (eta recorded); refused (typed);
  unmeasured. A cell with no lemma and no mechanism is a **theory gap**,
  listed and never discovered by a packet. GM-2's coverage matrix carries
  this column.
- **Grades compose through binning.** Placing a configuration in a cell is
  a graded decision: Certified (e.g. a normal-cone sigma_min > 0 for `X`),
  or Snapped / FloatDecided. A lemma's output grade is at most the lowest
  grade among the binning decisions for its hypotheses (the general form
  of §19.3's "A1/A2' rest on float evidence, so propagated bits are
  FloatDecided").
- **AMBIG is where a grade drops.** An AMBIG configuration is refined until
  certified, assigned with `Snapped{eta <= tau_in}`, or refused. It is
  never assigned by a default tolerance.
- **Every checker failure names a cell.** A stage-invariant failure (I-INC,
  T3 cycle, R6 closure) is a witness that a configuration lies outside the
  cells the stage's lemma covers. Its adjudication states the cell, or
  `OUT`.
- **Measurements are claims.** "Row R: cell c has n members, grade mix
  (C, S, F)" is an M-certified register claim. A nonzero `OUT` count
  disproves that layer's completeness claim (Disproven).

## 10d. AMBIG resolution policy: every decision terminates, in code, not in packets

**Why.** Refinement cannot separate a configuration that lies exactly on a
cell boundary: the separating quantity's enclosure always contains the
boundary (V2 §10.3: exact tangency is uncertifiable from float data). In
CAD, boundary configurations are common (design intent). "Refine until
certified" therefore diverges on exactly the common case. The Oct 14-27
grind was this: p0's curve at u >= 0.9999999 (`AMBIG(seed_E|E_in_F)`) went
up a budget ladder 4096 -> 8192 -> a booked 65536 after H-11 had already
recorded "budget-stable".

**Policy (each AMBIG cell declares it once; implemented once):** for a
separating quantity q with enclosure [q_lo, q_hi]:

1. **Separated:** the enclosure excludes the boundary by more than its
   width. Assign the cell, Certified.
2. **Below data resolution:** |q| < tau_in. The input does not carry the
   distinction. Assign the degenerate (design-intent) cell as
   `Snapped{eta = |q|}`. Do not refine: refining below the input's
   resolution yields no information.
3. **Between:** refine at most k levels (default 3), with a
   **convergence-rate test**. The method's rate is known (Bernstein hull
   width ~h², Krawczyk quadratic). If q_lo moves off the boundary at the
   predicted rate, the configuration is generic: continue to the budget.
   If the width shrinks but q_lo stays pinned at the boundary, the
   configuration is on the boundary: stop, and assign as in rule 2 with
   eta = the final |q|.
4. **Budget exhausted:** take the next grade automatically
   (Certified -> Snapped -> FloatDecided) and construct. Running out of
   budget is never a refusal and never a packet.
5. **Bounded backtrack:** if a later invariant (R6 closure, C6 volume)
   fails and its witness names a snapped decision, flip **that** decision
   to its alternative cell. Each AMBIG decision has a finite set of
   alternatives (usually 2), and only witness-named decisions are revisited.

**Loop rules:**
- A packet may not raise a budget, add a rung, or try a tighter enclosure
  on a critical path. Policies change only by an atlas amendment, and only
  when the rate test is shown to be wrong.
- If a cell's AMBIG count consumes 2 packets without its policy changing,
  run the stall review.
- Report AMBIG resolutions per row, by zone (separated / below resolution /
  rate-pinned / budget-exhausted), with eta histograms. Raising them to
  Certified later is coverage work (build-first rule 5).

## 10c. Using OCCT (rules)

OCCT's epistemics are tolerance-plausibility. Tolerances grow on entities
and merge transitively. There are no grades. Validity is checked
afterwards (BRepCheck) and never proved to equal the regularized Boolean.
Hence:

1. Take its **case structure** freely. It is independent of the mechanism.
2. Adopt a **mechanism** (tolerance growth, common blocks, same-domain
   faces) only one cell at a time, as `Snapped{eta <= tau_in}` with eta
   recorded and **non-transitive** merging (H3 `chained = 0` is the guard).
   Never as an ungraded tolerance.
3. An OCCT result (e.g. REF-1) is an independent **float reference**, not
   ground truth. A correctness claim needs a second, independent check
   (C6: e.g. volume by a different method). A disagreement alone does not
   say which side is wrong.
4. Do not treat OCCT's case list as complete. Completeness comes from the
   generators (§2).
5. An AMBIG near-miss (P9) is never resolved by a fuzzy default. That is
   how distinct design features get merged silently.

## 11. Literature (from memory, 2026-10-31; verify a citation before quoting it in a spec)

- **Generator and codimension order:** Thom transversality (expected
  dimension); Whitney / Thom–Mather stratification. **Contact
  classification:** Arnold (ADE simple singularities; beyond a codimension
  bound, *moduli* make the classification non-finite, which is why §1
  bounds and the `OUT` cell are required); Mather contact equivalence;
  Bruce & Giblin, *Curves and Singularities*.
- **Boolean case tables:** Mäntylä, "Boolean operations of 2-manifolds
  through vertex neighborhood classification", ACM TOG 1986, and *An
  Introduction to Solid Modeling* (1988); Hoffmann, *Geometric and Solid
  Modeling* (1989), robustness chapter; Requicha, r-sets and regularized
  Booleans (L5); Weiler, radial-edge non-manifold topology (1986);
  Rossignac & O'Connor, Selective Geometric Complexes (1989).
- **Industrial precedent:** OCCT General Fuse (`BOPAlgo_PaveFiller`)
  processes the six interference types VV, VE, EE, VF, EF, FF, our §4
  cell pairs. Its mechanisms for excess cells: vertex tolerance growth
  (`VV`, `V_on_E`), common blocks (`EE_overlap`, `E_in_F`), same-domain
  faces (`K2`).
- **Degeneracy in computation:** Edelsbrunner & Mücke, Simulation of
  Simplicity (1990), and Yap, symbolic perturbation. Burnikel, Mehlhorn &
  Schirra, "On degeneracy in geometric computations" (1994): perturbation
  fails when the output must reflect the degeneracy, which is the CAD case
  (design intent). Guibas, Salesin & Stolfi, Epsilon Geometry (1989), and
  tolerant modeling are close relatives of the AMBIG bins and grades.
- **Predefined bins as method:** category-partition testing (Ostrand &
  Balcer, 1988); equivalence partitioning.
- **This program's own additions:** the grade on every membership decision,
  and the representation closure (D4 chart relations, `Option` fields).
