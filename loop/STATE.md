# Autobuild loop - STATE

Live state of the kernel program, rewritten 2026-10-28 (HEAD 0f9a726a); **handoff
section and scoreboard rewritten 2026-11-06.** Read in this order: the ROW
SCOREBOARD, HANDOFF 2026-11-06, then `loop/ORCHESTRATOR.md` and
`python loop/slot_status.py`. Older NEXT and CURRENT LINE text is history.
`loop/ORCHESTRATOR.md` and `python loop/slot_status.py`. The claim register
comes first only because the claims tools parse it from the top.

History lives elsewhere and is NOT instructions: everything this file held
through 2026-10-28 (handoffs, NEXT lists, decision trees, operator refreshes)
is verbatim in `loop/archive/STATE_through_2026-10-28.md`; text lost to the
old register-tool bug is in `loop/STATE_RECOVERED_2026-10-27.md`; git history
has the rest. Never act on a NEXT list from the archive.

## CLAIM REGISTER (load-bearing claims only; notation and rules: ORCHESTRATOR.md "Program epistemics: K1 applied to the loop"). Through C-25 / D-6 / H-13 / B-6, 2026-10-28. Add entries ONLY with loop/register_claims.py.


Objects: p₀ = the recorded smallest real mono pair (leaf 0 face 1256 / leaf
1 face 7; cubic x linear rational, knots [0,1]; coordinate_scale ~676).
cell₀ = `[0, 0.9999999] x [0,1]^3`. slab = {u >= 0.9999999}. B = drive
subdivision budget. P_ij = the drive's `bernstein_exclusion` (interval_jet).
All R certificates below are at 16bb12b5 unless stated (arrangement.rs,
carrier_bspline.rs, coincidence_diagnostic.rs unchanged since 43433603).

**Facts (Proven)**

```
C-1  ⊢ μ(cell₀) = 0.9999999;  Σ_{other 81 TypedU} μ ≈ 9.9e-8, all ⊂ slab;
       ρ_f(p₀; B=8192, P_ij) = 0.99999999856 is cell₀
       Proven  M[loop/results/RZ-73-RESIDUE.json; sum of Π(hi−lo) per residue; 45a8bf00]
C-2  ⊢ TT-5 @ B=8192 on p₀: cells_evaluated 16457 = 2·8192 + 73;
       cells_subdivided 8192; bernstein_exclusions 0; krawczyk_exclusions 3388
       Proven  M[loop/results/TT-5.json budget_8192.counters]
C-3  ⊢ the drive evaluated cell₀ (cell₀ ⊆ an initial piece; FIFO pops every piece)
       Proven  I[C-1, C-2, R[vendor/truck/truck-shapeops/src/boolean/arrangement.rs:2851-2926], R[vendor/truck/truck-shapeops/src/boolean/arrangement.rs:2327-2390];
               lemma: drive and partition subtract the same Graph boxes; FIFO is exhaustive until budget]
C-4  ⊢ no Graph box and no Exclude witness overlaps int(cell₀)
       Proven  I[C-1, R[vendor/truck/truck-shapeops/src/boolean/arrangement.rs:2236-2242, 2366-2389]; lemma: priority carving
               (Exclude 2 > Graph 1 > TypedU 0) carves any overlapped TypedU piece]
C-5  ⊢ cell₀'s cause label "boundary" is census_pair's fallback, not a drive verdict
       Proven  I[C-3, R[vendor/truck/truck-shapeops/src/boolean/arrangement.rs:3074-3086, 2907-2919];
               lemma: drive emits Boundary only when split_cell returns None (width < 1e-12)]
C-6  ⊢ P_ij = natural interval extension Σ wᵢPᵢ[Bᵢ(u)][Bⱼ(v)] (independent basis ranges),
       width ∝ absolute coordinates; sound, not a hull
       Proven  R[vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs:1590-1615, 923-943, 513-553]
C-7  ⊢ the Krawczyk exclusion is sound for any preconditioner A; at the point
       Jacobian, I − A·J has eigenvalue 1 on ker J (J is 3x4)
       Proven  I[R[vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs:1620-1718]; lemma: componentwise mean value;
               rank(A·J) <= 3]
C-8  ⊢ cell₀: all four 3x3 DF minors exclude 0; gap_sq_lo = −3e-323 (≤ 0)
       Proven  M[RZ-73-RESIDUE.json residues[0]]
C-9  ⊢ an interval-certified sub-net hull exists (RZ-73 instrument)
       Proven  R[truck123d/tests/coincidence_diagnostic.rs:760, 1409, 1469, 1486 @ 23c25712]
C-10 ⊢ a float restricted-net hull RationalPatch::enclose exists in the SAME file
       as P_ij and is NOT called by it
       Proven  R[vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs:415-509, 1590-1615]
C-11 ⊢ the build spec requires Bernstein-HULL exclusion and lists "range hull" landed
       Proven  R[docs/TRACE_TOPOLOGY_BUILD_SPEC.md:79, 160 @16bb12b5]
C-12 ⊢ TT-6 landed (machinery accepted); real face filed at row 5 (whole-domain hole,
       ρ_f = 0.99999999856); restricted first theorem NOT claimed
       Proven  M[loop/results/TT-6.json; merge 3f346405, bookkeeping 16bb12b5]
C-13  ⊢ rho_f(p0; B=8192, P=sub-net-hull) = 1.9131e-12 (1592 drive residue
       cells, measure 1.91e-12); was 0.99999999856 under P=interval_jet;
       bernstein_exclusions 0 -> 6670
       Proven  M[loop/results/RZ-75.json; the recorded-pair census re-run; 5a993f57]
C-14  ⊢ the 124-pair staged sweep under the fixed predicate: exclude_accepts
       1522 -> 26483, typed_u 46170 -> 8504, rho_f 1.0 -> 0.751 at budget 16
       Proven  M[loop/results/RZ-75.json sweep; two bit-identical passes; 5a993f57]
C-15  ⊢ D5a: all six Graph boxes have u in [0.9999999, 1]; the certified
       root sits at u = 0.9999999 - cell #0's interior is curve-free
       Proven  M[loop/results/RZ-75.json Stage 0; the chain; 5a993f57]
C-16  ⊢ a Compound tree realizes as N independent certified members; each
       member Realized is bit-identical to its standalone realization;
       track_rod_left is past R0 - its real frontier is R2-contact
       Proven  M[loop/results/RZ-76.json; the lib suite 195/0 at merged HEAD; a7492642]
C-17  ⊢ the five-stage A3.3 checker accepts the real face's arrangement
       with holes; certified_face_count = 2; the Graph arc carries an A3.2
       immersion certificate (excised_arcs = 0) post-RZ-75
       Proven  M[truck123d/src/realize/leaf/loft.rs; c87cd3d3]
C-18  ⊢ the pre-fix real-face accept was row 5 (whole-domain hole,
       certified_face_count = 0) - predicted by the soundness audit before
       the worker RESULT landed
       Proven  M[loop/results/TT-6.json; 35386f08]
C-19  ⊢ the recorded tree's certified pair set carries a merged global
       IntersectionCover with 2 regular leaves lifted from certified DCEL
       faces (trim loops tracing to accepted half-edges); the merged
       five-stage verdict accepts (the meet + cross-pair invariants);
       the ladder resolves at 8192 (rho_f 1.913e-12, no near-tangency or
       undecomposed residue)
       Proven  M[loop/results/TT-6B.json; the ladder+merge+checker run; 20a240ed]
C-20  ⊢ R3 on the real pair refuses with the itemized residual:
       trace-crossed=0 singular=0 coincident=0 disconnected=0
       carrier-refused=968 (cover tier incomplete) - the residual is the
       thin band's TypedU population at measure ~1.9e-12
       Proven  M[loop/results/TT-6B.json r3_verdict; bit-identical 2x; 20a240ed]
C-21  ⊢ engine_cover sheets: 0 of 10679 candidate pairs certified
       (10575 unresolved, 104 refused); the R2 failure vocabulary:
       10348 "no transverse contact could be certified within the
       search budget", 204 R2-contact, 23 analytic-carrier-does-not-
       serve-spline, 104 proven-no-contact; 3069 crossed faces
       Proven  M[loop/results/RZ-77-EC-CENSUS.json; two bit-identical passes; fa58d4c4]
C-22  ⊢ the row's blocker is UPSTREAM of the exclusion predicate: R2
       transverse-contact certification on spline pairs, not the cover
       Proven  M[loop/results/RZ-77-EC-CENSUS.json; the empty TT-5 population; fa58d4c4]
C-23  ⊢ TT-6B's real test runs the budget ladder, merge and R3 feed on ONE
       pair: candidates sorted by chain length, candidates[0] = (0,1256)/(1,7);
       the "multi-pair merged cover" has met one real pair (merged verdict
       pairs[0:accept]), not the ~154 chain-carrying pairs of skin - cavity
       Proven  R[truck123d/src/realize/leaf/loft.rs:2644-2680 @ 2fa50bcf]
C-24  ⊢ the monocoque's downstream operands (14 grown bodies, hoop, 2 stays)
       record net-carrying through the landed door, two recordings
       byte-identical each; under realize 17/17 probes refuse, deterministic 2x:
       skin + blister / rim_bead / headrest_shoulder x2 at R2-contact
       classification_parity (trace-crossed 212 / 416 / 154 / 154, the cut's
       class); the other 13 bodies refuse ALONE at R2 not_built
       Proven  M[loop/results/G-4.json; g4_downstream_probe.py twice; 7251adc1]
C-25  ⊢ the 13 not_built refusals are NOT a recording gap: every spline edge in
       the 13 recorded fixtures carries a net; the refusal is
       first_uncarried_spline_cell (a Spline-tagged face with face.net() None
       from the leaf builder); the failing bodies mix line and spline section
       edges, the building ones are all-spline
       Proven  R[vendor/truck/truck-shapeops/src/boolean/contact.rs:607-641 @ 7251adc1]
C-26  ⊢ on the real cut (mono_skin - mono_cavity) production R2's cover is
       regular=3832 excluded=176 singular=0 tier=Incomplete; all 176
       exclusions are trace-crossed (56 on leaf 0, 120 on leaf 1); p0 is one
       of them
       Proven  M[loop/results/G-1.json stage0; the real loft.rs test; 3a40e803]
C-27  ⊢ p0's merged cover grades certified=2 snapped=0 float_decided=968,
       uncertified measure 1.9131e-12 (1.00x the TT-6B selected partition);
       R3 materializes 970 fragments for p0's faces (2 certified, 968
       float-decided); determinism 2x
       Proven  M[loop/results/G-1.json grade_census_p0; the real loft.rs test; 3a40e803]
C-28  ⊢ no graded constructor can mint a Certified leaf, exclusion or
       fragment: RegularLeaf::graded_with_cell, ExcludedLeaf::graded and
       Fragment::graded all refuse a Certified grade
       Proven  R[vendor/truck/truck-shapeops/src/boolean/select.rs @ 94c1c042]
C-29  ⊢ on the real cut production R2 + the float cover gives
       regular=3854 excluded=156 singular=0 tier=Incomplete, grades
       certified=3832 snapped=0 float_decided=22 (2 crossed faces split into
       4 FloatDecided leaves; 18 unresolved no-curve faces restored whole-face
       FloatDecided); the 156 exclusions carry the typed witness "float
       arrangement incomplete: n dangling ends"; R3 refuses itemized;
       determinism 2x
       Proven  M[loop/results/G-2.json L5_cover; cargo test -p truck123d --test g2_mono_cut_graded_cover; 0c7563bb]
C-30  ⊢ of the float arcs' dangling ends on the 176 crossed faces,
       before/after cross-pair chaining within tau_in=0.1 model units:
       partner-boundary 8/0, adjacent-arc 875/0, own-trim-far 194/194,
       interior 827/827 (interior ends up to 28.4 units from any boundary
       or arc)
       Proven  M[loop/results/G-2.json; cargo test -p truck123d --test g2_mono_cut_graded_cover; 0c7563bb]
C-31  ⊢ on the real cut, marching the exact intersection (Newton on both
       NURBS surfaces + a plane constraint, adaptive step) from all 1021
       dangling arc ends stops LeftDomain 427, MetArc 379, PartnerDomain 215,
       and Singular/StepFloor/MaxSteps/OffIntersection 0; max Newton
       residual 8.79e-11 model units
       Proven  M[loop/results/G-2B.json L2_march_outcomes_real_cut; cargo test -p truck123d --test g2_mono_cut_graded_cover; c5666440]
C-32  ⊢ after marching and re-chaining, dangling ends fall 1021 -> 179
       (interior 827 -> 63, own-trim-far 194 -> 116); crossed faces split
       2 -> 67; the cover is regular=12082 excluded=91 tier=Incomplete,
       grades certified=3832 snapped=0 float_decided=8250; R3 refuses on the
       91; determinism 2x
       Proven  M[loop/results/G-2B.json L4_cover_census_and_grades; cargo test -p truck123d --test g2_mono_cut_graded_cover; c5666440]
C-33  ⊢ on the whole CENSUS-1 population (13 rows, 552 excluded cells), the
       dispositions re-derived from positive proofs are: cover_proven 70,
       contact_requires_arc 80, search_budget 37,
       unknown:arc_on_face_cell_domain_absent 75,
       unknown:no_other_leaf_faces 18, unknown:coarse_loft_row 272,
       identity_partnerless 108, identity_shared 2,
       unknown:other_unpaired_relation 2; face pairs 1,614,066
       Proven  M[loop/geomap/flow1/cells.csv + summary.json; cargo test --profile quick -p truck123d --test flow1_cells -- --ignored --nocapture flow1_measure; 518b84a2]
C-34  ⊢ every CENSUS-1 bin is accounted for by the measured population (no
       advisory bin remains): cover_whole 360 = cover_proven 70 + no_other_leaf 18
       + coarse 272; need_arc 155 = contact_requires_arc 80 +
       arc_on_face_cell_domain_absent 75; contact_search 37 = search_budget 37;
       the reconciliation counts match the CENSUS-1 denominators
       (3, 18, 1, 2, 117, 2, 112, 1)
       Proven  M[loop/geomap/flow1/summary.json census1_diff + reconciliation; the flow1_measure test; 518b84a2]
C-35  ⊢ the f1/grown/rim_bead_skin R4 cycle (fragments 3735/3736 on leaf 0
       face 1526) is graph-internal: both conflicting paths descend from root
       seed fragment 0, and the public seam carries no seed override
       (seed_rerun = not_carried)
       Proven  M[loop/geomap/flow1/cycles.csv; the flow1_measure test; 518b84a2]
C-36  ⊢ two full runs of f1/grown/rim_bead_skin + f1/track_rod_left are
       byte-identical on cells.csv, faces.csv, unpaired.csv, cycles.csv,
       summary.json and REPORT.md
       Proven  M[loop/results/FLOW-1.json; cargo test --profile quick -p truck123d --test flow1_cells -- --ignored --nocapture flow1_determinism_two_rows; 518b84a2]
C-37  ⊢ the 112 unpaired 1-cells are 108 identity_partnerless, 2 identity_shared
       (the shared-authored-edge cases) and 2 unknown:other_unpaired_relation;
       the "sliver" reading is not supported
       Proven  M[loop/geomap/flow1/unpaired.csv; the flow1_measure test; 518b84a2]
```

**Refuted (Disproven)** — reopening conditions stated

```
D-1  ✗ p₀ is an exact direct-parameterization coincidence
       Disproven  M[RZ-72-COINCIDENCE.json functional_identity=false; exact i128]
       reopen: only for reparameterized coincidence (separately booked)
D-2  ✗ the TT-5 TypedU residue on p₀ contains tiny-residual cells (tolerance semantics)
       Disproven  M[RZ-73-RESIDUE.json joint_table: tiny = 0]
       reopen: if RZ-73's thresholds change, or on another pair
D-3  ✗ "the drive never visited cell₀" (this session's first reading)
       Disproven  by C-3
D-4  ✗ "TT-5's frontier is near-coincidence" (TT-5 worker; adopted 2026-10-24)
       Disproven  by D-2 + C-1 (the measure is cell₀; K1.3: 0 exclusions licenses no geometric claim)
D-5  ✗ the RZ-73 certified_residual PRODUCT form is sound on 4D cells with
       independent (u,v)/(s,t) boxes
       Disproven  M[loop/results/RZ-75.json; witness cell with a certified
       root: claimed F_x <= -0.045 where F_x ~ 0; 5a993f57]
D-6  ✗ the n-ary fuse is a frontier distinct from the pairwise probes
       (worker row O4 "differs")
       Disproven  M[loop/results/G-4.json; outcome row O4 blocking_leaves = wb_lower_fwd x2; 7251adc1]
       (the probe stops at the first netless leaf, contact.rs:63-70, before any pair is decided)
       reopen: re-measure after G-6, once no leaf is netless (the n-ary fuse is
       UNMEASURED until then)
```

**Open (Inconclusive) — each with its falsifier**

```
H-1  strongly indicated by H-6 (reported); becomes Proven when H-6's artifact exists.
H-2  narrowed by H-7 (reported): Z ∩ cell₀ ⊆ {u ≥ 15/16}. Residual open part:
       ? Z ∩ int(cell₀) = ∅ (the curve sits in the slab, not just near u=1)
       Inconclusive; falsifier: the straddle u_min/v/s/t extents at 32^4+ or certified
       roots. NOT load-bearing for RZ-75: exclusion terminates to a thin band either way;
       it matters only for where TT-6's IntersectionCover expects the curve.
H-6  ? M1 on cell₀, uniform grids, probe = the_measure_wall_probe_natural_vs_hull_inside_cell_zero:
       8^4:  natural extension (reproduced P_ij quality) excludes 0/4096;
             certified sub-net hull (C-9) excludes 4094/4096
       16^4: natural 5.2% by count; hull 65533/65536
       Inconclusive(REPORTED, not Proven: readings transcribed from console into STATE
               c807a6b4; no artifact exists, so M[artifact; command; sha] cannot be formed)
       falsifier: add a loop/results JSON write to the probe at 23c25712 and rerun
               `cargo test -p truck123d --test coincidence_diagnostic the_measure_wall_probe`
       if confirmed ⇒ promotes H-1: a hull in place of P_ij excludes ≥ 99.95% of cell₀'s cells at drive
         resolution. Scope: the probe's natural extension reproduces P_ij's formula; C-2
         is the direct measurement that the real P_ij excludes 0.
H-7  ? every hull-straddling cell of H-6 lies in cell₀'s last u-column
       (straddle cells with u_hi < 0.9999999: 0 at 8^4 and 16^4); straddle measure
       4.9e-4 → 4.6e-5 of μ(cell₀) per halving (ratio ≈ 10.6; a 1-D zero set predicts ≥ 8)
       Inconclusive(REPORTED; same missing artifact as H-6); falsifier: same rerun
       if confirmed ⇒ Z ∩ cell₀ ⊆ {u ≥ 1 − 1/16}. This is an UPPER bound on where the curve can be;
         it does NOT prove Z meets that column, and it bounds u only (v, s, t unconstrained).
H-3  ? with a hull in the drive, ρ_f(p₀; B) decreases materially from 8192 to 65536
       Inconclusive(not run); falsifier M3
H-4  ? the 124-pair sweep's ρ_f = 1.0 (46,170 TypedU leaves) has the same cause as p₀
       Inconclusive; falsifier: per-pair top-cell measure + bernstein counter after the fix
H-5  ? RationalPatch::enclose (C-10) is certified under GO-5 (rounding inside split_u/
       split_v is bounded by its final 1-ulp widening)
       Inconclusive(not audited); falsifier: R audit of split_u/split_v rounding, or
       M: compare against the C-9 interval hull on a cell set
H-8  ? the thin band shrinks with budget (drive 1.9e-12 at 8192)
       Inconclusive(the 65536 checked leg unrun); falsifier: census V8 at
       B=65536 reading rho_f and the band measure
H-9  ? track_rod's members ride the trace line (their pair set reads like
       mono's once measured)
       Inconclusive(the members' pair census unrun); falsifier: the
       track_rod member pair census at the V8 budget
H-10  ? R3's carrier-refused cells are consumable under the A3.3 excised
       accounting (explicit-unresolved regions) rather than refusing the
       cover - the measure-vs-count question
       Inconclusive(nary_split's excised semantics unimplemented);
       falsifier: the excised-semantics packet - if Fragments emerge with
       explicit-unresolved regions, Proven; if the fragments are wrong,
       the budget escalation route instead
H-11  ? the 968-cell count collapses under higher budgets (4096->8192
       halved nothing at the top of the ladder - the band is budget-stable
       so far)
       Inconclusive(ladder maxed at 8192); falsifier: the 65536 leg
H-12  ? the search-budget class (10348) collapses under a larger R2
       search budget (the mono R2 budget does not transfer)
       Inconclusive(untested); falsifier: the R2 budget sweep on the
       sheets row's dominant pairs
H-13  ? the netless faces come from station reconciliation inserting points
       that segment_nets leaves SegmentNet::Missing (loft.rs ~179-188)
       Inconclusive(code-read hypothesis); falsifier: G-6 Stage 0's per-body
       Missing-net cause table
H-14  ? R4-R6's refusal on p0-only fragments ("the kept fragments do not form
       a closed, consistently oriented boundary") says nothing about the
       full cut: a two-face subset cannot close
       Inconclusive(subset input); falsifier: G-2/G-3 - R4-R6 on the WHOLE
       cut's fragments
H-15  ? the 827 interior ends are breaks in the upstream mesh-interference
       SSI polylines (mesh pairs failing to cross near shallow-angle
       contact), not ends of the true intersection; marching the exact
       intersection from each end (Newton on both surfaces) reaches a face
       boundary or another arc
       Inconclusive(no march run); falsifier: G-2B - interior ends after
       marching, and where the marches stop
H-16  ? the remaining 179 dangling ends are cross-pair continuations: the
       true curve leaves partner face B and continues against B's neighbour
       B' on the same face A, where no arc exists; marching across B's edge
       onto B' closes them
       Inconclusive(no cross-pair march run); falsifier: a march that
       continues across the partner's trim edge onto the adjacent face
H-17  ? the 18 f1/mono_downstream/wb_upper_aft excluded faces have no
       other-leaf face in their pair closure at all (the carrier enclosure is not
       a finite cell box and no pair exists), so their cover_whole bin is not a
       no-contact proof; hypothesis: the recorded row's operand pair set is
       effectively single-leaf / the pair broadphase has no candidate
       Inconclusive(the row's recording was not inspected); falsifier: read the
       recorded row's leaf count and the R2 broadphase pair list for those faces
H-18  ? the other 11 rows' measurements are deterministic too
       Inconclusive(only the two-row determinism test ran); falsifier: the 2x
       byte comparison per row (about 4-6 h of compute for the slow rows)
```

**Decisions**

```
B-1  ✓ executed in-session (23c25712) → H-6, H-7 (reported; archive pending). Route A+X of the decision tree.
B-2  ▷ RZ-75 per Amendment 1: port a certified hull into P_ij; ρ_f claim; fix the
       fallback label  ⇐ C-1 ∧ C-5 ∧ C-6 ∧ C-11 ∧ H-1
       still formally a bet on H-1, now low-risk (H-6 reported 4094/4096).
       Note: H-6/H-7 were first entered here as Proven (24700861) without an artifact,
       violating the M form; corrected to Inconclusive. Remaining premise risk is H-3
       (convergence vs budget) and H-5 (which hull). Graded-refinement and GraphCell
       re-routes deprioritized by H-6/H-7. Dispatched at base bbbf292b (slot 4), so the
       worker's packet predates H-6/H-7: its Stage 0 re-derives them; adjudication
       should check its Stage 0 numbers against H-6 (a positive control, free)
       hull choice: C-10's `enclose` is the cheapest wiring IF H-5 holds; else the
       C-9 interval form
B-3  ▷ census V8 waits until after RZ-75  ⇐ C-1 (count readouts uninformative on p₀)
B-4  ▷ RZ-74 (R0-CSE) independent of this line; dispatchable  ⇐ R[loop/packets/RZ-74.md write_allow]
B-5  ▷ the TT-6 anchor amendments executed (exclude 3388->6673, TypedU
       82->968, the excised-arc pin -> the certified-arc assertion)
       ⇐ H-8; bet: the band stays thin; re-route: re-open the predicate
       if it grows
       ✓ executed  M[the amended anchor test 1/1 in 1980s; c87cd3d3]
B-6  ✓ graded realization adopted (owner, 2026-10-27): realize constructs
       with every P2 decision graded Certified / Snapped / FloatDecided;
       refusal = construction failed; certification reported as coverage,
       never a gate; nothing FloatDecided reported as certified. Withdrawn
       (superseded, NOT resolved): H-10 (absorbed into G-1), H-11 (65536 leg),
       H-12 (R2 search-budget sweep). Line budget: mono cut renders within
       4 packets (G-1..G-3 + 1 amendment)
       R[docs/CSG_REALIZATION_BUILD_SPEC.md §16]
```

Staleness notice (2026-10-26, rule 8): C-3, C-4, C-5, C-6, C-7 and C-10 cite
arrangement.rs / carrier_bspline.rs at 16bb12b5; RZ-75 changed both files
(merge 7bce4dbc). Treat them as Inconclusive(stale) until re-read; C-6 is
superseded in substance (the drive uses the sub-net hull, C-13). C-2/C-8 carry
M_ARTIFACT format warnings only. B-2..B-4 are executed (history). H-10, H-11,
H-12 are WITHDRAWN by B-6 (superseded, not resolved).

**End of claim register.** (Bold line: the register parser stops here.)

## ROW SCOREBOARD

Standing rule (ORCHESTRATOR "Directive: build first, certify as coverage"):
lead with this table; update it at every landing. Stall tripwire: no row moves
a stage in 4 landed packets or 3 days -> stall review for the owner before any
further dispatch on the line.

Measured 2026-11-06 by `loop/geomap/sweep/t0` (SWEEP-1 tier 1: quick build, 120 s per row,
integration eb2b7909 + the sweep test, V6 off). Wall times are not performance numbers. **Nothing
here is certified:** a constructed row is FloatDecided at best. "Constructs alone" for one leaf
means the leaf builds and passes through R6 with no Boolean in it.

### Monocoque and its parts (fixtures exist; measured)

| row | first refusing stage | blocker | next |
|---|---|---|---|
| `f1/monocoque` whole row | **not attempted as a real row** | needs the ladder below | ladder |
| cut (skin - cavity; `f1/ladder/00_cut`) | **constructs** | none. 3,570 faces, 18,038 triangles, volume 607,077,602 vs OCC 608,993,433 (-0.31%) | surface distance, SURFDIST-1 |
| `f1/ladder/01..17` (cut + 1..17 bodies) | measured at 20 min (tier 2) | **01: constructs** (TRACE-1, landed 11-07 `2347059f`) - invariant 1 only. **02:** R3 `r3_incidence`, 112 unpaired (TRACE-1 inv 2; audit: 110 partnerless non-shared, 2 shared-edge). **03-17:** R3 `cover_complete` carrier-refused, additive per body: headrest 3 cells (03-06), wb_upper_aft 18 faces (07-08; the standalone row is the probe), lower-wishbone skin 344/403 + leaf 10/11 46/95 (09-14), hoop leaf 16 990-1000/1037-1047 (15). | FLOW-1 / COVER-1 / START-1 |
| `f1/grown/blister_skin` | **R4** | `SeedUncertified` fragment 2856 (no box seed); SEEDFLOAT-1 landed and the census run reaches **R4 with no refusal** (R5/R6 not rerun) | FLOW-1 then re-run |
| `f1/grown/rim_bead_skin` | **R4** | With SEEDFLOAT-1 the census reaches R4 and refuses on a T3 parity cycle at leaf 0 face **1526** (fragments 3735/3736), partner_has_crossing=false; the older face-257 note moved; the opposite-seed rerun is unmeasured | RIMBEAD-2 / FLOW-1 for the seed rerun |
| `f1/grown/headrest_shoulder_skin`, `_mirror_skin` | **R3** | `no_arcs` on 3 cells: leaf 1 faces 216, 217 (fan caps), leaf 0 face 2132 (mirror 2151). Was 19 before HEADREST-1; census: 3 need_arc with certified contact - not COVER | START-1 |
| `f1/mono_downstream/wb_upper_aft`, `_mirror` | **R3, alone** | `carrier-refused` on faces 96-100, 108, 111-113, ... a single leaf refusing. census: 18 `cover_whole` candidates (positive proof needed) | COVER-1 / FLOW-1 |
| other 15 bodies alone (blister, rim_bead, 2 headrests, hoop, 2 stays, 2 racks, wb_lower x4, wb_upper_fwd x2) | **construct alone** | none alone; faces 143-1,228 | the ladder |

### Other F1 rows with fixtures

| row | first refusing stage | blocker | next |
|---|---|---|---|
| `f1/engine_cover_core` | timed out at 120 s (was R3 at about 50 min) | census of 117 cells: 102 `need_arc` / 15 `contact_search`; the arc-production gap is the majority (the old search-budget story is the minority) | START-1; CONTACT-1 for the 15 |
| `f1/engine_cover_sheets` | timed out at 120 s (R2, no return after 40 min on 11-05) | census: 2 `contact_search` (leaf 1 faces 19, 1526) | CONTACT-1 |
| `f1/engine_cover_sill_trimmed` | **constructs alone** | none alone | the composed row |
| `f1/track_rod_left` | **R3** | census: 1 `need_arc` (no usable arc) | START-1 |
| `f1/loft_cut_pair` | **R3** | census: 272 `cover_whole` (disconnected, no contact, unanimous point) - COVER-1 needs the face-level positive proof | COVER-1 / FLOW-1 |

### Rows from REC-1 (branch `packet/REC-1`, NOT merged; **legacy route, `LOOK_REALIZE=0`, so not trustworthy**)

| rows | stops at | blocker |
|---|---|---|
| `f1/beam_wing` | passes R4 by dump; R5-R6 unmeasured | disjoint bodies, every pair float-decided; not a real Boolean |
| `f1/diffuser` | R1 | authored leaf not closed: edge 2351 (1166-1277) used once |
| `hypercar/wheels` | R1 | `RefinementImpossible`: loft station 0's runs don't chain into a ring |
| `f1/drs_flap`, `f1/halo` | R2 | timed out at 300 s, possibly just short |
| `f1/front_wing` | input layer | timed out at 300 s |
| `f1/power_unit`, `f1/suspension_front` | recording | timed out |
| 17 other F1 rows: airbox, cockpit, 4 corners, details, drivetrain, drs_actuator, floor, nose, rear_wing, 2 sidepods, steering_rack, suspension_rear, track_rod_right | authoring | `unsupported_envelope` or `uncertified_containment` |
| 12 other hypercar rows: aero, body, brakes, chassis, details, glazing, hinge, interior, lighting, powertrain, 2 suspensions | authoring | same, plus `hypercar/interior` (`_BooleanResult` placement) and `hypercar/powertrain` (spline-profile revolve) door gaps |

Row moves: cut constructs 11-05 (EC-1); rim bead skin R3 -> R4 11-06 (RIMBEAD-1); **ladder/01_blister R4 -> constructed 11-07 (TRACE-1, merge `2347059f`, verified at `51d99f84`)**. HEADREST-1 and SEEDFLOAT-1 were the two no-move landings before it; the no-move count resets. Re-sweep tier 1 pending; ladder 02-17 still carries the 11-06 tier-2 numbers. Tripwire: not tripped.
SEEDFLOAT-1 landed c308fd24 (row delta: none; rim bead's next blocker is the face-257 parity, now TRACE-1). repscan follow-up 8991f65b (seed_float scanned; boundary_extent tag restored; failopen 166 = true count).

Tripwire 2026-11-01: TRIPPED (GM-3, GM-3B, TH-1, G-8 landed; mono at R4
since 10-31). Stall review loop/STALL_REVIEW_2026-11-01.md; no dispatch on
the mono line until the owner answers.

## HANDOFF 2026-11-07 late (read this first; supersedes the 10:20 block and every operator block; those are archived verbatim in loop/archive/STATE_operator_blocks_2026-11-07.md)

### State at handoff (HEAD 363e7c28; verified by slot_status/git)
- **LANDED today:** TRACE-1 (merge `2347059f`, verified `51d99f84`; row move `f1/ladder/01_blister`
  R4 -> constructed, cut bit-identical; invariants 2-3 booked) and CENSUS-1 (measurement, merge
  `423f0689`, hand-landed - **bins advisory**, see the audit).
- **FINISHED, NOT LANDED - RELWARN-1** (`packet/RELWARN-1@ffcb6c5e`, base `ce0d33c`): the plain
  release build exits 0 and `cargo test --release -p truck123d --test render1_mono_glb --no-run`
  exits 0 - the PERF-0 artifact exists. Its auto-verify was **refused at 18:18 on commit headroom**
  (2.6 GB < 3); there is no new VERDICT. **Next: re-queue
  `python loop/verify_queue.py 10:RELWARN-1:ce0d33c` when commit headroom >= 3 GB, then
  `python loop/land_packet.py --slot 10 --packet loop/packets/RELWARN-1.md`.** Row delta will be
  none (build unblock; it enables PERF-0).
- **FINISHED, NOT LANDABLE AS-IS - CONTACT-1** (`packet/CONTACT-1@b1c21bfb`, base `52510089`):
  RESULT **partial**. Code+tests are committed (`r2_progress.rs`, graded search-budget pairs, the
  cover re-grade, the cut-neutrality and bracket tests), but its Stage 0 pair table is **missing**
  (the 25-min watchdog fired inside `nary_contact` under the shared queue) and the packet's
  done-when requires `contact1.json`. **Do not land it.** Re-dispatch only the Stage 0/2 measurement
  leg on an idle machine (the RESULT's `next`: `LOOK_R2_PROGRESS=1`, 25-min external watchdog), fill
  the table, then verify `b1c21bfb`+amendment (`2:CONTACT-1:52510089`) and land.
- **RUNNING - FLOW-1** (slot 0, pid 26856, base `d27e317`, ctx 257k): re-derives every CENSUS-1
  disposition from positive proofs (face-level pair closure + enclosure boxes, measured trace without
  the budget skip), the identity/cycle re-derivation including the opposite-seed rerun, and a
  provenance ledger; it diffs CENSUS-1. Leave it; it is iterating `flow1_measure`.
- **Machine:** RAM ~2.1 GB, commit headroom ~1.4 GB (FLOW-1's test resident), disk 16.4 GB. That is
  why RELWARN is unverified: wait for FLOW-1 to exit and the floor to clear. Heartbeat/watchdog/
  operator runner are up (11448/13916/10744). No other worker; slots 1/4/5/7/9 idle residues, 6
  REC-2 owner-held, 8 Defender false positive.
- **Before any landing:** land_packet refuses a dirty tracked tree; the operator's current cycle files
  (`loop/OPERATOR_LOG.md`, `OPERATOR_ESCALATIONS.md`, `loop/cargoq/*.log`, `operator2.log`) may be
  uncommitted - commit them first (pre-landing snapshot), never amend.

### Immediate queue, in order
1. **FLOW-1 finishes:** read `loop/geomap/flow1/{faces,cells,unpaired,cycles,provenance}.csv`,
   `summary.json`, `REPORT.md`, and its CENSUS-1 diff. Its positive proofs decide the next scopes
   (below). Verify it if headroom allows (`0:FLOW-1:d27e317`), else hand-land it with the scoped
   check + determinism/control evidence (the CENSUS-1 precedent).
2. **RELWARN verify -> land** (command above) as soon as commit headroom >= 3 GB.
3. **PERF-0** (needs `V6OPT-1, RELWARN-1`) becomes dispatchable after RELWARN lands. It is a
   **quiet-machine** measurement: `busy_check.py` at both ends is binding, and the release artifact
   now exists. Prefer a window with no other worker or verify; mono release timings are step 1 (~1 h),
   OCC + RIP profile ~2 h more. If the machine cannot be quiet, report - do not record a timing.
4. **COVER-1** dispatches after RELWARN lands (needs `CENSUS-1, RELWARN-1`; nary.rs overlap).
   Predicate stays strict: whole-face `FloatDecided` only with a **face-level positive no-contact
   proof against every other leaf**, not the census's advisory `cover_whole`. Use FLOW-1's
   `faces.csv`.
5. **FLOW-1 outcomes decide the rest:** **START-1** (new) owns measured certified-contact +
   measured no-usable-arc (155 candidates: engine-core 102, headrest 3, hoop 34, track_rod 1,
   ladder 15); **FLOW-2** carries a typed failure kind and/or cell key if the loss is at the cell
   boundary; **TRACE-1 invariant 2** must be scoped from the 2 shared-edge crossings, not the 110
   partnerless non-shared cells; the rim_bead cycle is face 1526 and needs the opposite-seed rerun.

### Load-bearing CENSUS-1 audit facts (`loop/audits/2026-11-07_census1_audit.md`)
- No verify gate ran (operator hand-landing on a scoped `cargo check`; slot 0 VERDICT stale from
  CC-000). Counts reproducible; bins advisory.
- `cover_whole` (360; 88 real) has no positive no-contact proof (`pair_no_contact=0` on all 360) and
  its `has_arc` leg is **unmeasured** on the cover-completeness rows (the trace was budget-skipped).
- `need_arc` (155) overlaps search budget **136/155**; 173 cells touch the search-budget class, not
  37. Sub-causes: no_arcs 80, off_intersection+unmatched_exit 33, edge_side_gap+off_intersection+
  unmatched_exit 27, edge_side_gap 15.
- Unpaired: **110/112 are `partner_has_crossing=false` AND `on_shared_authored_edge=false`**; only
  2 are shared-edge, at uv 0.4378. The rim_bead cycle is leaf 0 face **1526**,
  `partner_has_crossing=false`, opposite seed **not measured**.
- Provenance holes: `TraceFailure {stage, detail}` is prose (R3's `ExclusionClass::of_excluded` and
  the census both parse it); `ExcludedLeaf` carries no cell/domain key; absence from
  `Contacts::pairs()` is a broadphase fact, not a no-contact proof (the enclosure test is); the
  independent trace is per-face.

### Traps for the next session
- **G9 line targets are total lines** (`read_text().splitlines()` / `git show ... | python`), never
  PowerShell's non-blank `Measure-Object -Line` (the 3775/1785 vs 4140/1871 error cost two rounds).
- **verify preflight:** disk >= 15 GB and commit headroom >= 3 GB; the queue refuses otherwise
  (RELWARN's 18:18 refusal at 2.6 GB). `clean_stale.sh` needs Git Bash
  (`C:\Program Files\Git\bin\bash.exe`), not WSL.
- **fmt:** `cargo fmt --all -- --check` is not clean at base (tools/repscan, vendor); scope to the
  changed files.
- **The operator rewrites the volatile STATE block every ~20 min;** the durable handoff is this
  section. Never act on the archived operator blocks.
- **Census bins are advisory.** Do not scope a packet on `cover_whole`/`need_arc` without FLOW-1's
  positive proof or an explicit `unknown:<reason>`.

### TRACE-1 (landed; invariants 2-3 are the next packet)
- **Invariant 1 landed** (merge `2347059f`, verified ACCEPTED at `51d99f84`, filing `b03e4741`):
  the cross-leaf partner is carried through `CellSegment`/`FragmentGeometry`/`GraphEdge`; propagators
  flip the named partner. Row: `f1/ladder/01_blister` R4 -> constructed; the cut is bit-identical.
- **Not implemented (booked):** invariant 2 (one crossing identity per authored edge, shared by both
  incident faces) and invariant 3 (parity). Their test rows are `02_rim_bead` (112 unpaired) and
  `f1/grown/rim_bead_skin` (face-257 cycle); the worker RESULT's `next` is the spec.
- **Do not re-verify or re-land `51d99f84`.** The ledger row + note record the accepted evidence. The
  packet text now carries the correct total-line bases (nary 4140 / nclassify 1871); G9 targets are
  total lines (`splitlines()`), never PowerShell's non-blank `Measure-Object -Line`.

### CENSUS-1 (landed 423f0689) - audited; the bins are advisory
Full evidence: `loop/audits/2026-11-07_census1_audit.md`. Headline corrections:
- **No verify gate ran** (operator hand-landing on a scoped `cargo check`; slot 0's VERDICT is stale
  from CC-000). The counts are reproducible; the dispositions are not proofs.
- `cover_whole` (360; 88 real) = no identity + no certified contact + no search-budget pair +
  `has_arc==false` + unanimous **face-centroid** ray. `pair_no_contact=0` on all 360 and the trace was
  **unmeasured** on those cover-completeness rows. COVER-1 still needs the face-level positive proof.
- `need_arc` (155) is priority-ordered: **136 also carry search-budget pairs** -> 173 cells touch the
  search-budget class, not 37. Sub-causes: no_arcs 80, off_intersection+unmatched_exit 33,
  edge_side_gap+off_intersection+unmatched_exit 27, edge_side_gap 15.
- **110 of the 112 unpaired 1-cells are `partner_has_crossing=false` AND
  `on_shared_authored_edge=false`**; only 2 are shared-edge cases, at uv 0.4378 (not a 2.8e-8 sliver).
  Do not scope TRACE-1 invariant 2 on "the sliver class" alone.
- The rim_bead cycle is leaf 0 face **1526** (not 257), `partner_has_crossing=false`;
  `seed_answer_independent=not_measured`.
- **Provenance holes:** `TraceFailure {stage, detail}` is text-only (R3's `ExclusionClass::of_excluded`
  and the census both parse prose); `ExcludedLeaf` carries **no cell/domain key**; absence from
  `Contacts::pairs()` is a broadphase fact, not a no-contact proof (the enclosure test is); the
  independent trace is per-face, so cell-level "arc touches" is unknown.
- **FLOW-1** (slot 0, pid 26856, base `d27e317`) re-derives every disposition from positive proofs:
  face-level pair closure with enclosure boxes, measured trace without the budget skip, identity/cycle
  including the opposite-seed rerun, provenance ledger; it diffs CENSUS-1 explicitly. No production
  change.
- COVER-1's predicate stays strict (proven no contact against every other leaf) and it is held on
  `needs: [CENSUS-1, RELWARN-1]`; CONTACT-1 is RUNNING; R2T-1 is SUPERSEDED by CONTACT-1.

### Overnight repairs (2026-11-06/07)
- The operator ignored the holds and dispatched REC-2, PERF-0, RZ-42, GM-2B; REC-2 stalled with 10
  changed files; disk hit 2.9 GB; nothing was merged.
- Cleanup: stopped the runners/workers, killed orphan sweeps, archived REC-2's diff
  (`loop/slots/6/abandoned-rec2-*.patch`), removed the worktrees/targets for slots
  0,4,5,6,7,8,9 (new_slot recreates; slot 6's diff is archived), disk 22 GB. Restarted the operator and
  watchdog with the 90-min stall threshold.

### Linter / identity state
- `repscan --check` green at `8991f65b`: `seed_float.rs` is scanned, `boundary_extent` is tagged,
  fail-open is 166 = the true count (161 -> 166: the 5 newly-scanned defensive sites + the typed-refusal
  let-else at `nclassify.rs:145`). TRACE-1's branch carries registry churn; on merge, resolve registry
  conflicts by regenerating with repscan (the trap).
- Identity is enforced by construction within R3/R4 (u64 ids, pairwise-distinct validation, incident
  signature, adjacency keyed by ids). The 8 R2-b nearest-search sites remain the known exceptions and
  are exactly the map for TRACE-1's invariant 2.

### Tripwire
Last landed row move RIMBEAD-1; HEADREST-1 and SEEDFLOAT-1 landed with no move. TRACE-1's partial is a
pending row move (`01` R4 -> constructed). If it lands, update the row scoreboard and re-sweep tier 1.

### 11-06 overnight history (do not act on the "running" lines below)

### OVERNIGHT 2026-11-06 23:45 (owner directive; supersedes the old "what is running" text)

- **Running:** CENSUS-1 (slot 10), TRACE-1 (slot 3). **Held on CENSUS-1:** COVER-1, CONTACT-1
  (dispatch them when it lands). R2T-1 is SUPERSEDED by CONTACT-1.
- **Owner holds (BLOCKED in PACKETS; do not flip READY, do not dispatch):** REC-2, PERF-0,
  EVID-1-HASH-ID, EVID-2-ROUTE-SPEC, EVID-3-CONSERVE, EVID-4-ORACLES, RZ-42, BC-090.
  GM-2B's stale READY row is DONE (merged 3b492643).
- **Landing bar:** the packet's done-when scoped checks at merged HEAD (charter step 2). If a
  `VERDICT.json` exists in the slot, read it; never merge a REJECTED verdict. A RESULT is a claim,
  not a verdict.
- **Identity provenance (audited 2026-11-06):** R3/R4 enforce identity by construction - u64 ids,
  pairwise-distinct validation (`nary.rs:1819`), provenance-derived incident signatures checked
  against the fragment (`nclassify.rs:81`), adjacency keyed by `(owner, from_id, to_id)`
  (`nclassify.rs:299`); no coordinate matching creates or merges identities. The 8 R2-b
  nearest-search sites are the known recovered-identity exceptions, enumerated in
  `loop/registry/recovered_identities.json`. The trace 1-cell partner/shared-side gap is TRACE-1.
  repscan is green at 8991f65b: seed_float.rs is scanned, `boundary_extent` is tagged, failopen 166
  is the true count.
- **Tripwire:** 2 of the 4 no-move landings since RIMBEAD-1. A third landing without a row move
  requires the stall review before the next dispatch.
- **Do not author new per-row cover packets:** HEADREST-2 / wb_upper_aft / track_rod_left / hoop /
  lower-wishbone are COVER-1's test cases; RIMBEAD-2's trace half is TRACE-1; R2T-1's measurement is
  CONTACT-1's Stage 0.

[operator 2026-11-07T14:51Z] CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Running: slot 10 CENSUS-1 WAITING_CARGO (cargo test `census1_cells the_ray_oracle` alive; leave it).
  Slot 3 TRACE-1 FINISHED but **verify REJECTED** at 14:49Z (G9 RATCHET: nary.rs 4204 / nclassify.rs 2068
  > 1500; V3 LINT_FINDINGS_IN_DIFF: clippy indexing/expect) and its RESULT is PARTIAL (invariant 1 only;
  2/3 not implemented) - **not landed, escalated**.
- Held on CENSUS-1: COVER-1, CONTACT-1 (`blocked on ['CENSUS-1']`; dispatch ran, 0 dispatched).
- Landed this cycle: none. Board: 11 slots, 1 live (slot 10), 10 terminal residues/owner-holds (0 BC-090,
  1 RZ-42 SPEC_GAP, 2 PERF-0, 3 TRACE-1, 4 REC-1, 5 GM-2B, 6 REC-2, 7 V6HOIST-1, 8 RZ-44, 9 RENDER-1).
- Machine: heartbeat exactly 1 (pid 11448), watchdog UP (pid 13916), disk 22.0 GB free (>15),
  RAM ~1.7-2.5 GB free (**below the 3 GB floor**), cargoq `{"ok":true,"queued":2,"running":true}`.
- Registry: 801 good / 0 bad; READY=4 (CENSUS-1, TRACE-1, COVER-1, CONTACT-1); 24 BLOCKED left untouched
  (documented OWNER_BLOCKED/BOOKED-BLOCKED/semantic, not needs-blocked).

[operator 2026-11-07T15:23Z] CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Running: slot 10 CENSUS-1 (pid 32560) genuinely alive - events 0.9 min old at sweep; worker editing
  `truck123d/tests/census1_cells.rs` and running `cargo test ... census1_cells the_ray_oracle` via cargoq.
  Leave it.
- Slot 3 TRACE-1 FINISHED, RESULT PARTIAL, verify REJECTED at 14:49Z -> **not landed, escalated**
  (unchanged). Next action is a rework (move partner logic out of nary/nclassify, fix the 5 clippy
  sites), not a re-verify.
- Held on CENSUS-1: COVER-1, CONTACT-1 (`blocked on ['CENSUS-1']`; dispatch ran, 0 dispatched).
- Landed this cycle: none. Board: 11 slots, 1 live (slot 10), 10 terminal residues/owner-holds
  (0 BC-090 held, 1 RZ-42 SPEC_GAP/held, 2 PERF-0 held, 3 TRACE-1, 4 REC-1, 5 GM-2B held,
  6 REC-2 held, 7 V6HOIST-1, 8 RZ-44, 9 RENDER-1).
- Machine: heartbeat exactly 1 (pid 11448; the 2nd command-line match was this query itself), watchdog
  UP (pid 13916), disk 23.4 GB free (>15), RAM ~1.24 GB free (**below the 3 GB floor**), cargoq
  `{"ok":true,"queued":3,"running":true}`. Slot 8's "DEAD?" pid 33116 is DefenderSessionHelper.exe,
  not a worker (false positive).
- Registry: check_registry 801 good / 0 bad; READY=4 (CENSUS-1 running, TRACE-1, COVER-1, CONTACT-1);
  24 BLOCKED left untouched (OWNER_BLOCKED/BOOKED-BLOCKED/semantic). packet_lint clean on all 4 READY.
  `gen_packet --check-all` did not finish inside a 3 min bound; no anchor failure surfaced before timeout.

[operator 2026-11-07T15:52Z] CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Running (2 live, both progressing): slot 10 CENSUS-1 (pid 32560) WAITING_CARGO, events 14 min old,
  running `cargo test ... census1_cells the_ray_oracle` via cargoq - leave it; slot 3 TRACE-1 (pid 37736)
  WAITING_CARGO, events 11 min old, actively reworking (edits in `nclassify.rs` + `cargo check -p
  truck-shapeops`). Note: `slot_status` labels slot 3 FINISHED because of the stale attempt-1 RESULT; the
  worker itself is alive and reworking - leave it.
- Landed this cycle: none. No FINISHED slot has RESULT status DONE: slot 1 RZ-42 SPEC_GAP (owner hold),
  slot 2 PERF-0 stopped (owner hold), slot 3 TRACE-1 PARTIAL (verdict REJECTED at `2ea477b3`; rework in
  progress). Nothing merged.
- Unblocked this cycle: none. Both workers alive and WAITING_CARGO with fresh events (no QUESTION / 402 /
  dead-with-work). Stale pids on slots 4/7/8/9 are residues of landed rows; slots 0/5/6 are owner-held.
- Registry: 801 good / 0 bad; READY=4 (CENSUS-1 running, TRACE-1 reworking, COVER-1, CONTACT-1).
  `gen_packet --check` (by path) holds for all 4 (no runnable anchors = unchecked; path WARNs only);
  `packet_lint` clean on all 4. 24 BLOCKED rows left untouched (OWNER_BLOCKED/BOOKED-BLOCKED/semantic).
- Dispatch: `dispatch_ready.py --max-workers=4` (dry-run then real) -> `slots: 11 (0 running, 7 free);
  slot-assigned packets: 5; COVER-1: blocked on ['CENSUS-1']; CONTACT-1: blocked on ['CENSUS-1'];
  dispatched 0`. No warm-build failures.
- Machine: heartbeat exactly 1 (pid 11448; the 2nd match was this query), watchdog UP (pid 13916),
  disk 22.0 GB free (>15), RAM 3.5 GB free (>3.0 floor this cycle), cargoq
  `{"ok":true,"queued":2,"running":true}`.
- Blockers: CENSUS-1 (gate for COVER-1/CONTACT-1) and the TRACE-1 rework (G9 ratchet + V3 lint) in flight.

[operator 2026-11-07T16:19Z] CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Running (2 live, both progressing): slot 10 CENSUS-1 (pid 32560) WAITING_CARGO, events ~17 min old,
  `cargo test ... census1_cells` via cargoq - leave it; slot 3 TRACE-1 rework (pid 37736) WAITING_CARGO,
  events ~5 min old, actively reworking (verify waiter pid 15840 `--after-pid 37736 3:TRACE-1:8991f65b`).
  `slot_status` still labels slot 3 FINISHED from the stale attempt-1 RESULT; the worker is alive - leave it.
- HEAD moved during this cycle to `7fce56f2` (owner commit 11:16:47 - the owner is active): PERF-0 was
  **un-held** in `loop/OPERATOR_HOLD` behind the new RELWARN-1 packet (retire 36 release warnings,
  deletion-only), which `needs: [TRACE-1]`; PERF-0 now `needs: [V6OPT-1, RELWARN-1]`; the slot-2 stop
  RESULT is filed at `loop/results/PERF-0/0001.json`.
- Landed this cycle: none. No FINISHED slot has RESULT status DONE: slot 1 RZ-42 SPEC_GAP (owner hold),
  slot 2 PERF-0 stopped (reset to IDLE by dispatch, now blocked on RELWARN-1), slot 3 TRACE-1 PARTIAL
  (verdict REJECTED at `2ea477b3`; rework in progress). Nothing merged.
- Unblocked this cycle: none. Both workers alive in WAITING_CARGO with fresh events; slots 4/7/8/9 are
  landed-row residues (slot 8 pid 33116 = DefenderSessionHelper.exe, false positive); slots 0/5/6
  owner-held. Slot 6 shows a live `loop/geomap/rec2/probe_rows.py` (REC-2 owner-held) - not touched.
- Registry: check_registry **802 good / 0 bad**. `packet_lint` clean on CENSUS-1/TRACE-1/COVER-1/CONTACT-1;
  RELWARN-1 carries two FORMAL_MODEL WARNs (hypothesis binding + missing outcome row - semantic,
  owner-authored). `gen_packet --check` holds for all five (no runnable anchors = unchecked; path WARNs
  only). 23 BLOCKED rows left untouched (OWNER_BLOCKED/BOOKED-BLOCKED/semantic).
- Dispatch: `dispatch_ready.py --max-workers=4` (dry-run then real) -> `slots: 11 (0 running, 7 free);
  slot-assigned packets: 5; COVER-1: blocked on ['CENSUS-1']; CONTACT-1: blocked on ['CENSUS-1'];
  RELWARN-1: blocked on ['TRACE-1']; PERF-0: blocked on ['RELWARN-1']; dispatched 0`. The stopped-slot
  path reset slot 2 before the needs gate refused (no work lost; RESULT archived under loop/results).
- Machine: heartbeat exactly 1 (pid 11448; 2nd match = this query), watchdog UP (pid 13916), disk
  21.7 GB free (>15), RAM 3.6 GB free (>3.0 floor), cargoq ping ok (`queued 2, running true`).
- Blockers: CENSUS-1 (gate for COVER-1/CONTACT-1) and the TRACE-1 rework (G9 ratchet + V3 lint) in flight;
  PERF-0 waits on RELWARN-1, which waits on TRACE-1.

[operator 2026-11-07T17:28Z] CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Running (1 live): slot 10 CENSUS-1 (pid 32560 / opencode 26560) - `slot_status` labels it STALLED at ~18 min
  because events.jsonl is old, but the `census1_cells` measurement binary (pid 4188) is actively running
  (started 12:00, ~993 s CPU) - WAITING on a long measurement, not dead - leave it. Slot 3 TRACE-1 rework is
  now **FINISHED** (attempt-1 residue replaced): its RESULT status is "REWORK COMPLETE" (not DONE).
- Landed this cycle: **none**. Slot 3 TRACE-1 verify ran at 12:09:59 and returned **REJECTED** at `308df5b7`:
  G9 RATCHET FAIL (vendor/truck/truck-shapeops/src/boolean/nary.rs 4141 > 1500) and V3 lint FAIL (panic! in
  geomap.rs:7402 and trace1_tests.rs:16/19/43/68). Not mergeable (non-DONE + REJECTED verdict) -> escalated.
  Slot 1 RZ-42 SPEC_GAP (owner hold); slot 2 PERF-0 stopped/blocked (owner un-held, waits RELWARN-1).
- Unblocked this cycle: none. No IDLE/DEAD>15min worker holds live work; slot 10 is live-running a census;
  slots 4/7/8/9 are landed-row residues (slot 8 pid 33116 = DefenderSessionHelper.exe, false positive);
  slots 0/5/6 owner-held. No QUESTION / 402 / reset.
- Registry: check_registry **802 good / 0 bad**. READY=4 (CENSUS-1 running, TRACE-1 rejected, COVER-1,
  CONTACT-1). `packet_lint` clean on all 4; `gen_packet --check` holds (no runnable anchors = unchecked;
  path-WARN only). 23-24 BLOCKED rows left untouched (OWNER_BLOCKED/BOOKED-BLOCKED/semantic).
- Dispatch: `dispatch_ready.py --max-workers=4` -> `slots: 11 (0 running, 7 free); slot-assigned packets: 4;
  COVER-1: blocked on ['CENSUS-1']; CONTACT-1: blocked on ['CENSUS-1']; RELWARN-1: blocked on ['TRACE-1'];
  PERF-0: blocked on ['RELWARN-1']; dispatched 0`. No warm-build failures; no slot reset this cycle.
- Machine: heartbeat exactly 1 (pid 11448), watchdog UP (pid 13916), disk ~25.0 GB free (>15), RAM 4.4 GB
  free (>3.0), cargoq ping ok (`{"ok":true,"queued":0,"running":false}`).
- Blockers: CENSUS-1 (gate for COVER-1/CONTACT-1); TRACE-1 rework rejected again (G9 nary.rs split + V3
  panic!/clippy - vendor edits outside the operator MAY list, IN_SESSION_EDITS absent) -> human-owned;
  PERF-0 waits on RELWARN-1, which waits on TRACE-1.

[operator 2026-11-07T18:01Z] CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Running (1 live): slot 10 CENSUS-1 (pid 32560 / opencode 26560) - `slot_status` labels it STALLED but
  the `census1_cells` measurement binary (pid 4188, started 12:00) is still actively running (~3322 s CPU,
  `census1_measure --exact --ignored`) - WAITING on the long measurement, not wedged - leave it.
- Landed this cycle: **none**. Slot 3 TRACE-1 RESULT `REWORK COMPLETE` (not DONE) + VERDICT REJECTED at
  `308df5b7` (G9 nary.rs 4141 > 1500; V3 panic! in geomap.rs:7402 + trace1_tests.rs:16/19/43/68) -> not
  merged, carry escalated. Slot 1 RZ-42 SPEC_GAP (owner hold); slot 2 PERF-0 stopped (waits RELWARN-1).
- Unblocked this cycle: none. Slot 10 is live-running a census; slots 4/7/8/9 landed-row residues (slot 8
  pid 33116 = DefenderSessionHelper.exe, false positive); slots 0/5/6 owner-held. No QUESTION / 402 / reset.
- Registry: check_registry **802 good / 0 bad**. packet_lint clean on CENSUS-1/TRACE-1/COVER-1/CONTACT-1/
  RELWARN-1; gen_packet --check "all checked claims hold" (path-WARN only). 23-24 BLOCKED rows untouched
  (OWNER_BLOCKED/BOOKED-BLOCKED/semantic). No flips.
- Dispatch: `dispatch_ready.py --max-workers=4` -> `slots: 11 (0 running, 7 free); slot-assigned packets: 4;
  COVER-1 blocked on ['CENSUS-1']; CONTACT-1 blocked on ['CENSUS-1']; RELWARN-1 blocked on ['TRACE-1'];
  PERF-0 blocked on ['RELWARN-1']; dispatched 0`. No warm-build failures.
- Machine: heartbeat exactly 1 (pid 11448), watchdog UP (pid 13916), disk 24.9 GB free (>15), RAM 4.8 GB
  free (>3.0), cargoq ping ok (`{"ok":true,"queued":0,"running":false}`).
- Blockers: CENSUS-1 (gate for COVER-1/CONTACT-1) still measuring; TRACE-1 rework rejected again (G9 nary.rs
  split + V3 panic!/clippy - vendor edits outside the operator MAY list, IN_SESSION_EDITS absent) ->
  human-owned; PERF-0 waits on RELWARN-1, which waits on TRACE-1.

[operator 2026-11-08T06:19Z] (local 01:19 EST) CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Board: 11 slots, **0 live workers**. slot 0 FLOW-1 FINISHED `takeover_partial` (RESULT says do NOT
  re-dispatch cold; per-row cargoq measurements still draining, `flow1_measure` cargo pid 24176/6092
  running since 00:40 local); slot 2 CONTACT-1 FINISHED `partial` (Stage 0 pair table missing, do not
  land as-is); slot 1 RZ-42 FINISHED `SPEC_GAP` (owner hold); slot 3 TRACE-1 FINISHED (already landed
  2347059f); slot 10 RELWARN-1 FINISHED (merged by the orchestrator at **113f8051**, see below). Slots
  4/5/6/7/8/9 stale IDLE residues (REC-1 complete, GM-2B/REC-2 owner-held, V6HOIST-1 inconclusive,
  RENDER-1 landed, slot-8 pid 33116 = recycled Defender false positive).
- **RELWARN-1: MERGED but NOT bookkept.** `113f8051` ("merge: RELWARN-1 (scoped done-when at merged
  HEAD; verify preflight refused on commit headroom, no code verdict)") is an ancestor of HEAD `039aaede`.
  The worker RESULT status is the non-DONE string `"landed"`; `loop/results/RELWARN-1.json` absent; no
  LEDGER row; PACKETS.jsonl row still READY. Charter step 2 forbids landing/bookkeeping a non-DONE
  RESULT, so this cycle DID NOT file/flip it -> escalated as the single mechanical blocker on the line.
- Landed this cycle by the operator: **none.** No FINISHED slot has an unlanded DONE RESULT. TRACE-1
  (`2347059f`) + CENSUS-1 (`423f0689`) already landed; the TRACE-1 results-filing defect is fixed at
  `039aaede`.
- Unblocked this cycle: **none.** No QUESTION / APIError 402 / dead-with-work. FLOW-1's queued per-row
  measurements are legitimate cargoq children of a FINISHED worker (do not reap); stale IDLE slots are
  landed/held/obsolete residues.
- Registry: `check_registry` **803 good / 0 bad**; `packet_lint` **clean** on COVER-1/CONTACT-1/FLOW-1/
  RELWARN-1/PERF-0; `gen_packet --check` "all checked claims hold" (COVER-1/PERF-0, path-WARN only).
  **0 flips**: BLOCKED rows with satisfied needs are the parked backlog (BG-CK-SPLINE-CENSUS,
  DEF-SPINEFRAME-GRAZE, DEF-TESS-ANALYTIC-SEAM, DEF-SEEDRAY-B, RDEF-M4-NUMERIC-TIER,
  LP-DIAG-2-STACK-SAMPLER, TTC-*-VENDOR, G-6, PANEL-1) plus owner holds (BC-090, EVID-1/2/3, RZ-42,
  REC-2) - left parked per the 2026-11-06 directive.
- Dispatch: `dispatch_ready.py --max-workers=4` -> `slots: 11 (0 running, 6 free); slot-assigned
  packets: 6; COVER-1 blocked on ['RELWARN-1']; PERF-0 blocked on ['RELWARN-1']; dispatched 0; workers
  now ~0/4`. No warm-build failures; no slot reset.
- Machine: heartbeat exactly 1 (pid 11448), watchdog UP (pid 13916), disk **20.0 GB free (>15)**, RAM
  **4.5/15.7 GB free (>3.0)**, cargoq ping `{"ok":true,"queued":6,"running":true}` (busy with FLOW-1's
  per-row measurement jobs - NOT quiet; a PERF-0 timing now would be contaminated).

[operator 2026-11-08T07:27Z] (local 02:27 EST) CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Board: 11 slots, **0 live workers**. HEAD `6b98eada`. slot 0 FLOW-1 FINISHED `takeover_partial`
  (RESULT says do NOT re-dispatch cold; per-row cargoq measurements still draining); slot 2
  CONTACT-1 FINISHED `partial` (Stage 0 pair table missing, do not land as-is); slot 1 RZ-42
  FINISHED `SPEC_GAP` (owner hold); slot 3 TRACE-1 FINISHED (already landed `2347059f`); slot 10
  RELWARN-1 FINISHED and now properly booked (see below). Slots 4/5/6/7/8/9 stale IDLE residues
  (REC-1 complete, GM-2B DONE / REC-2 owner-held, V6HOIST-1 inconclusive, RENDER-1 landed, slot-8
  pid 33116 = recycled Defender false positive).
- **RELWARN-1 blocker RESOLVED** (supersedes the four 06:19Z-era carries): merge `113f8051` is an
  ancestor of HEAD; `249bfe2b` files it DONE with `loop/results/RELWARN-1.json`, a LEDGER row
  (`worker_commit ffcb6c5e`, `merge 113f8051`, row delta none), and a DONE PACKETS.jsonl row. Deps
  of COVER-1 and PERF-0 are therefore satisfied, but both rows remain BLOCKED for explicit reasons
  (COVER-1 note: dispatch after FLOW-1 lands; PERF-0 note: quiet window), so they were NOT flipped.
- Landed this cycle by the operator: **none.** No FINISHED slot has an unlanded DONE RESULT. TRACE-1
  (`2347059f`), CENSUS-1 (`423f0689`) and RELWARN-1 (`113f8051`) are already in `integration/kernel-bg`.
- Unblocked this cycle: **none.** 0 live workers; no QUESTION / APIError 402 / dead-with-work.
  FLOW-1's queued per-row `flow1_measure` jobs are legitimate cargoq children of a finished worker
  (do not reap); stale IDLE slots are landed/held/obsolete residues.
- Registry: `check_registry` **803 good / 0 bad**; `packet_lint` **clean** on CONTACT-1/FLOW-1/
  COVER-1/PERF-0/PANEL-1; `gen_packet --check` "all checked claims hold" (path-WARN only for
  not-yet-created files). **0 flips**: satisfied-needs BLOCKED rows are the parked backlog
  (PANEL-1, BG-CK-SPLINE-CENSUS, DEF-*, RDEF-M4, LP-DIAG-2, TTC-*-VENDOR, G-6) or explicitly
  orchestration/owner-held (COVER-1, PERF-0, RZ-42, REC-2, BC-090, EVID-*).
- Dispatch: `dispatch_ready.py --max-workers=4` -> `slots: 11 (0 running, 7 free); slot-assigned
  packets: 6; dispatched 0; workers now ~0/4`. No warm-build failures; no slot reset.
- Machine: heartbeat exactly 1 (pid 11448), watchdog UP (pid 13916), disk **19.9 GB free (>15)**,
  RAM **4.3/15.7 GB free (>3.0)**, cargoq ping `{"ok":true,"queued":6,"running":true}`; `busy_check`
  NOT quiet (2 cargo.exe, CPU ~29%) - a PERF-0 timing now would be contaminated.

[operator 2026-11-08T07:53Z] (local 02:53 EST) CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Board: 11 slots, **0 live workers**. HEAD `6b98eada`. slot 0 FLOW-1 FINISHED `takeover_partial`
  (do NOT re-dispatch cold; its per-row cargoq `flow1_measure` jobs are actively draining - queue
  `queued` 5->4 and the cargo pair cycled to pids 22196/33192 at 02:52 local; leave them);
  slot 2 CONTACT-1 FINISHED `partial` (Stage 0 pair table missing, not landable); slot 1 RZ-42
  FINISHED `SPEC_GAP` (owner hold); slot 3 TRACE-1 FINISHED (already landed `2347059f`); slot 10
  RELWARN-1 FINISHED (booked DONE at `249bfe2b`). Slots 4/5/6/7/8/9 stale IDLE residues (REC-1
  complete, GM-2B DONE / REC-2 owner-held, V6HOIST-1 inconclusive, RENDER-1 landed, slot-8 pid =
  recycled Defender false positive).
- Landed this cycle: **none.** No FINISHED slot has an unlanded DONE RESULT.
- Unblocked this cycle: **none.** 0 live workers; no QUESTION / APIError 402 / dead-with-work; the
  `flow1_measure` cargo jobs are legitimate cargoq children of a finished worker (not reaped).
- Registry: `check_registry` **803 good / 0 bad**; `packet_lint` **clean** on CONTACT-1/FLOW-1/
  COVER-1/PERF-0/PANEL-1; `gen_packet --check` **"all checked claims hold"** (path-WARN only). **0 flips.**
- Dispatch: `dispatch_ready.py --max-workers=4` (dry-run then real) -> `slots: 11 (0 running, 7 free);
  slot-assigned packets: 6; dispatched 0; workers now ~0/4`. No warm-build failures; no slot reset.
- Machine: heartbeat exactly 1 (pid 11448; 2nd match = this query), watchdog UP (pid 13916), disk
  **19.6 GB free (>15)**, RAM **4.4/15.7 GB free (>3.0)**, cargoq `{"ok":true,"queued":4,"running":true}`;
  `busy_check` **quiet=false** (2 cargo.exe, ~29% CPU) - PERF-0 still contaminated.

[operator 2026-11-08T08:20Z] (local 03:20 EST) CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Board: 11 slots, **0 live workers**. HEAD `6b98eada`. slot 0 FLOW-1 FINISHED `takeover_partial`
  (do NOT re-dispatch cold; its per-row cargoq `flow1_measure` jobs are still draining - queue
  `queued` = 3, cargo pair 5956/25208 started 03:15 local, CPU climbing; leave them); slot 2
  CONTACT-1 FINISHED `partial` (Stage 0 pair table missing, not landable); slot 1 RZ-42 FINISHED
  `SPEC_GAP` (owner hold); slot 3 TRACE-1 FINISHED (already landed `2347059f`); slot 10 RELWARN-1
  FINISHED (booked DONE at `249bfe2b`). Slots 4/5/6/7/8/9 stale IDLE residues (REC-1 complete,
  GM-2B DONE / REC-2 owner-held, V6HOIST-1 inconclusive, RENDER-1 landed, slot-8 pid = recycled
  Defender false positive).
- Landed this cycle: **none.** No FINISHED slot has an unlanded DONE RESULT.
- Unblocked this cycle: **none.** 0 live workers; no QUESTION / APIError 402 / dead-with-work; the
  `flow1_measure` cargo jobs are legitimate cargoq children of a finished worker (not reaped).
- Registry: `check_registry` **803 good / 0 bad**; `packet_lint` **clean** on COVER-1/PERF-0/FLOW-1/
  CONTACT-1/RELWARN-1; `gen_packet --check` **"all checked claims hold"** (path-WARN only). **0 flips**:
  COVER-1 stays held on FLOW-1's positive proofs; PERF-0 stays held for a quiet window; backlog +
  owner holds unchanged.
- Dispatch: `dispatch_ready.py --max-workers=4` -> `slots: 11 (0 running, 7 free); slot-assigned
  packets: 6; dispatched 0; workers now ~0/4`. No warm-build failures; no slot reset.
- Machine: heartbeat exactly 1 (pid 11448; 2nd match = this query), watchdog UP (pid 13916), disk
  **19.5 GB free (>15)**, RAM **4.2/15.7 GB free (>3.0)**, cargoq `{"ok":true,"queued":3,"running":true}`;
  `busy_check` still busy (cargo.exe pair 5956/25208) - PERF-0 contaminated.

[operator 2026-11-08T08:54Z] (local 03:54 EST) CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Board: 11 slots, **0 live workers**. HEAD `6b98eada`. slot 0 FLOW-1 FINISHED `takeover_partial`
  (do NOT re-dispatch cold; **its per-row cargoq `flow1_measure` jobs have now FULLY DRAINED** - loop
  ping `{"ok":true,"queued":0,"running":false}`, no cargo/rustc processes left); slot 2 CONTACT-1
  FINISHED `partial` (Stage 0 pair table missing, not landable); slot 1 RZ-42 FINISHED `SPEC_GAP`
  (owner hold); slot 3 TRACE-1 FINISHED (already landed, `308df5b7` ancestor); slot 10 RELWARN-1
  FINISHED (booked DONE at `249bfe2b`, `ffcb6c5e` ancestor). Slots 4/5/6/7/8/9 stale IDLE residues
  (REC-1 complete, GM-2B DONE / REC-2 owner-held, V6HOIST-1 inconclusive, RENDER-1 landed `f1bdc65d`,
  RZ-44 landed `8bca05b4`, slot-8 pid 33116 = recycled Defender false positive).
- **New this cycle:** FLOW-1's cargoq queue fully drained (was busy every prior cycle). The remaining
  FLOW-1 work (run `loop/geomap/flow1/merge.py`, reconcile to CENSUS-1 denominators, decide
  START-1/FLOW-2/TRACE-1-invariant-3 scopes) is semantic -> orchestrator/human, not operator. FLOW-1's
  claim + `wt/RESULT.json` keep it from being re-dispatched cold.
- Landed this cycle: **none.** No FINISHED slot has an unlanded DONE RESULT.
- Unblocked this cycle: **none.** 0 live workers; no QUESTION / APIError 402 / dead-with-work.
- Registry: `check_registry` **803 good / 0 bad**; `packet_lint` **clean** on COVER-1/PERF-0/FLOW-1/
  CONTACT-1/PANEL-1/RELWARN-1; `gen_packet --check` on COVER-1 + PERF-0 **"all checked claims hold"**
  (path-WARN only; `--check-all` is slow/skipped). **0 flips**: COVER-1 stays held on FLOW-1's positive
  proofs (FLOW-1 not landed); PERF-0 stays held for a quiet window (its needs V6OPT-1 + RELWARN-1 are
  DONE but `busy_check` quiet=false); PANEL-1 + backlog parked and RZ-42/REC-2/BC-090/EVID-* owner-held
  per the 2026-11-06 directive.
- Dispatch: `dispatch_ready.py --max-workers=4` (dry-run then real) -> `slots: 11 (0 running, 7 free);
  slot-assigned packets: 6; dispatched 0; workers now ~0/4`. No warm-build failures; no slot reset.
- Machine: heartbeat exactly 1 (pid 11448; 2nd match = this query), watchdog UP (pid 13916), disk
  **19.3 GB free (>15)**, RAM **4.3/15.7 GB free (>3.0)**, cargoq ping `{"ok":true,"queued":0,
  "running":false}` (IDLE) but `busy_check` **quiet=false** (~19.8% CPU, `build_processes={}`; the load
  is background `MsMpEng`/`dwm`, not builds) - so the PERF-0 quiet-window gate is still unmet.

[operator 2026-11-08T09:27Z] (local 04:27 EST) CYCLE: 0 landings, 0 registry flips, 0 dispatches.

- Board: 11 slots, **0 live workers**. HEAD `6b98eada`. slot 0 FLOW-1 FINISHED `takeover_partial` - **a
  session IS working it now**: `merge.py` ran 04:14 local (merged `cells/faces/cycles/unpaired/provenance/
  summary.json/REPORT.md` written 04:15) and a 2x determinism run started 04:16:35 via cargoq
  (`cargo test --profile quick -p truck123d --test flow1_cells -- --ignored --nocapture
  flow1_determinism_two_rows`, pids 31864/26960) and is still running - do NOT re-dispatch or reset slot 0;
  slot 2 CONTACT-1 FINISHED `partial` (`b1c21bfb` not in HEAD; Stage 0 pair table missing - not landable);
  slot 1 RZ-42 FINISHED `SPEC_GAP` (owner hold, empty write_allow); slot 3 TRACE-1 FINISHED (already
  landed); slot 10 RELWARN-1 FINISHED (booked DONE at `249bfe2b`). Slots 4/5/6/7/8/9 stale IDLE residues
  (REC-1 complete, GM-2B DONE / REC-2 owner-held, V6HOIST-1 inconclusive, RENDER-1 landed, RZ-44 landed;
  slot-8 pid 33116 = recycled `DefenderSessionHelper.exe` false positive).
- **New this cycle:** FLOW-1 adjudication is IN FLIGHT by an interactive session (uncommitted merge
  artifacts in `loop/slots/0/wt/loop/geomap/flow1/`; determinism run live). The operator did not touch it.
- Landed this cycle: **none.** No FINISHED slot has an unlanded DONE RESULT.
- Unblocked this cycle: **none.** 0 live workers; no QUESTION / APIError 402 / dead-with-work. The slot-0
  cargo pair is the in-flight FLOW-1 determinism job (legitimate cargoq child), not a stuck worker.
- Registry: `check_registry` **803 good / 0 bad**; `packet_lint` **clean** on COVER-1/PERF-0/FLOW-1/
  CONTACT-1/PANEL-1; `gen_packet --check` on COVER-1/PERF-0/FLOW-1/CONTACT-1 **"all checked claims hold"**
  (path-WARN only). **0 flips**: COVER-1 held on FLOW-1's proofs; PERF-0 held for a quiet window + named in
  the 2026-11-06 directive; PANEL-1 + backlog parked; RZ-42/REC-2/BC-090/EVID-* owner-held.
- Dispatch: `dispatch_ready.py --max-workers=4` (dry-run then real) -> `slots: 11 (0 running, 7 free);
  slot-assigned packets: 6; dispatched 0; workers now ~0/4`. No warm-build failures; no slot reset.
- Machine: heartbeat exactly 1 (pid 11448; 2nd match = this query), watchdog UP (pid 13916), disk
  **19.3 GB free (>15)**, RAM **4.3/15.7 GB free (>3.0)** (a transient dip to 2.9 was seen at the first
  sweep; recovered), cargoq ping `{"ok":true,"queued":0,"running":true}` (the FLOW-1 determinism job).

### Roadmap: state of each item

| item | state |
|---|---|
| V6OPT-1, RENDER-1, CORR-1, RIMBEAD-1, HEADREST-1, EC-1, G-6, WIT-1, GM-2B | **merged** |
| filter_continue rule in R2-silent-loss | **merged**, 19 sites baselined; a bool computed above the `if` (`float_trace.rs:1293 close_to_existing`) is still missed |
| SEEDFLOAT-1 | worker done (3c657edc) + 2 mechanical amendments; full verify queued behind tier 2 |
| SWEEP-1 tool | **merged**; tier 1 done and committed; tier 2 running; tier 3 (1 h, overnight) not started |
| REC-1 | done on `packet/REC-1` (slot 4), held on purpose: 75 MB of fixtures in git. Merge once, with REC-2 |
| REC-2 | written, READY: re-record all 37 rows with `LOOK_REALIZE=1`, re-probe at 3600 s. Decides recorder work. Run from REC-1's branch after merging integration |
| PERF-0 | written, READY; needs a quiet machine (use `loop/scripts/busy_check.py`). OCC script ready: `loop/scripts/occ_cut_timing.py` |
| R2T-1 | written, not sent |
| V6HOIST-1 | code done (slot 7, 2fec8002), bit-identical; speedup unproven (135-156 s base vs 147 s). Needs idle A/B; low value now V6 is opt-in |
| STAGEPAR-1 (parallel R2/R3) | **to write**, from PERF-0; "PAR-1" name is taken |
| RIMBEAD-2 | **to write**: T3 conflict on leaf 1 face 257, an R2/R3 trace-graph fault. Also: fix the march overshoot past `match_exit_seed`'s 1e-9 gate (`float_trace.rs:1557,:1600`) vs keeping the retrace filter |
| HEADREST-2 | **to write**: `no_arcs` on 3 cells; and does a cap triangle with a spline ring edge other than b->c leave a chord gap? |
| wb_upper_aft packet, track_rod_left packet | **to write**, after reading their refusals |
| FUSE / n>2 | **to write**, after tier 2 |
| SURFDIST-1 | **to write**: finer re-facet first (does -0.31% shrink?), then two-sided distance to OCC |
| DIFFUSER-1, WHEELS-1, DOOR-1 | **to write**; REC-2 may change them |
| Witnesses at the 8 R2-b sites plus `close_to_existing` | **to write** (small kernel packet), then join to sweep rows to rank the 490 linter sites by evidence. Owner approved 11-06 |
| Containment for disconnected operands, recorder packets, R2 cost packet | depend on results above |
| Backlog, parked until rows move | WIT-2/@witness rule, CheckerVerdict, Inversion{uv,residual}, GEO-004, R2 triage, census skips tests, R2-e witness loophole, cross-function R2-a (slit shape), TST-2, 46+ UNDECIDED contracts, REP-3 step 4 labels |

### Owner decisions on record, 11-05/06

- Re-pins approved for HEADREST-1 (crossed 176 -> 177, regular 3832 -> 3831, excluded 176 -> 177,
  capped-leaf witnesses). Evidence: arcs byte-identical, all 4,008 faces keep fragments, areas, labels.
- V6 is opt-in (`LOOK_V6_CHECK=1`). Sweep plan and witness join approved. REC-1 merges once.
- `.vscode/settings.json` has `rust-analyzer.checkOnSave: false` (untracked), my change under "fix
  whatever you can". Tell the owner if it should come back.

### Traps found in these two days

- **Editor fills the disk:** rust-analyzer's `cargo check --workspace --all-targets` ignores the target
  dir setting and rebuilt target/debug; disk hit 0.0 GB mid-verify (os error 112). `target/debug` came back
  after check-on-save was set off, so **ask the owner to reload the window**. Check for it first when disk falls.
- **Machine sleeps on battery after 10 min;** AC sleep is off. It lost most of a night and two naps. Wall-clock
  test timeouts near a sleep may be false.
- Verify runs now use a private TEMP removed at exit (aca1ccc5): no shared-temp pile-up. Each run still
  holds about 8 GB while it runs. `loop/verify_queue.py` runs verifies detached and waits for 15 GB. **Always
  set a waiter on its log:** a 15:13 rejection sat unseen for 2 h.
- `verify_queue.py` logs exit 1 as "REJECTED or harness stop": read the verdict before believing it. `--only`
  gives PARTIAL; a landing on two runs must say so in the ledger.
- **Test filters:** `the_recorded_mono_pair` also matches a known hang, and the queue re-runs after its 40 min
  timeout. Name tests exactly, and search for every pin before re-pinning.
- Test binaries need Python's and LLVM-MinGW's bin on PATH or they fail with no output.
- geomap_rows regenerates tracked `loop/geomap/*` tables: `git checkout` them after a probe.
- Workers' final code often fails V3 on clippy or rustfmt; those are mechanical amendments.
- A merge in a slot with registry conflicts: regenerate with repscan, then `git add loop/registry` and
  `git commit --no-edit`. A path-limited commit fails silently during a merge.
- Read every worker's predicate: RIMBEAD-1's first drop rule never checked the retrace its name claimed.
- REC-1's "recorder gap 29" is legacy-route only. The dump's "R4 passes" note was not reliable: blister_skin refuses R4.

## STANDING DIRECTION

- Graded realization (`docs/CSG_REALIZATION_BUILD_SPEC.md` §16): construction
  proceeds with every decision graded Certified / Snapped / FloatDecided; a
  refusal means construction failed; nothing FloatDecided is ever reported as
  certified.
- Build first, certify as coverage (ORCHESTRATOR, top section; AGENTS.md short
  form). Certification packets are coverage work, at most 1 in 3 dispatches
  while any row does not construct.
- Mono first. Mono's cut renders (2026-11-05), so other rows are unparked as far as the sweep
  measures them. The full monocoque row is still the first goal.

## CURRENT LINE: the G packets (CSG spec §16.3)

**History as of 2026-11-06; the HANDOFF section above supersedes it.**

Budget: mono's cut renders within 4 packets (G-1..G-3 + one amendment). Spent:
2 packets + 2 amendments (G-1; G-2 x3). Landed without a row move: G-4,
G-1, G-2 = 3 of the tripwire's 4. If G-2B does not take the cut past R3,
the tripwire trips: stall review for the owner before any further dispatch.

| id | what | status |
|---|---|---|
| G-0 | probe: truck's tolerance Boolean on the mono leaves | DONE in-session (3787bb5f): the stitcher refuses both operands; no off-the-shelf float fallback, G-2 builds from the realize path's own chains |
| G-1 | grade plumbing; R3 accepts a graded cover; p0's band FloatDecided | DONE (merge 94c1c042; C-26..C-28): Stage 0 = 176 trace-crossed exclusions on the cut; p0 certified=2 float_decided=968; row delta none |
| G-2 | production float cover: exact patch->NURBS, upstream SSI curves, model-space joins, cross-pair chaining, float face arrangement | DONE partial (merge 93de0208; C-29, C-30, H-15; 3 attempts): 2 faces split, 18 restored, 156 excluded on 827 interior dangling ends = SSI fragmentation; row delta none |
| G-2B | march the exact intersection from each dangling end (OCCT walking); the mesh SSI only seeds | DONE partial (merge 39c55e3c; C-31, C-32, H-16): 1021 ends marched, 0 Singular; dangling -> 179; split 67; excluded 91; row delta none |
| G-2C | march across the partner's trim edge onto the neighbour pair (H-16) + arc dedup / leaf-size report | HELD, not merged (branch packet/G-2C @5f11be38): excluded 91->90; 158/191 continuations loop back to their own exit (lassos -> 1085 sliver leaves); split 67->50 unexplained; RE-ARMED TRIPWIRE TRIPPED |
| G-2D | trace from the complete start set (V2 §6, §9.1-9.3): edge-face points, loop-free test, seed-to-seed arcs glued by identity; replaces mesh seeds + proximity joins + repair passes | DONE (merge 8814542f): excluded 0, R3 Fragments 4152, R4 refuses ClassificationParity; ROW MOVED R3 -> R4; root cause: transposed loop_uv on netted faces |
| GM-1 | the cut's geometry map (`loop/geomap/f1_monocoque.json`): every GEOMETRY_PATTERNS field + R4 hand-off attribution (R4-a seed reuse, R4-b adjacency across arcs, R4-c faceted membership, R4-d boundary seeds) | DONE (merge 8ebe9a39; tables loop/geomap/f1__monocoque/): R4 refusal = R4-b (adjacency across arc 1-cells); R4-a latent on all 144 split faces (288 fragments seeded outside themselves); S3 confirmed (arc 1-cells not shared across sides) |
| G-3A | R4 by T3 propagation (one far certified seed per component, flips across trace cells, cycle check); orchestrator-designed from the measured 3847/3853 cause (thin strips beside arcs, seeds 1.3-1.8 from the fan, bulge up to 14.7) | DONE (merge ab421f74): R4 by propagation works; refusal moved to an island (3836/3922) = R3 incidence defect |
| G-3B | R3 identity + incidence contract (checker at the end of nary_split; canonical ids) | DONE 2026-10-31, merge 924e848f: foreign ids 1366->0, unpaired 584->53; mono now refuses at R3 r3_incidence |
| G-3C | boundary-seed conformity (exact chart-side placement; one id per edge-edge corner) | DONE 2026-10-31, merge 8f4657c3: unpaired 53->16, corners=2; exposed 259 silent slit drops (build_dcel two-values-per-crossing) |
| G-3C2 | single-point arrangement in build_dcel (one stored point per crossing, cluster vertices) | DONE 2026-10-31, merge 32f25f54: R3 0/0 (ROW R3 -> R4); slits 259->158; 0 regressions (quick nextest + base comparison; LEDGER) |
| GM-3 | the R4 conflict site: geometry + every enumerated cause (atlas S1-S9, C1-C5) | DONE 2026-11-01, merge 42a798aa: **S7 (outside its table) + C1**. The 158 slits are two complete mirrored transversal arcs; each arc's end 1 is on the uv side but 0.335 from the authored edge (leaf 1 edge 182-183) in model space = an L0 edge/surface disagreement whose L3 image is a free end. Conflict on face 139 via face 140. Point-in-solid fallback: at-risk 22.5% of cut area -> not low-risk. H-21 (to confirm): the end-1 vertex is free because of the 0.335 gap -> G-8-class leaf fix |
| TH-1 | test architecture + hygiene (TH-2 merged): test_internals door replaces 173 #[path] re-inclusions; ladder determinism leg cheaper; diagnostics/census/timing to loop/milestone_tests.md | BLOCKED until GM-3 settles (one code packet at a time) |
| G-3D | faceted STL render once R6 constructs (or R6 fix from its verdict) | after G-3C |
| G-7 | curved result faces: provenance carrier + fragment trim per result face; R7/R8 evaluate carriers (spec §18.2) | booked, after G-3 |
| G-8 | leaf builder (loft.rs) trim order on netted faces + check_leaf T0(b) side gap / corner gap (spec §18.3) | booked |
| REF-1 | OCC reference for the cut alone (lib.mono_tub._tub_solid; door fails 'Null TopoDS_Shape' 2026-10-30) | booked |
| G-3 (SPLIT 2026-10-31: bundled 4 stages, worker churned 3 sessions -> G-3A + G-3B; WIP on wip/G-3) | R4-R6 on real fragments -> the cut solid, P1, render, grade counts | to author after G-2 |
| G-4 | survey of the downstream mono Booleans | DONE (merge 7251adc1; C-24, C-25, D-6, H-13) |
| G-5 | TAN-SNAP (joint_snap_cluster) on the n-ary path | not needed for the cut (min contact angle 80 deg, no coincidence); gated on GM-2 for the downstream bodies (spec §18.4) |
| G-6 | mixed line/spline loft leaves carry exact face nets (13 bodies) | attempt 1 WIP in slot 10 (+67 loft.rs, uncommitted; worker stopped 2026-10-29); verify alone after G-2B dispatch is settled (one code packet at a time) |

## WORKER CONTEXT (2026-10-31)

One packet attempt = one opencode session (deepseek-flash). `slot_status.py`
now prints `ctx=` (the session's prompt size from its last step) and flags
`CTX-HIGH` at 400k. At CTX-HIGH, or on any hang/crash: commit the WIP with a
state-of-play commit message, keep it on `wip/<id>`, add a resume note to the
packet, and dispatch a FRESH session with `--context-diff <base>..wip/<id>`
(a fresh dispatch re-aligns the slot branch to integration, so the worker's
first action is `git cherry-pick <base>..wip/<id>`). Resuming a large session
(`--resume-interrupted`) is the exception, not the default. G-3 so far:
session 1 hung at 314k; session 2 died of host OOM; session 3 at 186k.

## NEXT (in order)

**History as of 2026-11-06. Never act on this list; the HANDOFF section above supersedes it.**

-2. **2026-11-02 — queue now.**
   - **FV-1 DONE**, merge 77d6c3ab, orchestrator-adjudicated with owner
     approval:
     - V5: 2964 tests vs 2961 at base, 0 regressions,
       two_cluster_union fixed;
     - V9 PASS;
     - G4/G6/G7 PASS once diff-scoped (a82d40db);
     - G9: +13 lines on bd_bridge.rs, landed as debt payable by FCT-1
       step 0, which splits the facts walk into bd_bridge/facts.rs; the
       ratchet is never raised.
   - **RUNNING in parallel** (write sets disjoint): GM-4 in slot 9
     (`packet/GM-4`), FCT-1 in slot 7 (`packet/FCT-1`).
   - GM-4 gained an identity-path audit and the M4 R4 contradiction witness
     (parity union-find; edges binned W-RELABEL / W-FALLBACK / W-REBUILD /
     W-SLIT / W-CLEAN), from verified external reviews.
   - REP-1 gained fail-open checks (4b).
   - **REP-2** written and BLOCKED on REP-1: data-flow rules, recovered-
     identity census = the EC-1 metric.
   - Plan of record: `loop/LINT_PLAN.md`.
   - Then: GM-2 (every-row layered dump on GM-4's exporter, on GM-4's merge)
     → REP-1 → REP-2 → hardening (only the sites M4 names) → EC-1 → G-3D
     → G-7.
   - **Booked after GM-2 (decided 2026-11-02):**
     - **Verify V11 geometry diff:** for packets touching the boolean
       scope, re-dump the scoreboard rows at HEAD, compare with the base
       dump, and attach the report to VERDICT. Cached by source key like
       the V5 baselines. Informational first; it gates only packets that
       claim a geometric outcome.
     - **Generated scoreboard** from the latest dumps.
     - **Geometry health panel** (`loop/GEOMETRY_PANEL.md`): classes A–J
       plus the risk-site conjunction alarm; the compact panel goes in git,
       full dumps in an untracked cache (the 43 MB GM-4 dump is not
       committed at merge).
     - **Dev-mode flight recorder:** on a refusal, keep the cheap layers
       (input, contact, split, R4 graph, identity counters); the
       expensive oracles run only on demand.
     - **Never in production `look` runs.**
   - Slot 10 is held by the stray cargoq client pid 35844 (owner kill only).
   - The owner wants work launched without asking (memory
     launch-without-asking); background reaping is off via user settings.
   - Disk: `loop/clean_stale.sh` (allowlisted) also clears kernel-test
     scratch dirs older than 2 h; it freed 15 GB.

-1. **Queue after FV-1 (owner 2026-11-01):** GM-4 (dump + atlas table),
   then **REP-1** (representation registry generated from `@rep`
   annotations, with a lint in both directions; the assembly map checked
   in verify in both directions: a stage call missing from the map, or a
   map symbol missing from the code, rejects), then FCT-1. The map's
   callers were re-pointed (51b1d3fe; islands 9 -> 0).

0. **2026-11-01 (owner: fix the correctness bug first).** FV-1 READY,
   dispatching to slot 10 when the stale G-8 `cargo check` lease clears
   (held on RAM). Repro + bisection in `loop/packets/FV-1.md`: two
   non-singleton union components -> the second sub-fold returns 9 with a
   certified-width bracket in ~50% of processes (total 17 vs 16); survives
   RAYON_NUM_THREADS=1 (hash/address order x cross-sub-fold state, I-ISO).
   The test oracle (16) is right. Also: grouped fuse grades a coarse
   [max,sum] fallback as Certified. Owner question (record only): bd_facts
   bbox/solid_count of a union are the BASE operand's (documented design).
   Theory: `loop/STAGE_CONTRACTS.md` (stage pass theorems vs measured
   geometry; I-SEED is one invariant under four stages; missing
   measurements M1-M7; M1 = sharpened GM-3C over all 132 E2 ends). Mono
   line still waits on the owner's answers to STALL_REVIEW_2026-11-01 (d)1-2.

1. GM-3B DONE (merge 2e9d8996): the trim transposition (P1) is on ALL 158
   crossed faces; 132/316 arc ends disagree with their authored edge by
   > tau_in (52 by > 16 tau_in = transposition images; the slit ends' 0.335
   = sagitta of a straight authored chord vs the curved spline side); the
   slit end's seed id is not in the face's trim-loop ids. -> G-8 (authoring
   now): loop_uv by corner matching at the leaf builder, shared-edge
   incidence against the surface side curve (not the chord), check_leaf
   corner + geometric side gap. Expected: slits 158 -> 0, R4 moves.
   ROOT CAUSE LOCATED (orchestrator, code read): leaf/mod.rs reverses face
   loops in orient_outward and AuthoredK::reverse() without permuting the
   net's loop_uv -> an exact u<->v transpose (corner residual 0). G-8
   authored + linted (loop/packets/G-8.md), BLOCKED until TH-1 lands.
2. TH-1 DONE (merge 6d582380). G-8 DONE (merge 91269f90): the loop-reversal
   transposition is fixed everywhere; slits unchanged (cause = spline-span
   chord, E2). STALL REVIEW 2026-11-01 open (owner): GM-3C mechanism probe,
   GM-2 breadth, the non-deterministic volume bug
   (loop/triage/2026-11-01_nondeterministic_volume.md). verify.py now
   runs every test gate and its baseline under `--profile quick` (done
   2026-11-01; profile is in the baseline cache key). Still to do: a
   per-test cap (nextest) and baseline reuse (the merged tree's results as
   the next packet's baseline); and G4/G6/G7/G9 scan the whole realize
   scope, so they fail on pre-existing files - make them diff-scoped. Until then verify's V5
   cannot finish on truck123d packets: land on a quick nextest run of the
   affected crates + a base comparison of every failing binary (G-3C2's
   LEDGER row is the template).
3. Triage `loop/triage/2026-10-31_base_failures.tsv` (116 tests failing or
   timing out at 7dcbc5bf, unseen because the full suite was never run).
   Includes the G-3B regression on the certified path (the ladder test:
   `G1 R3 p0 refused after grading: foreign_ids count=3884`) - a small
   packet: the TT-6 merge path must emit canonical cell ids. Also the flaky
   proptest `law_inclusion_exclusion_on_volume_intervals` (mismatched
   tolerance between its two asserts).
4. GM-2 after GM-3 (needs GM-3; bins against loop/POSSIBILITY_ATLAS.md).
5. G-3D (R5/R6 + faceted render vs REF-1) once R4 passes; G-7 after.
6. G-6 (BLOCKED): gains a Formal model, then runs alone.

STANDING (2026-10-31, owner): `loop/POSSIBILITY_ATLAS.md` is the binning
scheme for every measurement (predefined bins incl. AMBIG and OUT; the
generator closure; §10b correctness integration; §10c OCCT rules; §10d
AMBIG resolution policy - decisions terminate in code, never in packets).

## OPEN OWNER DECISIONS

- DECIDED 2026-11-01 (owner: "yes"): `class: measurement` packets skip the
  full suite (V5/V8/V9) when `verify.py`'s `measurement_fast_path_ok`
  proves the diff behaviour-neutral: free edits only in
  MEASUREMENT_ONLY_FILES (geomap.rs); elsewhere, additions of whole new
  items only. They still get `cargo check --all-targets` plus their changed
  test files. Anything unclassifiable falls back to the full suite.
  Checked on history: GM-3B YES, G-8 NO, TH-1 NO.

- Carried, not blocking the G line: BO-070 (the door's legacy grouped fuse:
  convert or retire), TT-8 full assembly semantics, the standalone OCC timing
  script, the pyo3 binding translation (deferred behind the CG core).

## PARKED / BOOKED

- **DONE 2026-11-01:** verify's V5/V8 and their baselines run under nextest
  (`loop/nextest-verify.toml`: `-j VERIFY_TEST_THREADS` (default 6), with a
  15 min per-test timeout; the 13 known hangs are excluded by exact name
  and named in the verdict). Baselines are keyed by a hash of the SOURCE
  tree (loop bookkeeping excluded), and every packet's HEAD results are
  saved under its key, so the next packet's baseline is a cache hit. V8
  builds the base only when something fails downstream. Fixed the same
  day: truck123d (a root-level crate) read as "new at base", giving it an
  empty baseline.
- **Booked 2026-11-01 (owner: registry + map only for now).** MET-1
  (metamorphic laws: inclusion-exclusion, operand-order and mirror
  invariance, two-process determinism), ATL-1 (an atlas-cell generator and
  a computed coverage matrix), a hypothesis ledger per theorem, certificate
  re-checking, a generated row scoreboard. Rationale and design:
  conversation of 2026-11-01. Revisit when the registry/map is live, or
  when a failure lands outside what they catch.

- engine_cover: R2-contact on spline sheets (C-21/C-22); under §16 likely the
  float path + Snapped coincidence (G-5). track_rod: R2-contact (C-16).
  hypercar: dump the fixture, re-census.
- Consolidation (CSG spec Wave 5): LOOK_REALIZE default on, atlas/oracle
  deletion (owner decision D3, 2026-10-15), test rewrites, refusal-type
  collapse; then `docs/KERNEL_PARSIMONY_BUILD_SPEC.md`.
- Registry READY rows that are NOT this line: EVID-1..4 (anchor checks fail;
  EVID-4 blocked on EVID-1). Do not dispatch without re-review.

## MACHINERY

- cargoq: `curl 127.0.0.1:8231/ping`; restart with
  `Start-Process python loop/cargoq/server.py` (hidden; logs to
  loop/cargoq/server_console*.log). Shell PATH for cargo work: `loop/cargoq`
  first, then `C:\Program Files\PyManager\runtime`.
- Disk: `python loop/janitor.py ensure --need 25` (reclaims known-safe caches;
  never a live slot's target). Keep >= 25 GB free before a heavy build.
- Dispatch: `python loop/dispatch_ready.py --dry-run`, then without the flag.
  It has no single-packet option: hold a packet by setting its registry
  status BLOCKED with a note. Operator runner: OFF.
- Landing: survey/no-code packets are landed by hand (merge --no-ff, RESULT ->
  loop/results/<ID>.json, LEDGER row with a `row delta:` statement, registry
  DONE, claims via loop/adjudications/<ID>.claims.md + register_claims.py).
  A slot's VERDICT.json can be stale from an older packet - check its
  `packet` field.

## TRAPS (do not relearn; deduplicated)

- **Monocoque hot path (2026-11-05, RIP sampler, quick + line tables, 297
  in-module samples):** V6's membership funnel 31% of samples, exact
  arithmetic 12%, homology 5%, bd_bridge on V6's path 6%, V6 facts 3%, the
  Boolean stages about 5%, std-only 36%. About 63% of the attributable
  samples are V6, which agrees with stage timing (stages about 53 s of a
  195–368 s `realize_tree`). The hottest line is `oracle/membership.rs:276`
  `Patch::unit_weight`, re-scanned for every control point inside
  `solid_bounds`, which `cast_ray_with` calls twice per ray. Fix: hoist
  `unit_weight` per patch, and compute the bounds and scale once. The sampler
  (`loop/scripts/native_rip_sampler.py`) enumerates threads only once at
  start, so later worker threads are not sampled; re-enumerate each round
  before trusting a stage share.

- **Do not quote M3 bin C as a correctness number** (2026-11-05). M3
  (`geomap.rs` fragment labels + `loop/geomap/gm4/m3_label_oracle.py`) bins a
  fragment C when 3-axis ray parity against the OTHER operand disagrees with
  ray parity against OCC's STL of the CUT RESULT. Those are different
  predicates, the sample point lies on the result's boundary, and the
  fallback sample (vertex centroid) sits off curved faces. Bin C then mostly
  says which side of OCC's coarse mesh our surface falls on. CORR-1's bin A
  control has the same distance profile as bin C. Use volume and two-sided
  surface distance against the OCC reference instead.

- **0 tests is not a pass** (2026-11-01): verify launched from a bare shell
  lacked the python dir and the gnullvm `bin` on PATH, so the pyo3 test
  binary died 0xc0000135 at nextest's `--list` step. Base and packet both
  ran 0 tests, and V5 reported "no regressions". Fixed: verify now sets up
  its own DLL path (`ensure_test_dll_path`), and an empty or list-failed
  run is a FAIL and is never cached as a baseline (`nextest_run_failed`).

- **A second cargoq server can deadlock on itself** (2026-11-01): a server
  started from Git bash (`CARGOQ_PORT=8232 CARGOQ_MIN_FREE_GB=1.0`, pid
  30700) resolved `cargo` to `loop/cargoq/cargo.bat` (its PATH filter
  compares abspath, which misses the bash spelling), so each job re-enters
  the client on the same port and waits for itself, renewing slot 10's
  cargoq-wait lease forever. The dispatcher then refuses that slot. Run one
  server only (port 8231), and start it from PowerShell or cmd, not bash.

- **Incremental caches fill the disk (2026-11-01).** The quick profile is
  incremental; a full-suite worker build left 17.9 GB in
  `loop/target-shared/quick/incremental` (one dir per test binary) and
  4.1 GB in `debug/incremental`. Both are pure cache: delete
  `loop/target-shared/*/incremental` whenever no worker is live. verify.py
  already sets CARGO_INCREMENTAL=0. The C: drive is 475 GB at ~99%.
- **Every packet that runs a batch job states a wall-clock budget
  (2026-11-03).** CI-1 had only a context budget. Its worker ran all 52 build
  scripts under OCC serially (~7 h projected) and starved REP-1's verify
  into fake paging-file failures. The packet must say "≤ N minutes of
  compute; sample or cache rather than run every row", and the worker stops
  at that budget.
- **Test-running packets name the profile and the cost of "representative"
  (2026-11-03).** TST-1 (the test-speed packet) ran its changed tests in
  the default unoptimized dev profile, one thread: ttc_harness 594 s, a
  4-file job stalled 45 min, and its "representative" shrink kept
  `hypercar/suspension_rear`, which built for 20+ min in debug. It blew its
  2 h budget by 1.5 h and the owner had it killed. Every packet that runs
  tests says `--profile quick` explicitly, defines "representative" as "the
  CHEAPEST row/case that still exercises the checked behaviour (time each
  candidate once in quick)", and the orchestrator enforces the compute
  budget as a hard stop: at budget it stops the worker, not waits.
- **The cargo queue runs one job at a time; orchestrator ad-hoc jobs
  block workers (2026-11-04).** The TST-1 census (a 40-min job, then six
  more queued) held REP-2 in WAITING_CARGO for 36 min. While a worker is
  live, run long orchestrator measurements only between its jobs or after
  it finishes; the queue's job timeout is 2400 s, so split censuses into
  one function per job.
- **Never delete a slot's target while that slot is being verified
  (2026-11-02).** verify's V2/V3 build into `loop/slots/N/target`; only the
  test baselines use `loop/target-shared`. Deleting slot 7's target mid-V2
  produced a fake BUILD_FAIL ("failed to link or copy ... os error 3").
  `loop/clean_stale.sh` already refuses during a verify; do not go around it.
- **A low-disk worker run produces fake test failures (2026-11-01, TH-1).**
  At ~3 GB free, nextest hit exec failures (0xc0000142 / 0xc000012d /
  0xc0000409) and "error writing to output"; 2 tests failed that pass in a
  clean run. Re-run any surprising failure in a clean environment before
  attributing it.

- **A packet commit that adds RESULT.json at the repo root gets merged
  with it (2026-11-01, GM-3B).** The next dispatch then sees "1 uncommitted
  change" (the slot setup deletes it) and refuses. At landing, `git rm
  RESULT.json` if the merge brought it in; packets now say "do not commit
  RESULT.json".

- **Memory commit, not RAM, kills cold builds (2026-10-31).** Commit limit is
  16 GB RAM + a fixed 8 GB pagefile; desktop apps hold ~13 GB (a game took
  7.85 GB). A cold build at one rustc per core exhausts commit: rustc dies
  0xc0000409 and reports FAKE "invalid metadata for crate core / only
  metadata stub" errors (the toolchain is fine). Set CARGO_BUILD_JOBS=2 in
  every verify/test launcher; check free commit before a heavy build.
- **The janitor deletes whole build trees (2026-10-31).** `janitor ensure`
  reclaimed 23-25 GB by deleting slot and base target dirs, including a
  45-min quick build. Expect a cold rebuild after it runs. A full quick
  truck123d test build needs ~25 GB; a separate base tree for comparisons
  needs its own ~15 GB (sharing a target dir across trees is unsafe - same
  metadata hash, see ONE CODE PACKET AT A TIME).
- **verify V5 cannot finish on a truck123d packet (2026-10-31).** Debug
  profile, 273 test binaries (173 re-include the crate via #[path]), the
  ladder test run 3x: >3 h, over the 3 h native timeout. Use the G-3C2
  landing procedure until TH-1 + the verify.py quick switch land.
- verify.py killed mid-run leaves %TEMP%/look-verify-baseline-* (the
  classifier refuses an rm -rf sweep of %TEMP%; the janitor removes it).

- **ONE CODE PACKET AT A TIME (2026-10-29).** Every slot builds into the one
  shared `loop/target-shared`, and cargo gives a workspace path crate the
  same metadata hash in every worktree: two slots editing the same crate
  overwrite each other's rlib, and a test in one slot can run the OTHER
  slot's code (G-2's 21:13 truck-shapeops rlib had none of G-2's code; G-6
  was building beside it). Dispatch a second code packet only with a
  disjoint crate set, or after per-slot target dirs (~5 GB each).
- `dispatch_ready.py --help` is NOT help: unknown flags are ignored and it
  dispatches for real (2026-10-30: launched G-6 beside G-2B). Use
  `--dry-run` only. Hold a packet you do not want started by setting it
  BLOCKED in PACKETS.jsonl.
- The full `cargo test -p truck123d --lib` takes ~72 min (non-ignored
  real-mono tests). Never put it in a worker's done-when; run it at merge.
- cargoq timeout path used to block forever on `communicate()` after the
  kill missed a grandchild test exe (11 h stall, 2026-10-28). Fixed
  8f12ef65 (taskkill /T + 120 s grace); live from the 2026-10-29 restart.

- Worker wedges: events stale + step_start tail = hung model turn. Judge by
  the PROCESS TREE (cmd -> opencode -> rustc), never slot_status's
  DEAD?/STALLED flag alone. SAVE THE WORKTREE DIFF BEFORE KILLING (auto-reset
  does not archive uncommitted work).
- A slot whose events.jsonl changed < 3 min ago counts as RUNNING to the
  dispatcher (dispatch_ready.py ~770-783); after killing a worker, wait
  3 min or you get a false write-set clash.
- A session that ends right after dispatching leaves an orphaned worker
  (RZ-78, 2026-10-27). Check slot_status at every pickup.
- WMI `cmd /c "set X=Y && ..."` yields "Y " (trailing space). Use a batch
  file for env-sensitive runs.
- Claims register: a bold line inside it terminates the parse. Add entries
  only with loop/register_claims.py (fixed 2026-10-27: it used to overwrite
  as many lines after the register as it inserted). M-certificates:
  M[artifact; command; sha], every token must resolve.
- all-targets RAM ceiling (0xc0000409): scoped checks + the lib suite are the
  accepted substitute. 0xc0000135 on truck123d tests: PyManager runtime on
  PATH.
- Registry/ledger: read utf-8-sig, write utf-8; re-serializing JSONL rewrites
  \u-escaped rows - edit the one line, keep the rest byte-identical.
- The tolerance stitcher (`stitch_solid_spec`) cannot build the real mono
  lofts (G-0); do not route production through it.

## SESSION LOG (most recent first; one short entry per session)

- **2026-11-05/06 (main):** Merged CORR-1 (694ee1dc, M3 not a correctness measure), V6OPT-1 (054eed06; cut
  368 s -> 26 s, quick), RENDER-1 (b3ae9dbf, first render, -0.31% vs OCC), RIMBEAD-1 (cccd98f4, rim bead skin
  R3 -> R4), HEADREST-1 (19 -> 3 refused cells, row stays R3), filter_continue rule (eb2b7909), SWEEP-1 tool
  (ab5be797). Tier 1: 18 construct (the cut twice, as `f1/monocoque` and `f1/ladder/00_cut`; 15 bodies alone; sill_trimmed), 8 refuse, 19 time out at
  120 s (all 17 ladder rungs and 2 engine-cover rows). Written: REC-2, PERF-0, SEEDFLOAT-1. Harness:
  verify_queue.py, busy_check.py, private verify TEMP, lint MEASUREMENT_ROUTE and TIMING_QUIET. Outcome check:
  one row moved a stage; full row not attempted to completion. Next: HANDOFF section.

- **2026-11-04/05 (main, overnight):** REP-2 attempt 1 found the slit
  sites only through a hard-coded function-name anchor list (Review 1);
  the rework removed it and R2-a then could not see the slit (merge
  c135bed3). An orchestrator read of the shipped `dataflow.rs` found R2-a
  mostly name heuristics, a contract check that could never fail, and
  count-only ratchets (memory: read instrument code before merging).
  **REP-3 step 1** (orchestrator-authored, merge e4abe87d, after an external
  review; proposal loop/audits/2026-11-05_linter_and_witness_proposal.md):
  provenance {known, unknown, diff}, difference-shaped proximity only,
  untagged calls -> unknown, scopes and branch joins, site-set ratchet keyed
  by producer pair, contract check that can fail, R2-b on syntax, name
  checks moved to census R2-a-proxy; 13/13 unit tests incl. 10 adversarial;
  R2-a 97 -> 1 on the tree; 46/77 comparisons unresolved (labels are
  name-generated). `.gitattributes` pins loop/registry to LF
  (core.autocrlf had broken every freshness test after a checkout, incl. the
  long-standing registry_json_is_fresh base failure). **EC-0** (unmerged
  experiment, results loop/results/EC-0.json): the seed split is causal; the
  chord is not; a literal identity merge breaks corner seeds (Lemma 4).
  **EC-1 MERGED 8cef5a65**: the monocoque cut constructs. Orchestrator
  amendments to the worker's commit: three mechanical lint fixes and
  **one test whose precondition changed (owner ACCEPTED 2026-11-05):**
  `rep1_map_and_registry::the_mono_cut_trace_is_a_prefix_of_the_map`
  required the cut to refuse; it now asserts the same trace/map property
  for both outcomes (a0053fb1). Harness: run_packet --dry-run reset a
  packet branch (fixed 1cb225ee: dry runs never move branches; a fresh
  dispatch keeps a branch with unmerged commits). Disk: the IDE's
  rust-analyzer rebuilds target/debug (3.2 GB) and trips verify's 15 GB
  floor; loop/target-shared (5.4 GB, idle) deleted. The stray cargoq server on port 8232 (pids 32212/32592/30700, started 11-01; it had resumed running `cargo check` jobs in slot 10) was killed on the owner's instruction 2026-11-05. WIT-1 (runtime
  witnesses) dispatched to slot 7 at 02:35; GM-2B re-sequenced after it.
- **2026-11-03/04 (main):** TST-1 (slow-test diet). The worker ran its
  tests in the dev profile and blew its 2 h budget by 1.5 h; the owner had
  it killed (pids 31476/21388/24784). Orchestrator finished it in quick
  (557358f9, 9eded4b0): 14 slow tests 5,597 s -> 238 s kept in suite;
  realize_oracle 413 -> 1.6 s (cost was realize_path on sphere∪sphere 236 s
  and sphere∩sphere 288 s: a kernel speed finding); data_row 601 -> 150 s;
  surface_residue 118 -> 16 s (its dropped rows added to row_census). Five
  planted regressions, all caught except P4 (law_t1 cannot see a wrong
  mirror axis: every generated solid is axis-symmetric; TST-2). Findings
  for TST-2: door rows run ~4.5x slower inside the test than direct (cause
  unknown); the four realize_laws known hangs finish at 64 cases.
  Harness: packet_lint TEST_PROFILE (tests in write set => `--profile
  quick` named); verify defaults CARGO_BUILD_JOBS=2 (d1a617d1; -j=CPUs
  exhausted commit, os error 1455, with the owner's apps at 13.7 GB of a
  22.8 GB limit); V5 `retires_tests:` (69b54ddb: exact names, stale
  declarations fail). The PC slept 23:59-08:14 mid-verify (AC sleep now
  off). loft_multistation::floor_shaped_stack (wall-bound test) failed at
  1,104 s under contention, 10 s alone: a contention flake, not TST-1.
  Stray deadlocked cargoq server on port 8232 (pids 30700/32592) still
  awaits an owner kill.

- **2026-11-01 (main, later):** reproduced the fold bug outside the test
  harness and bisected it (two non-singleton components, process-random,
  not threads); FV-1 authored; STAGE_CONTRACTS.md written. Janitor
  reclaimed 12.4 GB (slot 10 wt/target). A permission check denied killing
  the orphaned cargoq client (pid 14344), so the dispatch waits for it.

- **2026-10-31 (main):** G-3C2 landed (32f25f54; ROW R3 -> R4) after verify
  could not finish (memory, disk, >3 h debug suite): quick nextest +
  base comparison, 0 regressions; 116 pre-existing base failures found
  (loop/triage/). Stall review written and answered (measure first).
  POSSIBILITY_ATLAS.md (owner principle: predefined bins, generator
  closure, OCCT rules, AMBIG termination policy). GM-3 authored (S1-S9,
  C1-C5, at-risk bound; row-agnostic census for GM-2); TH-1 (TH-2 merged)
  authored from measured test costs.

- **2026-10-27/28 (main):** graded realization adopted (57c1bd01, B-6); the
  build-first directive (bf335817); register-tool bug fixed + lost text
  recovered; G-0 probe (3787bb5f); G-1/G-4/G-6 authored; RZ-78 superseded and
  its orphaned worker stopped (WIP archived); disk 5 -> 34 GB; G-4 landed
  (7251adc1); STATE rewritten (b25fe19f, old file archived verbatim);
  ORCHESTRATOR regrouped into Parts I-III (ba02abb8, superseded text archived).
