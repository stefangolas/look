# Proposal for external assessment: exact seam-origin reconciliation for lofted solids

**Status:** open proposal, presented for external judgment.
**Context required:** none beyond this document. A prior related decision
(winding reconciliation) is summarized where it interacts.
**The question:** should the kernel repair mismatched section **seam
origins** and **section edge counts** at loft authoring time — and if so, is
the proposed mechanism exact and certifiable, or does it silently guess?

---

## 1. The problem, abstractly

A **loft** is a solid whose surface interpolates an ordered sequence of
closed curves (**stations**/**sections**). To build one, the kernel must
construct **band faces** connecting station *i*'s boundary to station
*i+1*'s boundary. Bands require the two boundaries to **correspond**:

1. **Orientation** — both boundaries traverse in compatible directions
   (already solved: an exact reversal flag; see §7).
2. **Seam origin** — a closed curve stored in a parameterized form has a
   distinguished start point (the *seam*: where t=0 sits). Two consecutive
   stations whose seams sit at non-corresponding locations produce band
   faces that **spiral** around the solid instead of running along it — a
   twisted, wrong solid that still closes and still passes coarse
   validity checks.
3. **Edge count** — the boundaries are composed of curve runs (e.g. a
   car section = spline + line + spline). Stations with different run
   counts cannot map band-to-band; one boundary must be refined (a run
   split) so the counts match.

The failure mode that motivates this proposal is **silent divergence**: if
the kernel ignores (2)/(3) and builds anyway, or repairs them by an
uncertifiable guess, the result may pass coarse checks while being
geometrically wrong (twisted bands, mismatched band pairing). An honest
refusal is information; a silently twisted solid is a lie.

**The measured instance.** A real corpus program (a production car body)
authored seven-station splined lofts whose section curves carry
non-corresponding seams — the author never chose the seams; they are
artifacts of each curve's construction history. The kernel's current
posture is a typed refusal (`SeamReconciliationRequired`). The question is
whether a better posture exists.

---

## 2. Why the seam exists (representation artifact, not author intent)

Virtually all B-rep kernels represent a curve as a map `c : [a,b] → R³`.
A closed curve is stored as an interval whose endpoints coincide:
**closure is encoded, never primitive**. Therefore every closed curve
carries a seam, and its location is an accident of construction history —
a spline through sampled points starts at its first sample; imported
geometry starts wherever the importer started. The author of a loft
typically never chose any of it.

Kernels built on this representation cannot remove the seam (it is
load-bearing: surface parameter isolines, downstream parameter operations
depend on it). They patch the problem at loft time with a compatibility
heuristic: rotate each section's parameter origin to minimize a twist
functional, and split runs to match counts. The heuristic is
**un-certifiable** — it is a continuous optimization over re-parameterized
curves whose output is a floating-point origin with a tolerance, and
"matching the reference implementation" means matching a heuristic's
output, which cannot be verified the way an exact transformation can.

---

## 3. The proposal: reconcile at the discrete-cycle level, where every operation is exact

The kernel's authored leaf representation does **not** carry parameterized
splines as the banding structure. It carries **discrete vertex rings** — a
polygonal cycle per station (with the underlying curve runs referenced
alongside). A cycle is a quotient of a sequence: it has **no distinguished
start point**. This changes the mathematics of the repair:

**3.1 Seam rotation = cyclic re-indexing (exact).** Rotating a cycle's
start vertex is a change of indexing, not of geometry: the same vertices,
the same edges, the same point set, bitwise. There is no floating-point
operation to drift. This is the same exactness class as the winding
reversal flag (a sign flip on the traversal), which is already landed and
assessed.

**3.2 Edge-count matching = insertion on a run (exact).** A cycle with
fewer runs is refined by inserting a vertex into a run. On a straight run,
the inserted point is collinear and the boundary is unchanged. On a curved
run represented as a spline, the exact mechanism is **knot insertion**
(Boehm's algorithm): adding a knot to a spline re-represents the *same*
curve as one with more control points — a classical exact
re-representation theorem. In both cases the curve's image is unchanged;
only the combinatorics refine.

**3.3 Correspondence = finite deterministic argmin (decidable, not
heuristic).** Given two cycles each with n vertices, the candidate
correspondences are the n cyclic shifts. Define a twist functional —
e.g. `T(k) = Σ_j d(v_j, w_{j+k mod n})` (squared distances between
corresponding vertices across the band). Choosing the shift
`k* = argmin_k T(k)` is a **deterministic computation over a finite
candidate set** — no tolerance, no continuous optimization, no heuristic.
Ties are handled by a pre-registered rule (lowest k wins) and are
themselves a pre-registered refusal condition if the assessment judges
ties geometrically meaningful (two equally-good correspondences means the
sections are symmetric under rotation and the author's intent is genuinely
ambiguous — see §5).

**3.4 Every choice is recorded (identity).** The applied shift, the
insertions, and the twist functional (with its parameters) are recorded in
the leaf's authored identity, exactly as the winding flag is. Two leaves
built from differently-reconciled inputs remain distinguishable;
reconciliation never silently rewrites history.

**3.5 Placement: authoring, not admission.** Reconciliation runs in the
**recipe-to-K authoring step**. Admission remains a pure certifier of the
normalized K: it checks the correspondence the authoring recorded and
refuses if the record is missing or wrong. Mixing transformation into
certification would make the certifier unable to vouch for what it
certifies.

---

## 4. The refusal taxonomy under the proposal

`SeamReconciliationRequired` (the current single bucket) becomes:

| Bucket | Condition | Action |
|---|---|---|
| reconciled + recorded | argmin unique (margin τ over the runner-up), insertions exact | proceed; shift/insertions/functional recorded |
| correspondence ambiguous | argmin tie or margin ≤ τ | typed refusal — the sections are rotation-symmetric relative to each other; author intent is genuinely undecidable |
| refinement impossible | a run cannot be split exactly (e.g. degenerate run of zero length; a spline whose knot insertion is ill-conditioned) | typed refusal |
| winding | (prior decision) reversed flag / non-simple section / undecidable winding — orthogonal buckets, applied **before** seam logic | unchanged |

Pre-registered threshold: τ (the margin distinguishing "unique argmin"
from "ambiguous") is a named constant with written justification, not a
tunable knob.

---

## 5. The honest limits (stated up front)

1. **Min-twist is a semantic assumption.** It assumes the author intended
   untwisted bands. An author who *wants* a twisted loft (deliberate
   spiraling exists in design) is not represented. Mitigation: the
   assumption fires only when seams are un-pronounced; an author
   pre-aligns their sections to declare intent, and the reconciliation
   then applies zero shifts (idempotence — see §6). This mirrors the
   reference implementation's own behavior, which is why compatibility
   holds.
2. **The twist functional is a design choice.** Different functionals can
   pick different shifts for pathological sections. The choice must be
   pre-registered and recorded; changing it later changes authored
   identity and is a breaking change.
3. **Oracle, not assertion.** "The reconciled solid equals the reference's
   solid" is claimed, not assumed. The verification obligation is a
   geometric oracle per advanced row (see §6) — the proposal stands or
   falls with it.

---

## 6. Verification obligations (pre-registered)

| Check | Pass condition |
|---|---|
| Exactness of shift | a shifted cycle and the original produce identical point sets and band topology up to the recorded re-indexing (bitwise on vertices) |
| Exactness of insertion | a refined run's curve image is unchanged (spline: knot insertion identity; segment: collinearity) |
| Determinism | the argmin is a pure function of the two cycles; two runs produce the same shift, bitwise (the program's global determinism gate) |
| Idempotence | reconciliation fires on **zero** previously-passing rows; a second application changes nothing |
| Geometric oracle | every row the reconciliation advances matches the reference implementation on: volume, bounding box, dense sampled membership, and a **twist-sensitive** check — cross-sectional area profile along the loft axis (the profile is the signature of twist; a twisted loft's profile differs) |
| Compatibility spot-check | at least one row that the reference *reconciled differently* than min-twist would is identified and its divergence characterized (the reference is a heuristic; agreement is expected on typical inputs, not all) |
| Taxonomy coverage | every refused input lands in exactly one named bucket; no input silently passes |

---

## 7. Relation to the prior decision (winding)

The winding reconciliation (assessed and landed) repairs **orientation** by
an exact reversal flag. This proposal repairs **correspondence** (seam +
edge count). They are independent repairs on the same band-structure
problem, and the ordering matters: winding is applied first (it is
representation-level), then correspondence (it is relation-level, computed
on the oriented cycles). The prior assessment's own caveat — "a cyclic
shift is exact on polygons, but not on smooth closed curves with a fixed
parameter origin" — is precisely the gap this proposal closes: the origin
stops being fixed once correspondence is computed at the cycle level, and
the parameterized origin is derived afterward (or never needed by the
banding at all).

---

## 8. The alternatives, and why the proposal dominates if its claims hold

- **Copy the reference heuristic.** Uncertifiable by construction; adopts
  a guess into the certified path; the result cannot be vouched for.
  Ruled out by the prior assessment for the winding analog; same logic
  applies.
- **Repair the client sources** (author sections with pre-aligned seams).
  This edits the measuring instrument: the corpus exists to measure
  compatibility with the reference, and post-repair census results stop
  meaning "compatible." Ruled out for the winding analog; same logic
  applies. (It also scales terribly: the artifact is incidentally
  generated by construction history, so every loft in every program
  carries it.)
- **Permanent refusal.** Honest but leaves a real, common input class —
  incidentally-generated seams in every lofted body — permanently outside
  the kernel's reach, for a problem that is exactly repairable at the
  discrete level.
- **This proposal.** Exact operations, deterministic choice, recorded
  identity, pure certifier, oracle-verified outcome. Dominates on
  coverage, compatibility, and honesty **if and only if** the claims in
  §3 hold and the §6 obligations pass.

---

## 9. What the assessor should verify (the load-bearing claims)

1. **The artifact claim** (§2): closed curves in parameterized B-reps
   necessarily carry a construction-history seam; the compatibility
   heuristic in the reference implementation is a continuous optimization
   and therefore un-certifiable. Check against the reference kernel's
   loft documentation and behavior (for OCCT: `BRepOffsetAPI_ThruSections`,
   the `CheckCompatibility` flag — orientation, seam origin minimization,
   and edge-count splitting are the three reconciliations it performs).
2. **The exactness claims** (§3.1–3.2): cyclic re-indexing of a discrete
   cycle is geometry-preserving; knot insertion re-represents a spline
   without moving it. Both are standard results; verify they apply to the
   representation described (polygonal cycle + referenced runs).
3. **The decidability claim** (§3.3): argmin over finitely many cyclic
   shifts is deterministic and tolerance-free. Verify the twist
   functional is well-defined on the representation and that ties are
   detectable (and that detecting them costs nothing asymptotically).
4. **The interaction claim** (§7): winding-first, correspondence-second is
   a well-defined order; no input class exists where winding
   reconciliation changes the correspondence answer.
5. **The taxonomy** (§4): no input can pass unreconciled; no reconciled
   input is unrecorded; the ambiguous bucket is reachable (construct an
   example — two rotationally-symmetric sections — and confirm the
   refusal fires).
6. **The limits** (§5): assess whether the min-twist semantic assumption
   and its idempotent-fire mitigation are acceptable, or whether author
   intent needs a stronger declaration mechanism.

If claims 1–5 hold, the proposal is recommended: it converts a common,
incidentally-generated input class from permanent refusal (or silent
heuristic divergence) into exact, recorded, oracle-verified
reconciliation. If any claim fails, the corresponding mechanism (§3.1–3.3)
falls with it, and the honest posture reverts to the current refusal.
