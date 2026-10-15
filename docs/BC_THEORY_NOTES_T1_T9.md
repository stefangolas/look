# BC T1–T9: corrected theory notes

> **Theory of record (2026-10-14 markdown audit).** Code comments cite this document for its definitions, theorems and proofs, and those stay authoritative where they are cited. Its program framing, packet plan and status lines are historical; the active program is `docs/CSG_REALIZATION_BUILD_SPEC.md`. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Version: 1.0 — 2026-10-09
Audience: theory owner, BC implementation agent, certificate checker author
Purpose: standalone replacement notes for the supplied T1–T9 proposals, retaining their useful constructions and incorporating the corrections developed in this conversation.

## Scope and proof status

The primary source is "BC theory problems T1–T9: proposed solutions", supplied as Pasted text(20261009-155334).txt. These notes also incorporate the existing packet mapping, the narrow-cell feedback, the implementation addendum, and the subsequent correction to the proposed two-tier epistemic architecture.

The live Rust tree, current FS revision, packet registry, exact corpus traces, and I2 measurements have not been inspected. Public API names and backend capabilities below are proposed contracts to map onto existing types. No theorem is marked implemented merely because a result struct or a smoke test exists.

Three statuses are used:
- PROVED-CONDITIONAL: the implication is proved below under explicit hypotheses. Constructing/verifying those hypotheses is implementation work.
- BACKGROUND: a named standard mathematical result is invoked explicitly.
- OPEN-CELL: a required geometry/model/extension capability remains to be implemented and proved for the admitted cell.

These are mathematical prose proofs, not a proof-assistant formalization. Floating-point discovery is permitted; every claimed certificate must have a trusted verification path. A candidate that fails a sufficient test is unknown, not automatically geometrically invalid.

Preserve the existing roadmap: T1/T3 integrate into BC-050, T5 into BC-060, T6 into BC-070, and evidence changes into C1. Audit carrier recognition/lift under the existing owner. T7/T8/T9 remain with their current owners after code inspection. Do not introduce a replacement top-level packet plan.

## Shared definitions and infrastructure

### S1. Exact target and represented objects

For a subset X of R³, write r(X)=closure(interior(X)). Operands are compact regular closed material sets, including empty. Define regularized union, intersection, difference and symmetric difference by applying r to the corresponding point-set expression.

Distinguish:
- x*: one exact admitted operand tuple, possibly a verified backward realization of original inputs x.
- S*=Bool*(x*): the exact semantic target.
- S_D: the material set reconstructed from the arrangement and recorded decisions.
- S_out: the emitted solid, using an explicit decoder if native tolerance-based patches do not themselves define an exactly closed set.
- M: a tessellation of the emitted representation.

Correct arrangement/material evidence proves S_D=S*. Representation evidence compares S_out with S_D. Tessellation evidence compares M with S_out or its boundary. Never collapse these distinct propositions into "exact under recorded decisions."

### S2. Metrics and normalization

Use Euclidean norms unless a certificate declares another norm and a bridge to physical units. Record solid and boundary Hausdorff bounds separately. Set d_H(empty,empty)=0 and d_H(empty,X)=infinity for nonempty compact X.

Parameter-space lengths, world lengths, equation residuals, and predicate margins have distinct units. Every matrix norm/singular-value calculation declares coordinate and equation scaling. A homogeneous residual converted to a world gap cannot be combined with an unconverted homogeneous Jacobian bound.

### S3. Realized roots and windows

Use immutable realized roots and root-based windows:

```
RootKey = (provenance_root, realization_id, geometry_version)
CarrierRef = { root: RootKey, lifted_window, quotient_and_sheet_id }
```

Cut a window from the realized root, never from an earlier approximate window. This prevents extraction ancestry from accumulating approximation; it does not eliminate the current extraction's rounding error.

Interpret finite stored coefficients explicitly, commonly as exact dyadic values. Audit whether a stored rational fit is the intended construction surface or approximates a procedural ideal. Exactness of stored coefficients does not prove identity to an earlier ideal sweep.

### S4. Certified root cache

Cache Bézier extraction/restriction, homogeneous coefficient intervals, image hulls, denominator bounds, derivative blocks, chart transitions and their evidence. Keep Bézier cells internal rather than automatically creating visible B-rep edges.

For a rational surface S=P/W, certify W nonzero on the domain. Positive weights are a convenient sufficient case, not the only possibility. Euclidean derivatives can be enclosed recursively from W·S=P:

```
D^α S = (D^α P − Σ_{0<β≤α} binom(α,β) (D^β W)(D^(α−β) S)) / W.
```

Parameter normalization factors enter all derivatives. Order-four bounds are valid on a C⁴ chart; crossing a lower-continuity knot line requires subdivision and supported transition evidence.

**Lemma S4.1 — restricted Bernstein hull [PROVED-CONDITIONAL].** If interval extraction encloses every exact coefficient of the restricted polynomial, the coefficient interval hull encloses the polynomial range on that block.

*Proof.* The normalized tensor Bernstein basis is nonnegative and sums to one. Polynomial values are convex combinations of exact coefficients, each enclosed by its interval. ∎

Cache keys bind geometry, domain, precision/enclosure method and arithmetic assumptions. Local evaluation work depends on local degree/coefficient count, derivative order and precision, not total operand face count.

### S5. Evidence identity and reuse

```
DecisionKey = (realized_root_keys, semantic_locus_id, decision_kind,
               required_trim/domain_versions, chart/sheet_data, policy_family)
```

Reuse verified evidence only while its dependencies remain valid. A root-only carrier fact can survive a trim edit; trim-filtered intersections, membership and region identities usually cannot. Derive dependent facts instead of independently redeciding them where the implication is proved.

Reject an unconditional "first value wins" ledger. It can hide stale or conflicting decisions. A snap creates a new realized geometry identity or a checked transfer, and invalidates affected descendants.

### S6. Complete arrangement and partial execution

A complete material arrangement accounts for every relevant pair domain, branch, overlap, singular event, quotient incidence and material region. Verified local roots do not prove component completeness. Boundary-only seed discovery can miss interior loops.

Maintain a hierarchy/coverage frontier whose owned regions cover the interaction domains. Terminal regions are certified excluded or have a complete supported solution model; all remaining regions are pending. Splitting replaces a region by a verified covering partition. A certificate for a traced tube retires a whole region only if it describes all solutions there.

**Theorem S6.1 — finite coverage composition [PROVED-CONDITIONAL].** A verified partition tree with complete terminal descriptions and no pending leaves accounts for every solution in its root domain.

*Proof.* Induction through covering partitions shows that every root point lies in at least one leaf. That leaf's complete exclusion/model accounts for every solution there. Verified overlap equivalences and boundary ownership identify duplicate descriptions. ∎

For the operation, combine pair completeness with certified trim filtering, face arrangement, sector labels and quotient incidences. Unsupported geometry may remain a located outcome. Full certified delivery requires complete evidence; preview delivery can have explicitly weaker claims.

### S7. Reconstruction from correct material cells

Assume a finite embedded cell decomposition of a bounding universe, compatible with all operand boundaries, with dense open three-cells and complete closures/incidences. Label each open three-cell by its exact operand-membership vector. Select cells where the operation's truth function is one.

**Theorem S7.1 — material selection [PROVED-CONDITIONAL].** The closure of the selected open three-cells is the regularized Boolean result.

*Proof. On each open three-cell membership is constant. Selected cells lie in the interior of the point-set Boolean expression. Conversely every interior point is approached by three-cell points in a sufficiently small neighborhood; those points are selected. Taking closures gives equality to closure(interior(expression)). ∎*

This abstract certificate can be implemented through complete surface arrangements and side/sector adjacency; it does not require building a full volumetric mesh.

## T1 — Joint trim curves and representation fidelity

### T1.1 Decision

Adopt dual pcurves with one shared parameter. Store a piecewise cubic joint approximant

```
x̂(σ)=(u(σ),v(σ),s(σ),t(σ)), σ∈[0,1].
```

Its projections γ_a and γ_b are the source-face pcurves. Where supported, define c(σ)=S_master(γ_master(σ)), choosing the master deterministically. This removes reprojection of parameters already produced by SSI. It does not remove intersection solving against foreign faces or all later search_parameter calls.

The composite spatial curve is not generally cubic. Audit whether the native curve representation supports exact surface composition. A fitted 3D curve requires an additional certified error term.

### T1.2 Hermite phase and uncertainty

A unit null vector of [DS_a | −DS_b] gives a tangent direction, not the Hermite derivative. Hermite data require dx/dσ, with orientation, speed and span scaling.

For endpoints x0,x1 and normalized derivatives d0,d1, cubic Bézier controls are b0=x0, b1=x0+d0/3, b2=x1−d1/3, b3=x1.

Certified root boxes enclose exact endpoints; stored float centers are not exact roots. Enclose node and tangent uncertainty or directly certify the chosen approximant's residual. Shared event updates invalidate incident spans and dependent continuity/order evidence; unrelated spans remain reusable.

### T1.3 Whole-span residual

Let F be C⁴ on one admitted chart, g=F∘x̂, and let
a=3 max_i ||Δb_i||, b=6 max_i ||Δ²b_i||, c=6||Δ³b0||.
These enclose sup||x̂'||, sup||x̂''||, sup||x̂'''||. With certified operator bounds K_j on D^jF, j=2,3,4, define

```
M4 = K4 a⁴ + 6 K3 a² b + 3 K2 b² + 4 K2 a c.
```

**Theorem T1-A — Hermite residual bound [PROVED-CONDITIONAL; classical scalar Hermite remainder is BACKGROUND].**

sup_σ ||F(x̂(σ))|| ≤ ρ, where
ρ = max(||g(0)||, ||g(1)||) + (4/27)(||g′(0)|| + ||g′(1)||) + M4/384.

All terms are outward upper bounds in the same equation scaling.

*Proof.* The chain rule gives g⁗ = D⁴F[x′,x′,x′,x′] + 6 D³F[x′,x′,x″] + 3 D²F[x″,x″] + 4 D²F[x′,x‴]. The fourth derivative of the cubic x̂ is zero, so its norm is bounded by M4. The cubic Hermite interpolant to g's endpoint values/derivatives has endpoint-value basis functions nonnegative and summing to one; its two derivative basis functions have absolute maxima 4/27. The classical scalar remainder is bounded by M4/384 on [0,1]. Apply the scalar statement to every unit linear functional on the vector residual to obtain the same norm bound. ∎

On an unnormalized interval include its length factors. Fourth-order convergence additionally requires adequate endpoint/derivative accuracy and bounded chart derivatives. Fixed numerical errors can cause a residual floor. A universal 16-fold residual improvement per bisection is not claimed.

An independently certified Bernstein composition range can replace the Hermite remainder route if it is cheaper or easier to verify.

### T1.4 Corrected REP-CRV-001 local tube certificate

Normalize parameter/equation coordinates explicitly. Let t̂ be a fixed phase direction, with a certified positive derivative of t̂·x̂(σ) on the span. For every σ define

```
H_σ(x) = (F(x), t̂·(x − x̂(σ))).
```

Choose invertible preconditioners C_σ with checked bounds uniform in σ. On every radius-r ball about x̂(σ), require:

- the ball is inside the admitted chart/domain;
- ||C_σ H_σ(x̂(σ))|| ≤ β;
- ||I − C_σ DH_σ(x̂(σ))|| ≤ q0;
- ||C_σ(DH_σ(x) − DH_σ(y))|| ≤ ℓ ||x−y||;
- β + q0 r + (ℓ/2) r² ≤ r;
- q0 + ℓ r < 1.

**Theorem T1-B — uniform phase root [PROVED-CONDITIONAL].** Every phase slice has exactly one root in its certified ball. These roots form a continuous regular branch over the span's phase interval, with parameter displacement at most r from the approximant.

*Proof.* For fixed σ, T(x)=x−C_σ H_σ(x) has center displacement at most β. Taylor's integral remainder bounds its displacement from the center by β+q0 r+(ℓ/2) r², so it maps the ball into itself. Its derivative norm is at most q0+ℓ r < 1, hence it is a contraction. Banach's theorem gives a unique root. The same derivative bound implies nonsingularity of DH at the root. Continuous dependence locally follows by the implicit-function theorem; uniqueness in the certified balls identifies the local continuations. Strict phase monotonicity prevents repeating a phase. ∎

With exact center inverses, q0=0, β ≤ ρ/s and ℓ ≤ K/s, a sufficient special case is

```
r = 2ρ/s,   2 K ρ / s² < 1,
```

where s bounds inverse conditioning and K bounds the derivative Lipschitz constant in the declared scaling. Handle ρ=0 by exact residual plus a positive-radius uniqueness test or a direct exact-branch certificate.

The ball/domain checks are mandatory. A larger uniqueness radius needs its own proof. The original blanket closed-radius uniqueness claim at s/K2 is not used.

Limits: this is local branch correspondence. It does not prove absence of other branches outside its certified neighborhoods, complete loops, or ambient isotopy of an assembled solid. Those remain coverage/event/T1 extension obligations.

### T1.5 Homogeneous versus world gap

For rational surfaces,

```
F_hom = W_b P_a − W_a P_b = (W_a W_b)(S_a − S_b).
```

A certified positive lower bound wmin on |W_a W_b| yields

```
gap_world ≤ sup||F_hom|| / wmin.
```

*Proof.* Divide the exact identity and take norms. ∎

Keep F_hom residual/derivative/conditioning certificates together. Dividing only its residual before combining it with the homogeneous Jacobian changes the certificate system and is invalid without a proved bridge.

For a parameter correction r, a certified Lipschitz/Jacobian bound Λ for the spatial image gives displacement ≤ Λ r, including any parameter normalization. This is separate from same-parameter carrier gap.

### T1.6 Same-parameter and one sheet

With c = S_master ∘ γ_master, master same-parameter equality is definitional. The other face residual is the Euclidean gap ||S_other ∘ γ_other − c||. This proves a residual bound, not exact closure of two separated patches.

**Theorem T1-C — sufficient injective chart [PROVED-CONDITIONAL].** Let S be C¹ on a convex rectangle Q. Enclose actual Euclidean derivatives S_u, S_v in convex cones with strictly positive axial projection lower bounds. Suppose every nonzero vector in one cone is linearly independent of every nonzero vector in the other. Then S is immersive and injective on Q.

*Proof.* Pointwise independence proves rank two. For p≠q, integrate derivatives along their joining segment: S(q)−S(p) = Δu ā + Δv b̄. The averages remain in their convex cones and retain positive axial projections. They are nonzero and independent, so the displayed combination cannot vanish unless Δu=Δv=0. ∎

Angular separation is a convenient sufficient implementation. A cone containing zero is not enough. For rational surfaces use Euclidean derivative enclosures, not raw homogeneous control differences.

### T1.7 Arrangement and global representation

Certify exact branch ↔ Hermite pcurve ↔ splitter polyline ↔ emitted edge as separate correspondences. Sharing nodes alone does not preserve crossings, holes or regions.

Nonincident arcs can use disjoint projected collars/hulls with correctly converted parameter radii. Adjacent positive-radius tubes normally overlap near a common endpoint; reserve certified vertex neighborhoods and validate local cyclic ordering there. Verify chart-to-chart continuation and event compatibility.

A compatible parameter-domain deformation may be built locally as

```
h_t(a,b) = (a, b + t χ(b − g(a)) u(a))
```

for exact graph b=g(a), emitted graph b=g(a)+u(a), boundary-fixed cutoff χ and ||u||∞ Lip(χ) < 1. Fiber monotonicity makes this a local parameter isotopy. Full-domain spatial displacement follows from a carrier Jacobian bound.

**OPEN-CELL:** extending compatible face/edge/vertex deformations to a global ambient or decoded-solid correspondence for the supported sharp B-rep cell. Independent face isotopies, small tubes and matching Euler counts do not discharge it.

If a verified exact implicit-trim backend represents S_D identically, representation can use identity. Otherwise choose one actual approximate-output backend and implement its extension/decoder certificate. Boundary proximity alone does not imply whole-face P3.

### T1.8 Windowing, contract and runtime

Extract/windows from the immutable realized root. Retain exact knot/lift coordinates or a verified reparameterization. Certify extraction rounding by interval/exact coefficient propagation; do not use a universal ulp count or fixed insertion count.

WindowExact means semantic identity of the root restriction or exact extraction. Stored approximate windows need an error/decoder certificate. An iso-parameter boundary collection is a pure window only when its region is the corresponding parameter rectangle or admitted quotient window; arbitrary collections of iso-lines need not define one rectangle.

Suggested certificate fields: root/chart identities, equation/parameter scales, node/event references, gap_world, local root radius, contraction evidence, image derivative bound, one-sheet evidence, splitter correspondence and extension references.

Runtime benefit: source pcurve reprojection removed; extraction/derivative bounds reused; spans refined locally. Measure storage/sample reduction. The suggested 50× improvement and 12-span quarter-circle example are not general performance guarantees.

## T2 — Periodicity, lifted regions and seam construction

### T2.1 Decision and admitted topology

Classify connected regions on the quotient surface, not isolated loop samples. Use cylinder/torus templates only after proving: correct quotient carrier, embedded chart/sheet interpretation, connected regular region, and disjoint simple boundary curves. Singular boundary graphs and unresolved contacts require the general quotient arrangement or a located unsupported cell.

BACKGROUND: Jordan separation for simple planar curves and the classification of simple curves on the cylinder/torus. A simple cylinder loop has winding 0 or ±1; an essential simple torus loop has primitive class (p,q). These facts do not certify simplicity of supplied traces.

For an admitted cylinder region, embedding the cylinder as an annulus shows that a connected region has zero or two essential boundary components, counting inherited carrier boundaries. If it surrounds the annulus hole, that hole lies inside one hole boundary and the outer boundary also surrounds it; otherwise none do.

On a torus, disjoint essential simple boundaries are parallel. Connected regions with essential boundaries are bands with possible contractible holes; with only contractible boundaries the region is disk-contained or a torus with disks removed. These templates do not cover singular/nonmanifold arrangements without extra evidence.

### T2.2 Representation table

| Region class | Representation choice | Additional evidence |
|---|---|---|
| Contractible region fitting an admitted lifted window | Open root window | Embedded lift, full-span bounds, valid window after knot rounding |
| Long contractible lift | Split into manageable open pieces | Certified cuts and paired ordinary edges |
| Cylinder/axis-aligned torus band | Preserve its periodic direction | Full seam intersection/interval arrangement |
| Oblique primitive torus band | Open-chart subdivision or supported transformed quotient | Certified cuts and transitions |
| Punctured torus | Preserve both generators or a checked cut polygon | Quotient cycles and all seam intervals |

The quotient DCEL determines actual wires and seam edges. Holes can break a seam into several material intervals. "One seam edge per band" is not universal. Do not hardcode wire counts from the class name.

### T2.3 Signed crossing and lifting

**Lemma T2-A — winding from certified seam crossings [PROVED-CONDITIONAL].** For a closed continuous lift of a loop with isolated transverse crossings of a selected seam, the signed crossing total equals its net period winding; tangential touches contribute zero algebraic crossing.

*Proof.* Each signed crossing changes the fundamental-domain chart index by ±1. Sum these changes around the loop; the sum is the net endpoint period shift. A touch returning to the same side has zero net chart change. ∎

Use crossing signs. Raw counts require their simplicity/transversality hypotheses before inferring a class. Preserve the tracer's lifted chart transitions whenever possible.

Nearest-period sample unwrapping is valid only with a certified branch-lift/step condition excluding aliasing throughout each intervening span. Endpoint differences or boxes alone can miss a seam excursion. Isolate full-span seam intersections or use a supported monotone subdivision.

### T2.4 Seam selection algorithm

1. Propose a seam from node-coordinate gaps or convenient root knots.
2. Verify against full spans, critical events and uncertainty collars.
3. Certify crossing locations, order and quotient ownership.
4. Construct every seam interval inside the material region.
5. Pair each seam edge's two coedges with the same spatial curve and exact period shifts.
6. If unsupported seam tangency or complicated holes remain, choose another seam, subdivide the region, or return located unresolved.

No theorem promises that node-gap selection avoids all tangencies or that two seam lines always suffice. Outward window rounding can change usable extent; check it after rounding.

### T2.5 Acceptance and runtime

Check full coedge pairing, quotient wire closure, edge/vertex links, embedding, nesting and material side. Euler counts are necessary consistency checks, not sufficient validity proofs. Evaluate counts from the actual graph, including holes and multiple seam intervals.

Runtime benefit: most contractible fragments use open windows, eliminating inherited seam bookkeeping. Root caches/window reuse remain available. Essential/singular configurations still receive the topology they require.

Mandatory fixtures: seam-straddling disk, essential band, band with several seam-splitting holes, long lifted disk/strip, oblique torus band, punctured torus, undersampled lift, excursion between nodes, and tangent seam candidates.

## T3 — Direct parametric contact events and complete branch covers

### T3.1 Decision and proposed payload

Add a ParamTrace locus arm or compatible adapter; preserve existing arms and frozen contracts where possible:

```
ParamTrace {
  realization_id, pair_key, branch_id,
  joint_nodes,                 // each node contains aligned (u,v,s,t)
  lifted_chart_transitions,
  node_enclosures,
  derivative_phase_and_error_data,
  spans_or_span_references,
  endpoint_event_ids,
  closure_evidence,
  coverage_references,
  unresolved_obligations
}
```

The source-face pcurve arrays can be projections of joint_nodes. Index alignment eliminates two unnecessary parameter-recovery solves per known node. It does not prove that stored node coordinates solve the exact intersection equation; node/span certificates do that.

BranchCover remains completeness evidence. An empty unresolved list means completeness only when its claimed cover is itself verified, including domain boundaries and quotient identifications.

### T3.2 Regular graph chart construction

For F(a,z)=0, where one of four parameters is continuation coordinate a and z are the other three, choose product region I×Z and nonsingular C. Certify uniformly:

```
z0 − C F(I, z0) + (I − C[D_z F])(Z − z0) ⊆ Z,
sup ||I − C D_z F|| < 1.
```

All domains/denominators must be valid.

**Theorem T3-A — complete regular graph on a box [PROVED-CONDITIONAL].** For every a∈I exactly one z∈Z solves F(a,z)=0; the solutions form a continuous regular graph. Hence all solutions in I×Z are described by that chart.

*Proof.* The interval inclusion proves that every fixed-a map z ↦ z−C F(a,z) sends Z into itself. The derivative bound proves contraction. Its unique fixed point is a root because C is nonsingular. Uniformity and the implicit-function theorem give continuous regular dependence. Any other root would be another fixed point. ∎

This supplies a concrete complete local model for the coverage tree. Coordinate projection folds can switch pivots while DF remains rank three. Geometric rank deficiency needs a singular model or a located outcome.

For chart restriction, uniqueness inherits by inclusion; existence in a narrower z-domain requires a containment proof. Parent uniqueness does not give one owner among closed children sharing a split plane.

### T3.3 Endpoints and quotient ownership

An endpoint belongs to a unique relative-interior stratum of each operand only under the verified stratification. Use its pair as geometric ownership; keep canonical representatives for storage separately.

If StratumRef has no vertex arm, a side table must retain actual vertex identity. An incident edge-end surrogate must not merge distinct vertices or omit incident sheets.

Edge×face can use a square solve when the exact edge parameterization is available. A general three-parametric-surface contact is not automatically a world-space 3×3 system. Use a certified branch plus the third face, a supported larger parameter system, or valid implicit encodings.

Endpoint parameters shared across all incident faces require verified correspondence. Overwriting trace endpoints with common values invalidates and recertifies incident spans. Bitwise identity is a storage benefit after geometric equivalence is established.

Exact EE/vertex/coincident events may be certified in supported cells. Grade by evidence, not whether a configuration is generic. Unsupported tangencies/overlaps are not forced into a snap grade.

### T3.4 Ordering, duplicate branches and determinism

Certify ordering from parameter intervals, supported singular models and quotient structure. Proximity is not branch equivalence. Two regular charts merge only through a verified common root/continuation/uniqueness argument or a bridge certificate.

Use fixed refinement priorities, stable pair IDs, immutable caches and deterministic merge/finalization. Parallel pair construction is permitted. Lexicographically sorting sampled loop nodes is not seed-independent geometric canonicalization. Minimum-u seeding is an additional critical-point solver, not a free normalization step.

The polyline splitter adapter must preserve the T1 correspondence and topology checks. Audit all consumers before claiming that only one match arm changes.

### T3.5 Runtime and proof boundary

Retire covered regions, reuse exclusion/continuation certificates, and search remaining domains for interior loops. Do not rediscover a branch at each logical leaf. Keep logical regions, evaluation blocks and branch charts as distinct identities.

**OPEN-CELL:** full spline component discovery and supported singular/overlap coverage beyond the implemented regular charts. A complete N1 operation may ship when all its regions lie in supported charts/exclusions; general spline coverage is not a prerequisite for that narrow success.

## T4 — Certified ray seeds and contact-based propagation

### T4.1 Decision

Use two exact planes defining a candidate line and a 2×2 homogeneous polynomial root system. Use contact-seeded propagation where the actual certified graph permits it. Ray queries are for remaining unseeded graph components, not every fragment.

### T4.2 Homogeneous line equations

Let the line satisfy n1·x=c1, n2·x=c2, with independent normals. For homogeneous surface (P,W), define

```
f_k(u,v) = n_k · P(u,v) − c_k W(u,v).
```

**Theorem T4-A — line equivalence [PROVED-CONDITIONAL].** On a domain with W≠0, f1=f2=0 iff S=P/W lies on the line.

*Proof.* Divide each exact equation by W. Independence makes the common plane intersection the intended line. ∎

Use certified coefficient construction. Simple integer normals reduce arithmetic; they do not remove uncertainty in input coefficients/extraction. At a root, certify forward-ray parameter t and separate t<0, t>0 and origin-on-surface/unknown cases.

### T4.3 Local root checker

Let f:Z→R² be C¹ on a valid convex box, C nonsingular, and [J] enclose its derivative. A sufficient check is

```
z0 − C f(z0) + (I − C[J])(Z − z0) ⊆ Z,
sup_{J∈[J]} ||I − C J|| < 1.
```

**Theorem T4-B — unique crossing candidate [PROVED-CONDITIONAL].** These checks establish exactly one zero in Z.

*Proof.* They establish a contraction self-map z ↦ z−C f(z); Banach gives a unique fixed point, which is a zero because C is nonsingular. ∎

A sharper Krawczyk theorem can replace this sufficient checker with its exact hypotheses documented. A midpoint inverse alone is not a proof.

### T4.4 Whole-ray algorithm

1. Traverse the certified root-cell image hierarchy; prune cells disjoint from the line/ray enclosure.
2. Use cached Bernstein coefficient hulls for f1, f2 and optional f1±f2 sign exclusions.
3. Try a bounded unique-root inclusion/refinement.
4. Certify the root's ray direction, trim membership and quotient ownership.
5. Split unresolved regions using cached de Casteljau restrictions.
6. Account for every region and boundary root; reject this ray if any potentially contributing crossing remains unresolved.
7. Apply the exact material crossing/winding rule for the admitted oriented shell.

Shared cell/subbox roots need canonical ownership and a common uniqueness/equivalence certificate. Inflating a box by 10% is a candidate tactic, not a root-ownership theorem. An inflated box may leave the chart, include multiple roots, or solve an extension outside the face. Check all such domains and root filtering.

Trim membership uses certified arrangement correspondence and full-span pcurve bounds. A near-trim root prompts refinement, another ray, or an event model. An unverified winding test on approximate loops does not certify exact membership.

Bounded depth/direction attempts guarantee a typed return. They do not guarantee that every transversal input succeeds within the cap. Failed inclusion does not prove tangency. Store the actual missing obligation separately from a heuristic diagnosis.

### T4.5 Contact-side seed

For outward normals n_a, n_b and regular contact direction T = n_a × n_b,

```
(n_a × T) · n_b = −||n_a × n_b||² < 0.
```

*Proof.* Expand the vector triple product: n_a × (n_a × n_b) = n_a (n_a·n_b) − n_b ||n_a||²; take its dot product with n_b. ∎

Thus this tangent direction on face a points locally inward relative to face b. Certify a finite offset neighborhood, its clearance, face-chart validity, and material-side convention before using it as a seed. A derivative sign at one point does not classify an arbitrary proposed offset.

### T4.6 Propagation theorem

Let a complete certified adjacency graph have true transition bits p_e and one verified seed in each connected component.

**Theorem T4-C — seeded correctness [PROVED-CONDITIONAL].** Spanning-forest propagation yields the correct labels; non-tree edges and extra seeds must agree.

*Proof.* Along each tree, induct from its correct seed using the verified transition relation. This reaches all vertices in that component. Every non-tree edge is then a checked consequence of the correct labels. ∎

Cycle consistency without seeds does not prove membership: complementing every label in a graph component preserves all XOR relations. A shell with one contact is not necessarily one connected component of the graph actually used. Seed by certified graph components unless a stronger connectivity theorem is supplied.

Tangencies/overlaps need sector transitions from their supported models. Do not flip every trace or treat every tangent arc as harmless without that evidence.

### T4.7 Field route and runtime

For spline×analytic interactions, pull back an implemented analytic implicit equation to the spline parameter domain, with certified homogeneous polynomialization. This can avoid iterative closest-point evaluations. Do not require general spline implicitization.

For spline×spline, retain the parametric tracer/chart route. A closest-point tube field needs its own domain, reach/regularity and projection certificates; it is not a free globally regular field of a trimmed face.

Count ray attempts, visited hierarchy nodes, coefficient restrictions, inclusion tests, root-equivalence work and seeds versus propagated regions. No unconditional O(log N + k) BVH ray bound is claimed under arbitrary overlapping bounds. The predicted zero ray count for the boss corpus is a measured hypothesis.

If all seed routes fail, float winding can propose a preview decision. It does not become certified simply because T5 lists an error threshold.

## T5 — Joint realizability, local deformations and decision grades

### T5.1 Decision and corrected master contract

A backward witness is one explicitly admitted operand tuple x*, with checked original-reference displacement, protected-parameter compliance, valid domains/topology/material interpretation, and all snapped decisions verified on that same tuple.

**Theorem T5-A — joint backward semantics [PROVED-CONDITIONAL].** If such x* lies within the declared input budget and a complete correctly labeled arrangement reconstructs S_D, then S_D = Bool*(x*). If an additional representation certificate maps S_D to S_out within τ_rep and by ambient isotopy, the delivered object satisfies that backward representation claim.

*Proof.* The witness establishes one admissible tuple. The complete material arrangement and S7.1 establish its exact Boolean. The separately verified representation relation supplies the output distance/isotopy. ∎

This replaces the original Lemma M. Same recorded combinatorics plus close carriers does not itself prove a bounded ambient homeomorphism. Emission on unchanged original carriers after a carrier-changing snap needs its own comparison to the snapped semantic result. τ_in + τ_rep is not silently interchangeable with τ_rep relative to that result.

Independent existential snap witnesses do not imply a common witness. For example, a shared parameter cannot satisfy both s>0 and s<0, although either is individually realizable near s=0.

### T5.2 Local composition

**Theorem T5-B — disjoint supported deformations [PROVED-CONDITIONAL].** Suppose each local operand deformation is a verified homeomorphism, fixes the complement of its support U_i, moves points at most η_i, and satisfies its protected/interface conditions. If supports are pairwise disjoint, the composed deformation has displacement at most max η_i. If all decision dependencies are local to their support or separately revalidated, it preserves the verified decisions jointly.

*Proof.* A homeomorphism fixed outside U_i maps U_i to itself: an image outside U_i would conflict with that point's fixed preimage. A point lies in at most one disjoint support, so at most one deformation changes it. Its displacement is bounded by that deformation's η_i. Local dependencies therefore remain as checked; nonlocal ones are covered by the explicit revalidation hypothesis. ∎

For overlapping supports, triangle inequality bounds displacement of an actual composed sequence by Ση_i. It does not establish feasibility or preservation of earlier decisions. Solve/check the dependency component as a whole.

A box-overlap sweep can cheaply certify support separation for already valid deformations. It does not manufacture realizable deformations from residual bounds. Distant nesting/clearance constraints may couple apparently separate sites.

### T5.3 Transverse witness stability

Let a verified gap function along an admitted witness path have opposite endpoint signs with magnitude at least m. Suppose the chosen perturbation family changes both endpoint values by less than m and preserves the path/domain/material interpretation.

**Theorem T5-C — retained sign transition [PROVED-CONDITIONAL].** The perturbed path retains opposite endpoint signs and contains a zero. If its crossings are finite and isolated, its sign-changing crossings have odd parity.

*Proof.* The strict endpoint bounds preserve signs. Continuity gives a zero by the intermediate value theorem. Traversing isolated sign changes reverses the sign each time; opposite endpoint signs require an odd number. ∎

This does not rule out new crossing pairs, missing loops or altered arrangement topology. Signed-distance variation under arbitrary boundary Hausdorff changes is not automatically bounded without the admitted material correspondence/gap chart.

A local curvature bound can yield m ≥ a·d − (κ/2)·d², with a a certified normal-gap slope and d the witness offset. The optimizer d = a/κ and m = a²/(2κ) are usable only for κ>0 and an offset inside the verified chart/clearance range. κ=0 and domain-limited offsets use their actual bounds. No universal arrangement margin follows from sin²θ/(2κ).

### T5.4 Tangency and thin-membership snaps

A local gap extremum with small value proposes a tangency adjustment. To certify it, produce an admissible exact deformation/contact witness, supported local solution/sector model, protected-boundary compatibility and checked original-reference displacement. Small extrema alone do not certify all of these.

Likewise, a fragment lying within w of another boundary does not prove that either membership choice is realizable within w. Neighboring material, fixed incidences, self-intersection and topology constraints may forbid the move.

A valid narrow cell uses a verified monotone graph/collar deformation with a supported extension, its exact target and all affected decisions. Otherwise keep solving or return unresolved. Close bounding hulls do not by themselves give a pointwise distance-to-boundary upper bound.

For distinct-carrier coincidence, certify an actual graph correspondence/deformation over the overlap, its transition collar, orientation/material sectors and joint admissibility. Same-root coincidence uses exact parameter quotient/sheet identity and domain overlap, not root ID alone.

**OPEN-CELL:** general spline tangency, thin-membership and coincidence realization families. Add them per supported model rather than assuming a general solver.

### T5.5 Floating-point promotion

Let a float predicate value g̃ have rigorous error E. If [g̃−E, g̃+E] excludes zero, its sign is already certified.

Otherwise a backward proposal requires a supported admissible path q(δ) with a physical-distance bridge, continuous g(q(δ)), and a verified directed derivative of at least c in the needed direction throughout the path.

**Theorem T5-D — reachable contact along a path [PROVED-CONDITIONAL].** If a continuous scalar predicate starts with value g0 and an admissible path changes it monotonically toward zero with derivative magnitude at least c>0, then it reaches zero by path distance at most |g0|/c, provided the path is valid for that whole distance and reaches or passes zero.

*Proof.* Integrate the directed derivative bound. At δ=|g0|/c the predicate has reached or crossed zero; continuity supplies an exact zero at an earlier or equal parameter. ∎

With |g0| ≤ |g̃|+E, that upper bound can guide the solve. The inequalities 2E ≤ c τ_in and support separation are not a sufficient universal promotion test: the path/admissibility hypotheses are essential, and strict opposite-sign decisions need slack beyond reaching zero or a directly checked endpoint sign.

Distance-like predicates do not universally have c=1 in a locked/coupled permitted family. Store c with its family/path proof. Verify the actual final witness and all dependent decisions. If there is no rigorous E or realization, the decision remains unverified.

### T5.6 Safe error localization

**Theorem T5-E — regularized Boolean localization [PROVED-CONDITIONAL].** Changing only B to B̃ yields

```
Bool*(A,B) △ Bool*(A,B̃) ⊆ closure(B △ B̃).
```

*Proof.* Outside the closed symmetric difference there is a neighborhood on which B and B̃ agree. The local point-set Boolean expression with A is identical there, as are its interior and closure. Thus regularized outputs agree there. ∎

If B̃ = h(B), h is a homeomorphism with displacement at most η and fixed outside support U, then B △ B̃ lies within the η-neighborhood of ∂B and within the changed support.

*Proof.* For a point in B̃\B, join it to its preimage in B; the segment has length at most η and crosses ∂B. For a point in B\B̃, its preimage is outside B and gives the same argument. Fixed points outside U cannot change membership. ∎

Use closures for the regularized-output inclusion and support boundaries. This supports collar/symmetric-difference and optional volume bounds. It does not give Hausdorff proximity when components appear/disappear, or output isotopy. Square-root lateral extents require a specific nondegenerate gap theorem.

### T5.7 Epistemic contract

A decision has separate discovery provenance, verified proposition status, realization identity and dependencies. Proposed errors/margins are not certificates until checked.

- **Preview:** report independently verified properties, empirical acceptance checks, and all unresolved obligations encountered. No exhaustive error-location theorem follows solely from visited decision sites.
- **Localized preview:** additionally verify a spatial uncertainty envelope or material enclosure; this is optional capability.
- **Certified:** complete arrangement, correct material decisions, one admissible witness, target-class validity and output representation fidelity.

Coverage is consumed semantic evidence even if its enforcement is waived for preview. A materiality estimate used to permit release is consumed by acceptance policy; a heuristic estimate does not support a rigorous worst-case guarantee. Every locally claimed certificate needs verification now, not only after a future full-certified upgrade.

A missing branch has no visited decision site; ledger completeness must not be inferred from enumerating float decisions. Upgrading preview may require discovering geometry and reconstructing the object, not merely regrading known sites.

## T6 — Disjoint-tool batching, fold semantics and chains

### T6.1 Decision

Implement certified batching of eligible same-operation tools before pursuing a general n-ary engine. Keep actual recipe semantics, intermediate side effects, policies and consumed representations explicit.

### T6.2 Exact algebra

**Theorem T6-A — finite union [PROVED-CONDITIONAL].** A finite union of regular closed sets is regular closed. Therefore regularized union is ordinary finite union and is associative, commutative and idempotent.

*Proof.* The union U is closed. Each operand is the closure of its interior, so U is contained in closure(interior(U)). The reverse inclusion follows from closedness. Ordinary set union has the stated algebraic identities. ∎

**Theorem T6-B — grouped subtraction [PROVED-CONDITIONAL].** In the admitted finite material-arrangement setting,

```
D*(…D*(D*(A,T1),T2)…,Tn) = D*(A, ∪_i T_i).
```

*Proof.* On open regions away from operand boundaries, sequential subtraction and subtraction of the union both evaluate a ∧ ¬t1 ∧ … ∧ ¬tn. Regularization does not change those open-region labels. S7.1 reconstructs the same closure. ∎

Tools need not be disjoint for these semantic identities. Certified disjointness allows their multi-shell union to be built without solving tool-tool contacts, provided each component and backend material interpretation are valid.

### T6.3 Batching algorithm

1. Confirm actual authoring operations and eligible consecutive groups.
2. Build certified tool envelopes, including relevant realized changes/deformation supports and uncertainty used by the independence proof.
3. Build a conservative conflict graph: intersecting envelopes are candidate conflicts; disjoint ones certify separation.
4. Deterministically greedily color/group. If g groups are produced, perform g batched operations where supported.
5. Validate each aggregate multi-shell operand and all downstream callers.
6. Build the body/group contacts jointly and split each affected body face once per group where the existing arrangement path allows it.
7. Assemble/emit once per group and retain recipe/provenance equivalence.

**Lemma T6-C — greedy count [PROVED-CONDITIONAL].** Greedy coloring uses at most Δ+1 colors for maximum graph degree Δ.

*Proof.* At each vertex at most Δ colors are forbidden by its already colored neighbors; one of Δ+1 colors is available. ∎

Greedy g is not claimed equal to the chromatic number. No need to solve optimal coloring for this optimization.

If native split/Boolean consumers assume one shell, implement a verified aggregate adapter or retain a canonical fold. A fold fallback does not inherit the one-retrim performance claim.

### T6.4 Operational locality

Disjoint tools give independent exact material updates for union at the set level. Identical fragment IDs, meshes, seed work or internal operation sequence require additional deterministic implementation conditions. Seed/nesting/face-representation dependencies can be nonlocal.

Maximum displacement τ does not itself bound where a deformation is supported. Inflation by τ_in+τ_rep justifies independence only when those bounds cover all relevant effects and the actual dependency supports.

The mono description "one cut, 16 boss fuses, then grouping" must be confirmed from the current trace. If all bosses admit one separated multi-shell group, it becomes one cut plus one grouped fuse. Otherwise it can become one cut plus g grouped fuses. Pair SSI against each boss still occurs where needed.

Operation-count reduction is not an equal runtime speedup or a guarantee of only two snap events.

### T6.5 Order and budget corrections

Exact order equivalence is relative to fixed realized operands. Computed fold order needs a common realization and complete supported arrangement/stability evidence. Reusing the first decision does not prove that different orders would have compatible witnesses.

Pair decisions may change with trims/domains or root realizations without a triple-carrier event. More than three carriers can participate in a singular incidence. Do not restrict every order issue to triples.

Per-root budget accounting sums or otherwise bounds actual admissible edits according to a proved composition rule. Reused evidence does not charge twice; multiple new edits in one batched operation still need joint accounting.

If two outputs each lie within τ_rep of one exact target, their mutual Hausdorff distance is at most 2τ_rep by triangle inequality, not automatically τ_rep. Ambient equivalence requires the corresponding witnesses.

### T6.6 Predicate preservation and feature isolation

**Theorem T6-D — predicate margin [PROVED-CONDITIONAL].** If g(q0) ≥ m > 0 and |g(q)−g(q0)| ≤ L·d(q,q0) throughout an admitted neighborhood, then perturbations ε with L·ε < m preserve g>0.

*Proof.* g(q) ≥ m − Lε > 0. ∎

Margins need units, sensitivity, perturbation family and domain. Preserving known predicate signs does not establish absence of new contacts. A complete stability neighborhood must account for event birth/death, domain boundaries, coincidence and incidence.

r_previous < sep is useful when sep certifies unique candidate ownership under the actual consumed trim uncertainty. It does not prove every downstream region query or pull back an intermediate snap to original inputs.

### T6.7 Chain contracts

Choose the actual implemented contract:

1. Per-operation backward: each operation is certified relative to its consumed parents and its own admissible witness.
2. Recipe-global backward: one allowed global recipe realization explains all nodes.
3. Original-input backward: one original-input realization and checked pullback explains the whole chain.

The stronger levels do not follow automatically from the first.

For exact semantic intermediates, preserve exact trim/material definitions and consume those nodes; emitted approximations are views. Induction over the DAG proves recipe correctness for one common realized leaf tuple. Exact carriers without exact trim semantics do not suffice.

For approximate-consuming intermediates, use a proved stability modulus in compatible metrics. If parent error is e_i, local backward change b_i and representation error r_i, a certified neighborhood gives

```
e_(i+1) ≤ ω_i(e_i + b_i) + r_i.
```

*Proof.* Triangle inequality bounds consumed witness distance to the ideal parent by e_i+b_i; apply the certified modulus, then add representation error. ∎

The modulus is an obligation, not a universal Boolean property. Keep nested recurrence unless expansion inequalities are proved. Track formula/trim complexity if using lazy exact intermediates; membership is not automatically constant-cost.

Runtime benefit: fewer intermediate splits/emissions, reused root bounds/charts, incremental invalidation. **OPEN-CELL:** general original-input pullback and unsupported stability neighborhoods.

## T7 — Polyline spine adapters and mitered faceted sweeps

### T7.1 Decision and geometry intent

Use PolylineSpine with explicit station planes for a recipe that actually specifies a faceted sweep. Replacing an intended smooth PH/RMF sweep by this geometry changes the operand and requires the existing construction/error policy to authorize it.

Audit SpineCurve, facet_sweep and the actual realized surface encoding. If the trait derives a station plane from one tangent at a polyline vertex, add a supported one-sided/station-plane hook rather than pretending that tangent continuity holds.

### T7.2 Miter construction

For nonzero incoming/outgoing unit directions t−, t+ with turn θ < π, set

```
n = (t− + t+) / ||t− + t+||.
```

At vertex v, project the incoming profile plane perpendicular to t− along t− onto the bisector plane normal n:

```
P(q) = q − ((n·q)/(n·t−)) t−,   for q·t− = 0.
```

**Theorem T7-A — miter projection [PROVED-CONDITIONAL].** This map is affine linear and injective on the profile plane; its maximum length stretch is sec(θ/2).

*Proof.* n·P(q)=0, so it maps into the desired plane. If P(q)=0, q is parallel to t−, but also perpendicular to it, hence q=0. In the plane of the turn, a unit incoming transverse direction is mapped to a vector of length 1/|n·t−| = sec(θ/2); the direction orthogonal to the turn plane is unchanged. These orthogonal directions diagonalize the stretch. ∎

Normalize/enclose station computations in the admitted exact arithmetic convention. At θ=0 use the identity/stable limit rather than an undefined cross-product axis. At θ=π return reversal or a separately authorized geometry modification.

With consistent untwisted profiles and compatible station boundaries, segment bodies are prisms clipped by their endpoint planes; their side faces are planar. Arbitrary given frames, varying profiles or holonomy correction can invalidate that claim. Check actual side geometry.

### T7.3 Validity conditions

Require:

- nonzero segments and well-defined projection denominators;
- a checked miter-limit policy and sufficient segment/profile clearance;
- exact shared station geometry between adjacent bodies;
- simple profile polygons and supported cap/side triangulation;
- no unintended adjacent or nonadjacent self-intersection;
- verified closed-loop station identity when closed;
- orientation/material interpretation and output-class gates.

Profile-radius and tan(θ/2) formulas can be conservative sufficient fit filters when their envelope proof covers the actual sections and endpoint extensions. Nonadjacent segment distance is safe only with a certified swept-cell envelope. Refine overlapping candidates with actual geometry rather than declaring failure or success from an unproved radius shortcut.

Closed-loop frame mismatch within tolerance is not an exactly closed material realization. Choose a consistent shared final/initial station. If distributing holonomy correction twists the profile, side quads may be nonplanar. Triangulating them defines the chosen faceted surface; it is not automatically identical to a smooth ruled patch.

Do not silently bevel, blend, thin the profile, merge stations or change the path. Return the located obstruction or apply an explicitly authorized construction transformation with its evidence.

### T7.4 Carrier audit and runtime

Finite stored planar/triangular geometry with admitted coefficients gives a straightforward algebraic encoding when it is the intended operand. For SpineFrameSweep/PH/RMF, inspect the realized surface: a stored rational B-spline qualifies with denominator/domain checks, while a procedural frame map may require a different encoding. A PH/RMF label is not the admission proof.

Cache station realizations, section envelopes, segment hierarchies and exact shared vertices. Avoid arc blending where the faceted recipe does not require it. Euler counts remain necessary checks, not embedding certificates.

**OPEN-CELL:** any unsupported recipe-to-realization identity or approximation theorem, smooth-frame encoding and nontrivial swept self-intersection cell.

## T8 — Trimmed-face tessellation and slivers

### T8.1 Decision

Sample shared spatial edges once using their common curve parameter and let both incident faces reuse the vertices. Certify full-domain face interpolation, vertex residuals and trim-domain correspondence. Keep topology-changing simplification separate from tessellation fidelity.

On the master face, a composed edge sample lies on its carrier by definition. On the other face it can differ from its pcurve evaluation by the T1 gap. Include that vertex perturbation; crack-free sharing does not make a vertex lie exactly on both surfaces.

### T8.2 Surface interpolation bound

Let T be a nondegenerate parameter triangle. Let l_u, l_v be its full coordinate ranges, and M_uu, M_uv, M_vv bounds on the norms of the Euclidean surface second partials throughout T. Let L_T be affine interpolation of its three exact surface vertices.

**Theorem T8-A — triangle positional error [PROVED-CONDITIONAL].**

```
sup_{z∈T} ||L_T(z) − S(z)|| ≤ δ_S,
δ_S = (l_u² M_uu + 2 l_u l_v M_uv + l_v² M_vv) / 8.
```

*Proof.* At z with barycentric coordinates λ_i, Taylor-expand S to each vertex v_i. The weighted linear terms cancel because Σλ_i(v_i−z)=0. The norm of the weighted remainder is bounded by one half of

M_uu Σλ_i Δu_i² + 2 M_uv Σλ_i |Δu_i Δv_i| + M_vv Σλ_i Δv_i².

For a weighted coordinate in an interval of length l, its variance is ≤ l²/4: from (x−a)(b−x) ≥ 0, averaging gives E[x²] ≤ (a+b)E[x] − ab, so variance is ≤ (mean−a)(b−mean) ≤ l²/4. Cauchy–Schwarz bounds the cross term by l_u l_v / 4. Substitute. ∎

Use coordinate ranges, not an arbitrary selected pair of triangle legs. Bounds must be valid on the full triangle and use the actual parameter scaling. Crossing a nonsmooth knot requires a supported piecewise construction.

### T8.3 Vertex and domain errors

If stored/shared spatial vertices differ from S(v_i) by at most η_v, affine interpolation differs from L_T by at most η_v.

*Proof.* The vertex error at any barycentric point is Σλ_i e_i, of norm at most Σλ_i η_v = η_v. ∎

Suppose parameter triangles cover approximated trim domain Q̂ and there is a verified onto correspondence h: Q̂ → Q_exact with parameter displacement ≤ ε_dom. Let S be Λ-Lipschitz on all needed joining segments.

**Theorem T8-B — complete face mesh metric bound [PROVED-CONDITIONAL].** If the triangulation covers Q̂ and the same parameter realization defines its affine mesh map, then

```
d_H(M_face, S(Q_exact)) ≤ max_T δ_S(T) + η_v + Λ ε_dom.
```

*Proof.* For each z∈Q̂, compare its mesh point to S(z), using interpolation plus vertex error, then to S(h(z)), using Lipschitz displacement. Every exact-domain point has a preimage under h, and every mesh point has a parameter preimage in a triangle, giving both Hausdorff directions. ∎

This is a positional theorem. It does not prove mesh embedding, orientation or ambient isotopy. Those require separate supported checks. A boundary tube by itself does not establish the onto domain correspondence h.

If the reference here is the represented face, add its T1 bound only when comparing to the exact semantic face. Name the reference at each stage to avoid double-counting or losing a trim error term.

### T8.4 Boundary sampling

For a C² spatial edge c on a parameter interval of length h, linear chord interpolation has deviation at most (h²/8)·sup||c″|| by the scalar linear-interpolation remainder applied to unit linear functionals. Use the actual common edge phase, interval length and composite spatial derivative bounds.

Combine that bound with the required trim-domain correspondence. It does not substitute for coverage of a tiny island or hole.

### T8.5 Slivers and collapse

A maximum-angle criterion can help selected interpolation norms. It is not a universal positional-fidelity, mesh-topology or rendering-quality theorem. The explicit derivative/range bound above supplies positional evidence even for anisotropic triangles where it applies.

When two nonincident boundary uncertainty collars overlap, the current certificate has not resolved their separation. Options are tighter bounds, another exact/singular cell, located unresolved, or an independently verified authorized simplification/backward deformation.

Do not automatically collapse every region thinner than two tube radii. A thin cavity or tunnel may be protected and topologically significant. If simplification produces Q from S*, verify its own material/topology event and metric contract. If Q deletes the last nonempty component, finite Hausdorff distance to S* is impossible under the declared convention.

No universal triangle-count or minimum/maximum-angle guarantee is claimed from parameter area and one curvature constant. Measure I2 triangle count, aspect/angle behavior, coverage, time and certified error separately.

### T8.6 Acceptance and runtime

Use shared boundary sample caches, root derivative blocks, adaptive triangles driven by actual bounds and certified constrained triangulation/coverage. Reuse unchanged mesh views where their dependencies match.

**OPEN-CELL:** unsupported domain-correspondence or mesh embedding/topology certificates. Positional P5 can be claimed at its verified scope without silently upgrading it to isotopy.

## T9 — Homogeneous chart conversion and the ssi4 seam

### T9.1 Decision gate

Inspect FForm, Ssi4Parameters and certify_restricted_pair. Implement this arm only when:

1. the backend accepts tensor Bernstein data or a valid enclosure adapter;
2. its solution certificates match the required per-chart model;
3. certified chart exits, domain-boundary ownership and overlap equivalences exist or are explicitly booked within scope.

If exits/stitching are missing, descope the arm to a follow-up rather than adding hidden stitching work to BC-030. Sharing an output type with the tracer does not prove equivalent completeness.

### T9.2 Exact homogeneous equations

For independent face parameters,

```
F_hom(u,v,s,t) = W_b(s,t) P_a(u,v) − W_a(u,v) P_b(s,t).
```

**Theorem T9-A — zero-set equivalence [PROVED-CONDITIONAL].** On a domain with both denominators nonzero, F_hom=0 iff S_a=S_b.

*Proof.* Divide the identity by W_a W_b. ∎

For extracted Bézier nets with controls P^a_ij, W^a_ij and P^b_kl, W^b_kl, tensor coefficients are

```
C_ijkl = W^b_kl P^a_ij − W^a_ij P^b_kl.
```

*Proof.* The basis variables are independent, so expanding the two surface forms produces products of their Bernstein basis functions and these coefficient products. ∎

The tensor domain can be large. Use local restriction and certified hierarchy pruning; do not materialize every face/span product before exclusion.

### T9.3 Constant-weight shortcut and errors

If W_a = w_a and W_b = w_b are constant, use normalized Euclidean polynomial maps P_a/w_a, P_b/w_b. The shortcut P_a − P_b is valid only after matching normalization, for example both constant weights set to one. Equal weights within each surface do not imply the constants of the two surfaces are equal.

Track input coefficient, knot extraction, normalization, multiplication and subtraction errors by interval/exact propagation. A fixed three-rounding-error estimate plus a length-valued τ_knot is not a general coefficient certificate; scales and units must match.

Polynomialization preserves the zero set, not arbitrary world residual magnitudes or conditioning. Keep equation scaling and the T1 denominator bridges explicit.

### T9.4 Chart composition and boundaries

Every processed chart pair belongs to the pair coverage tree. Internal Bézier boundaries are proof/evaluation boundaries rather than mandatory emitted edges. Branch exits require certified root/event correspondence, including roots on shared boundaries and closed loops inside cells.

A square augmented slice solve proves a root on that slice, not a complete 1D component in a 4D domain. Use T3 graph charts or the backend's independently verified complete model and continuation contracts.

Stay in Bernstein form for shared hull/restriction infrastructure. Benchmark whether this arm gives cheaper exclusions, stronger verification or new construction capability before making it a duplicate default solve.

**OPEN-CELL:** backend-specific forms, exit certificates and any missing chart stitching. Correct homogeneous encoding is proved; complete general spline construction is not.

## End-to-end use, preview claims and implementation gates

### E1. Certified composition

**Theorem E1 — certified Boolean delivery [PROVED-CONDITIONAL].** Suppose:

1. all certificates reference one valid admitted tuple x* within the declared input policy;
2. coverage, quotient, branch/event and face arrangement certificates are complete;
3. verified seeds/transitions/material side states yield correct labels;
4. selected material reconstructs S_D by S7.1;
5. the actual emitted/decoded solid has the required output-class validity and a verified representation relation to S_D, within τ_rep and by ambient isotopy if that property is claimed.

Then S_D = Bool*(x*), and S_out satisfies the declared backward representation theorem.

*Proof.* Hypotheses 1–3 establish a complete correct material decomposition. S7.1 proves exact semantic reconstruction. Hypothesis 5 supplies the independently required representation/topology relation. ∎

T8 is an additional view/mesh claim. It does not certify missing semantic geometry. Volume/render agreement with OCC is empirical evidence at its stated scope, not a substitute for E1.

### E2. Preview and localized uncertainty

An empirically checked preview may ship under the chosen policy while some E1 obligations remain unresolved. State its verified properties and empirical checks individually, and report unresolved obligations encountered in execution. **Do not claim that this list captures every possible spatial error when component completeness is unknown.**

A stronger localized-preview claim needs a verified uncertainty region U with S_D △ S* ⊆ U, or material enclosures

```
S⁻ ⊆ S* ⊆ S⁺,   S⁻ ⊆ S_D ⊆ S⁺.
```

The enclosures imply S_D △ S* ⊆ S⁺\S⁻ by elementary set inclusion. Constructing those bounds is optional additional work, not automatic graph reachability. Include representation uncertainty when referring to S_out.

Measurements that no geometry stage consumes do not alter fixed geometry. Their use in acceptance policy is a separate dependency. If a materiality estimate gates release, distinguish a verified worst-case bound from a heuristic estimate.

### E3. Existing packet integration

| Owner | Incorporated theory | First concrete evidence |
|---|---|---|
| C1 amendments | Exact/proposed/preview claim separation; realized identity and dependencies | Stale and mixed-witness evidence rejected |
| Carrier recognition/lift owner | Stored polynomial/rational qualification and procedural-sweep audit | Weight/domain/transform/quotient interpretation |
| BC-050/T1 | Joint Hermite representation, tube, one sheet, actual output fidelity | Full-span and supported extension/decoder witnesses |
| BC-050/T2/T3 | Region seams, ParamTrace, coverage and branch atlas | Interior loops and boundary events cannot disappear |
| Existing T4 route | Homogeneous ray, contact seeds, verified propagation | Every claimed graph component has a correct seed |
| BC-060/T5 | Realizable narrow deformations and joint validation | No promotion from residual-only thresholds |
| BC-070/T6 | Disjoint-tool batching and truthful chain semantics | Valid aggregate operands, exact grouping identity, actual budget |
| T7 current owner | Faceted miter station adapter | Recipe compatibility and closed embedded geometry |
| BC-090/T8 | Shared samples and complete-domain mesh bounds | No missing islands and no automatic thin-cell deletion |
| BC-030/T9, subject to inspection | Homogeneous local adapter | Forms and chart exits available, otherwise descoped |

### E4. Essential regression/corruption cases

- Hermite tangent unscaled for span phase; finite error floor; derivative bound across a nonsmooth knot.
- Homogeneous residual divided to world units but combined with the old Jacobian.
- Rational derivative cone containing zero or raw homogeneous derivatives.
- Adjacent collars near a shared vertex; wrong cyclic order; polyline versus Hermite crossing mismatch.
- Seam-straddling disks, multiple seam intervals through holes, long lifts and aliasing between samples.
- Interior closed intersection loop; duplicate branch; root on split/chart boundary.
- Overwritten endpoints with stale span certificates; mislabeled vertex ownership.
- Inflated ray box outside its chart, duplicate ray crossing, NearTrim, missing component seed.
- Incompatible local snaps; locked geometry; stale first-writer decisions; thin protected feature.
- Different constant weight scales; extraction errors; transformed orientation.
- Multi-shell consumer assuming one shell; disjoint tools with coupled validity dependencies.
- Represented chain parent mistaken for exact semantic trim; missing original-input pullback.
- Nonplanar miter side quad; closed frame mismatch; unintended sweep collision.
- Shared mesh vertex off a nonmaster carrier; missing trim island; unapproved collapse.

Tests challenge implementations and certificate checkers. They do not replace proofs or turn unknown capabilities into discharged obligations.

### E5. Runtime expectations and limits

The specific work reductions are source-pcurve reprojection removal, immutable-root extraction/derivative reuse, chart/branch reuse across leaves, hierarchical exclusion, fewer ray seeds, grouped tool splitting/emission, and dependency-based chain invalidation.

Measure them with fixed policies and claim strength: pair/hierarchy visits, coefficient extractions/hits, local evaluation cost, discovery attempts, atlas hits, pending coverage, seed queries, split/emission passes, checker work, invalidations and total time/memory. A faster preview or refusal is not a measured speedup of certified construction.

Outstanding work remains concentrated in supported singular/overlap cells, general spline deformation witnesses, global/stratified representation extension, backend chart exits and stronger chain pullback. These notes supply corrected conditional theorems and concrete narrow-cell paths; they do not assert that the current kernel already satisfies them.

## References and source-access limits

The original proposal's bibliography is a source of leads, not a set of automatically imported proofs. The mathematical derivations above are explicit except for named background results: Banach contraction, the implicit-function theorem, classical scalar Hermite/interpolation remainders, and standard cylinder/torus topology.

Relevant primary references retrieved in the earlier assessment:

- CGAL Lazy_exact_nt: https://doc.cgal.org/latest/Number_types/classCGAL_1_1Lazy__exact__nt.html — supports filtered/lazy exact arithmetic; does not prove spline SSI.
- Adapting Cubic Hermite Splines to the Presence of Singularities Through Correction Terms: https://doi.org/10.1007/s10915-023-02191-9 — the retrieved publisher excerpt states h⁴/384 and derivative-accuracy conditions; full-page access failed. T1 can instead use certified direct residual enclosure.
- Jonathan Shewchuk's primary paper index: https://www.cs.cmu.edu/~jrs/jrspapers.html — lists interpolation/element-quality work. No universal mesh guarantee is inferred from a maximum-angle slogan.

Specific truck decorators, current curve enums, form adapters, frame traits, corpus operation counts and claimed landed audits still require repository inspection. No reference to a library version establishes compatibility with the frozen code in use.
