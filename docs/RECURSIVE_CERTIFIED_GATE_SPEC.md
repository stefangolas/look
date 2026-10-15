# Recursive Certified Gate — Specification of Record

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Owner-authored 2026-09-23 (base spec + Addendum A, consolidated). Amends nothing;
supersedes no landed certificate format. The implementation packets are
`TOPO-GATE-0-FACE-COMPLETE` (A3′ face outcomes) and `TOPO-GATE-1` (the gate).

## 1. Status and scope

The fix recurses the existing subdivision gate on Unfinished leaves until every leaf is
certified empty (E), certified trace-ready (T), or residual (R). Only R leaves reach the
dovetail, each tagged with the directions that can succeed there.

Correctness holds with no geometric hypothesis. The runtime bound is a theorem
conditional on H1–H5. The >100x figure is a prediction that depends on those hypotheses
holding on the 18 hard pairs.

| Claim | Status | Depends on |
|---|---|---|
| E, T and R verdicts are sound | Proved (Thm 1–3, 5) | A1–A3 only |
| The gate terminates | Proved (Thm 4′) | Depth and node caps |
| R leaves hold certifiable critical seeds | Proved (Thm 6) | Nondegeneracy at the critical point |
| Proposer changes are soundness-neutral | Proved (Lemma 7) | A2 |
| Node count O(ℓ/h_T + m·log(1/h_T)) | Proved (Thm 9′) | H1–H5 |
| Monocoque wall time under 1.6 s | Prediction (§7) | H1–H5 on the hard pairs, downstream cost |

## 2. Setting and notation

A candidate pair is two rational bicubic tensor-Bernstein patches X_A, X_B : [0,1]² → R³
with positive weights. D = [0,1]⁴, x = (u,v,s,t).

F(x) = X_A(u,v) − X_B(s,t) ∈ R³,  Z = {x ∈ D : F(x) = 0},
J(x) = DF(x) ∈ R^{3×4},  M_k(x) = det J(x)_{[·,k̂]},  τ*(x) = ((−1)^k M_k(x))_{k=1..4}.

ψ_a = a·τ*; S_a = (F, ψ_a) : R⁴ → R⁴; ψ_{e_k} = (−1)^k M_k.

**Fact 0 (cofactor tangent).** J τ* = 0 everywhere; τ* ≠ 0 exactly when rank J = 3.
(Proof: Laplace expansion with a repeated row; the entries of τ* are the maximal minors.)

A box L = Π[l_k, r_k], centre c_L, width w(L) = max_k (r_k − l_k); faces f_k^±.
⟦g⟧(L) is the interval enclosure the code computes. A point of Z is regular if some
M_k(x) ≠ 0; near a regular point Z is a C¹ curve with tangent τ*.

## 3. Assumed primitives

- **A1 Enclosure soundness.** ⟦F_j⟧(L) ⊇ F_j(L), ⟦M_k⟧(L) ⊇ M_k(L), outward rounding.
  Source: Bernstein convex-hull bounds (patch_range, control_range) and the interval
  cofactors (characteristic.rs:4620–4647). VERIFIED.
- **A2 Krawczyk soundness.** K(X) ⊆ int X ⇒ exactly one root in X, lying in K(X) ∩ X;
  K(X) ∩ X = ∅ ⇒ no root. Source: krawczyk4/certify_square4 + the 3×3 face variant.
  VERIFIED.
- **A3′ Face outcomes (Addendum A; replaces A3).** For a face f with normal k, the face
  solver returns exactly one of: **Empty** (certified root-free), **Complete(P)** (P
  encloses every root of F on f; each Krawczyk-certified, M_k ≠ 0 there), **Tangential(B)**
  (a face box B where F may vanish and ⟦M_k⟧(B) ∋ 0 — the BoundaryNontransverse class),
  **Capped** (budget exhausted; face_interval_capped). The solver never labels a partial
  list Complete. Implemented by TOPO-GATE-0.
- **A4 Downstream contract.** The consumer accepts a partition into leaves certified
  empty or seed-bearing with certified seeds; the seeds meet every component of Z within
  the leaf.
- **A5 Proposer separation.** Float polish only proposes; acceptance only through A2.
  VERIFIED.

## 4. The algorithm

Leaf tests:
- **E(L)**: some j has 0 ∉ ⟦F_j⟧(L). (On the cleared polynomial G = ω_B P_A − ω_A P_B per
  Lemma 8 — `cleared_residual_interval` exists.)
- **T(L)**: T1 ∧ T2′. **T1**: some i has 0 ∉ ⟦M_i⟧(L). **T2′**: each of the 8 faces has
  outcome Empty or Complete. Output: the seed set P(L), deduplicated; each seed on face
  f_k^± carries an entry/exit label sign(τ*_k)·outward-sign.
- **R(L, K)**: a cap fires (w(L) ≤ h_min, N_max, or a Tangential/Capped face). The tag
  K(L) = {k : 0 ∈ ⟦M_k⟧(L)}.

Loop (Addendum A amended: four-way routing and validated splits):

```
gate(L0, h_min, N_max):
  stack ← [L0]; out ← []; nodes ← 0
  while stack not empty:
    L ← pop(stack); nodes ← nodes + 1
    o ← face outcomes of L            # internal faces cached from split time
    if E(L):                     out += (L, E);      continue
    if T1(L) and every o_f ∈ {Empty, Complete}:
                                 out += (L, T, P);   continue
    if some o_f ∈ {Capped, Tangential}:
                                 out += (L, R, K(L)); continue
    if w(L) ≤ h_min or nodes ≥ N_max:
                                 out += (L, R, K(L)); continue
    push validated_split(L)

validated_split(L):
  k ← longest axis; m ← midpoint along x_k; w ← w(L)
  for c in [m, m + w/8, m − w/8]:
    if face_outcome(L ∩ {x_k = c}) ≠ Tangential: return halves at x_k = c
  return halves at x_k = m            # tangency persists; children emit R
```

Residual handling: an R leaf goes to the existing dovetail with directions reordered
(e_k for k ∈ K first, then the canonical 24). Budgets bind to DIRECTION IDENTITY
(Convention C1, A.6) — reordering changes trial order only. Seed semantics and the
typed refusal are unchanged. A T leaf whose face lists are all empty is recorded as E.

Face reuse: face solves cached by exact face coordinates (extends the landed face memo);
seeds on shared faces deduplicated by enclosure intersection.

Proposer changes (soundness-neutral, Lemma 7): polish hands off to Krawczyk below
1e-10·(1+|x|) instead of 1e-14; the face float arm is skipped on faces whose interval
arm returned Complete; R-leaf starts come from the leaf centre and the float minimiser
of |M_k| rather than the global 8⁴ grid.

Suggested parameters: h_min = 2⁻²⁴, N_max = 2¹⁶ nodes per pair; face budgets unchanged
(depth 40, 4096 nodes, width floor 1e-9).

**Obligation O8 (unclipped residual boxes).** A Tangential R leaf's turning point p lies
on a face of the leaf. `box_around` clips to the cell today, which would put p on ∂X and
make Krawczyk acceptance impossible at every radius. The residual certificate box for
S_{e_k} must be centred at the proposal and allowed to cross leaf faces, clipped only to
the margin-extended pair cell (the same `face_margin` device the face solves use). The
seed is recorded once, in whichever leaf the ledger assigns by enclosure intersection.

## 5. Correctness

- **Theorem 1 (E sound).** E(L) ⇒ Z ∩ L = ∅ (A1).
- **Theorem 2 (T1 structure).** Under T1 with index i, every component of Z ∩ L is an
  arc along which x_i is strictly monotone, with endpoints on ∂L; no closed curve.
  Proof steps 4–5 per Addendum A.4: C = γ(J) with J a compact component of the closed
  set γ⁻¹(L) inside the open interval I; γ(b) is a limit of points outside L, hence
  γ(b) ∈ ∂L.
- **Theorem 3 (T seeds complete).** If T(L) holds, every component of Z ∩ L contains a
  certified seed from P(L), and every seed encloses a point of Z ∩ L.
- **Lemma 3a (partition under four-way outcomes).** Soundness and completeness of the
  amended gate: Theorems 1/3/5 hold with A3′; nothing is lost (every point of Z ∩ L₀ is
  in a T leaf's seed or an R leaf); internal tangencies are avoidable by the validated
  split when turning points are nondegenerate (∇M_k·τ* ≠ 0) and a candidate plane clears
  every critical value of x_k on Z ∩ L by at least the width floor; residual tangencies
  are certifiable (Theorem 6) with k ∈ K(L).
- **Theorem 4′ (termination).** At most N_max + d_max + 1 pops, with splits costing at
  most 3 face solves, where d_max = 4·⌈log_{8/5}(w(L₀)/h_min)⌉ + 4 (a validated split
  leaves each child's extent along x_k at most (5/8)·w; width drops by 5/8 within any 4
  consecutive splits). Aspect ratio: every node satisfies shortest edge ≥ (3/8)·w, so
  node volume ≥ (3/8)³·w⁴.
- **Theorem 5 (sound partition).** Leaves cover L₀, overlap only on faces; Z ∩ L₀ lies
  in T ∪ R leaves; every T component carries a certified seed; with R leaves handled by
  the unchanged dovetail, A4 holds.
- **Theorem 6 (R leaves dovetail-solvable).** p ∈ Z regular with M_k(p) = 0 and
  ∇M_k(p)·τ*(p) ≠ 0 ⇒ p is a regular root of S_{e_k} and Krawczyk certifies it on every
  sufficiently small box (DS_{e_k} nonsingular; midpoint-inverse contraction).
- **Lemma 7.** Proposer/start changes affect only which boxes reach A2 — runtime and
  refusal rate, never soundness.
- **Lemma 8 (cleared denominators).** G = ω_B P_A − ω_A P_B = ω_A ω_B F has F's zeros;
  on Z, DG = ω_A ω_B DF so det(DG)_{[·,k̂]} = (ω_A ω_B)³ M_k with the same sign; E, T1,
  T2 may use G and DG. (`cleared_residual_interval` exists.) The face solver still
  certifies through A2.

## 6. Runtime

Under H1–H5 the gate processes O((κ+1)³ ℓ/h_T + (κ+1)⁴ m·log(h_E/h_T) + (Λ_F/f₀)⁴)
nodes and never calls the dovetail. Cost scales with curve length over a certification
scale, not with search budgets. ∞-norm distances.

Hypotheses (per pair): **H1** regularity margin (μ, ρ: dist(x,Z) ≤ ρ ⇒ max_k |M_k(x)| ≥ μ);
**H2** growth (‖F(x)‖∞ ≥ min(s·dist(x,Z), f₀)); **H3** first-order enclosures
(⟦F_j⟧(B) ⊆ F_j(c_B) ± Λ_F·w(B); ⟦M_k⟧(B) ⊆ M_k(c_B) ± Λ_M·w(B)); **H4** size (m
components, total length ℓ); **H5** face budgets (every issued face solve completes
within B_face nodes).

κ = Λ_F/s, h_E = f₀/Λ_F, h_T = min(h_E, ρ/(κ+1), μ/Λ_M).

**Lemma 9.** Under H1–H3, H5, every box with w(L) < h_T passes E or T (outside the
κ·w-tube E holds by H2+H3; inside, H1 + H3 give T1 and H5 gives T2′).

**Theorem 9′.** Under H1–H5, h_min < h_T and N_max at least the base bound, the gate
emits no R leaf and N ≤ 1 + 2[16 h_E⁻⁴ + 2¹⁴(κ+1)³ ℓ/h_T + 2¹³(κ+1)⁴ m(log₂(h_E/h_T)+1)]
— the base-spec bound with every constant multiplied by at most 21 (band argument for
the 5/8 splits; node volume ≥ (3/8)³ w⁴).

**Theorem 10 (cost).** T_pair ≤ N·c_node + 8·N_T·B_face·c_fnode; the dovetail term is
zero. c_node = 3 F-enclosures + 4 minor enclosures; face caching only lowers this.

Notes: H1/H2 hold by compactness for regular Z (they only name constants); H3 holds for
Bernstein range bounds with Λ from derivative bounds and degree; under H1, H5 can fail
only at an exactly tangential face root; the probe measured σ_min(J) ≈ 56 and minors
1e3–5e5 near contact (3 points only — consistent with H1, not a proof).

## 7. Constants are measured, not estimated

Theorem 9′ explains the shape, not the size. κ, h_E, h_T cannot be computed a priori
(H1–H4 constants depend on the unknown Z). PK-4's census records the smallest width
reached per pair (an empirical h_T) and the node count by verdict, testing the ℓ/h_T
shape directly. **Done-when for the gate packet: the 18 hard pairs rerun with zero R
leaves, plus the soundness checks. The node bound is not a done-when criterion.**
Optional: Λ_F/Λ_M from the landed DerivativeBounds machinery gives a sanity check of
h_E; nothing depends on it.

## 8. Conventions

**C1 (budget binds to direction identity).** The canonical direction i keeps its
4·2^min(i,6) budget wherever it runs in the trial order; the K-prefix reordering changes
trial order only.

## 9. Obligations

| ID | Content | Status |
|---|---|---|
| O2 | T implemented by decide_sct (regularity cone, NLT witness, k=1) | Discharged |
| O3 | Face solver's four outcomes match A3′ (Tangential distinct from Capped) | TOPO-GATE-0 |
| O4 | Cleared polynomial exists; rational-path convergence order unchecked | Partly discharged |
| O8 | Residual certificate boxes cross leaf faces, clipped only to the margin-extended cell | TOPO-GATE-1 |

## 10. Verified against code

Fact 0 ↔ `tau_star_*`; ψ_{e_k} = (−1)^k M_k ↔ the height functional; Lemma 8 ↔
`cleared_residual_interval`. Probe evidence: probe_out/2026-09-23/REPORT.md.

## 11. TOPO-GATE-1 implementation note

The gate device of §4 and obligation O8 are implemented in
`truck123d/src/atlas/characteristic.rs`: `recursive_certified_gate` (the
amended DFS, E/T/R with `GateVerdict`, the validated split over the planes
`m`, `m + w/8`, `m − w/8` with the `shifted_split` root-dodging composed in,
the split-plane face cache, and the K(L) tag for R leaves), the four-way
`GateFaceClass` derived from the A3′ `FaceOutcome`, the T-leaf reclassification
R for multi-arc leaves, and `residual_box_around` (the O8 box centred at the
proposal, crossing leaf faces, clipped only to the `face_margin`-extended pair
cell). The required suite `truck123d/tests/lp_gate1_recursive.rs` drives the
fixtures of done-when 2.

The amended attempt 0002 adds the production wiring and the absorbed Part B
timers. `recursive_gate_partition` is the SCT `Subdivide` seam: the gate's
node-aligned E/T/R leaves map onto the landed `SeedSubdivPartition` (Empty → E,
Trace → T, Residual → U) and `SeedSubdivOutcome` (`Unfinished` on any R leaf),
so the Dovetail(U) domain, the ledger and the typed refusals are byte-identical
downstream; the dovetail is never edited and the canonical direction order is
unchanged (C1). The per-pair gate census (`gate_nodes`, E/T/R counts, face
cache, `gate_max_depth`, `gate_smallest_width_bits` = the empirical `h_T`) and
the per-phase timers (`face_us`, `dovetail_us`, `contraction_us`,
`krawczyk_us`, `newton_us`, `prune_us`, `hull_us`) are recorded: the timers ride
`SeedTimers` (whose `Debug`/`PartialEq` hide wall clock, so every landed
counter-identity suite stays green) and are emitted on the
`phase_timer_diag`/`gate_census` trace heads, with the aggregate split appended
to `trace_projection` before the final `a3_absence_exits` key.

Done-when 3 (the f1/monocoque census rerun through the wired seam) was executed
at this HEAD; see `loop/results/TOPO-GATE-1-ACCEPT.json`. The measured bars:
non-timer counters bit-identical across the two door runs; the 18 hard pairs
close with 6 R leaves remaining (105/108/144/147), so the zero-R-leaf bar is NOT
met; 12 of 18 close in ≤ 3.4 s (several under the 1.6 s prediction) while
89/105/108/119/144/147 remain at 69–126 s. The row itself refuses
`E_UNSUPPORTED_ENVELOPE` downstream of the seed stage, so the census is a
seed-stage measurement, not a constructed-row verdict.
