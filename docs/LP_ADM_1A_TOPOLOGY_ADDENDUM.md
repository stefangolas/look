# LP-ADM-1A — Topology-First Parallel Boolean Evaluation Addendum

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

**Parent packet:** LP-ADM-1 — Certified Spline-Loft Admission to the Boolean Volume Funnel
**Status:** PERFORMANCE / ALGORITHMIC ADDENDUM (owner-authored theory, normative for LP-ADM-2-TOPOLOGY-FIRST)
**Purpose:** replace cell-granular global membership as the primary execution strategy with topology-first decomposition, while preserving LP-ADM-1 soundness and refusal semantics
**Primary targets:** `monocoque`, `engine_cover`

---

# 1. Motivation

LP-ADM-1 establishes a conservative extension:

$$
\text{Loft}
\rightarrow
\text{CertifiedBoundaryCycle}
\rightarrow
\text{existing boolean funnel}.
$$

That is sufficient for correctness.

It is not necessarily the desired final runtime architecture.

The current funnel may repeatedly classify many small boundary cells against the opposite solid. Even with memoization and hierarchical retirement, this can duplicate work because membership is constant across entire connected boundary regions separated by the intersection set.

This addendum introduces a stronger execution strategy:

$$
\boxed{
\text{compiled boundaries}
\rightarrow
\text{broad phase}
\rightarrow
\text{parallel certified SSI}
\rightarrow
\text{intersection topology}
\rightarrow
\text{connected boundary regions}
\rightarrow
\text{one membership witness per region}
\rightarrow
\text{parallel flux reduction}
}
$$

MEM-1 remains available as a local certified predicate and fallback.

It is no longer intended to be the principal global decomposition algorithm.

---

# 2. Noninterference with LP-ADM-1

No correctness theorem in LP-ADM-1 is weakened.

The following remain unchanged:

* Loft boundary extraction;
* positive-weight certification;
* cap construction;
* seam closure;
* outward orientation;
* rational flux certification;
* transversality requirements;
* typed refusals;
* outward-rounded interval summation.

LP-ADM-1 proves that a successfully extracted Loft boundary is a valid input to the certified Boolean machinery.

LP-ADM-1A changes only how the admitted boundary is partitioned and classified before flux accumulation.

---

# 3. Boundary complexes

Let

$$
\mathcal B_A
$$

and

$$
\mathcal B_B
$$

be the certified oriented boundary complexes produced by LP-ADM-1.

Write

$$
\partial A=\bigcup_{i=1}^{N_A}A_i,
\qquad
\partial B=\bigcup_{j=1}^{N_B}B_j,
$$

where $A_i$ and $B_j$ are certified rational or planar patch rows.

Each operand also possesses its intrinsic patch-adjacency graph:

$$
G_A=(V_A,E_A),
$$

$$
G_B=(V_B,E_B),
$$

where vertices correspond to boundary patches and edges correspond to certified shared seams.

These adjacency graphs are known from construction provenance and L4 seam evidence.

They SHOULD be built once during boundary compilation.

---

# 4. Broad-phase interaction graph

Construct BVHs over both boundary complexes.

Traverse the BVHs jointly.

A patch pair

$$
(A_i,B_j)
$$

is admitted to the candidate set only if their certified spatial bounds overlap.

Define

$$
E_\times
=
\{
(i,j):
\operatorname{Bound}(A_i)\cap
\operatorname{Bound}(B_j)\neq\varnothing
\}.
$$

This defines the cross-operand interaction graph

$$
G_\times=(V_A\cup V_B,E_\times).
$$

The broad phase is conservative:

$$
(A_i\cap B_j)\neq\varnothing
\implies
(i,j)\in E_\times.
$$

False positives are permitted.

False negatives are not.

---

# 5. Parallel SSI stage

For every candidate pair

$$
(i,j)\in E_\times,
$$

run the existing certified surface/surface intersection machinery.

Each patch-pair job is initially independent and MAY be scheduled in parallel.

The result for pair $(i,j)$ is one of:

$$
\texttt{DISJOINT},
$$

$$
\texttt{TRANSVERSAL\_INTERSECTION}(\Gamma_{ij}),
$$

or a typed refusal corresponding to an unsupported degenerate regime.

The global intersection set is

$$
\Gamma
=
\partial A\cap\partial B
=
\bigcup_{(i,j)\in E_\times}\Gamma_{ij}.
$$

No patch pair outside $E_\times$ enters SSI.

---

# 6. Intersection stitching

Individual pairwise intersection fragments MUST be stitched through certified endpoint and seam incidence.

The resulting object is an intersection graph

$$
G_\Gamma.
$$

Its edges are certified intersection-curve segments.

Its vertices include:

* patch-seam crossings;
* intersection-segment endpoints;
* branch or junction points supported by the admitted SSI regime;
* closed-loop stitching points.

Under the current transversal arm, the common case is a disjoint union of closed loops and seam-crossing curve chains.

The topology builder MUST NOT infer joins from approximate spatial proximity alone.

A join requires certified parametric or seam-incidence evidence.

---

# 7. Topological partition theorem

The central optimization follows from a simple topological property.

Let $C$ be a connected component of $\partial A\setminus\Gamma$.

Then $C$ lies entirely inside $B$ or entirely outside $B$.

Equivalently, the membership function

$$
m_B:C\rightarrow\{\operatorname{Inside},\operatorname{Outside}\}
$$

is constant.

## Theorem TPC-1 — connected-region membership constancy

If

$$
C\subset\partial A\setminus\partial B
$$

is connected, then for any $x,y\in C$,

$$
m_B(x)=m_B(y).
$$

### Proof

Because $C\cap\partial B=\varnothing$, every point $x\in C$ has an open neighborhood avoiding $\partial B$.

Within such a neighborhood, membership in $B$ cannot change between interior and exterior without crossing $\partial B$.

Therefore $m_B$ is locally constant on $C$.

A locally constant map from a connected space into a discrete set is constant.

Hence $m_B(x)=m_B(y)$ for all $x,y\in C$.

$$
\Box
$$

The corresponding theorem holds with $A$ and $B$ exchanged.

---

# 8. Consequence: one membership witness per connected region

Once $\Gamma$ has been embedded into the patch complexes, flood-fill the boundary adjacency graph without crossing edges cut by $\Gamma$.

This produces components $A^1,\ldots,A^r$ of $\partial A\setminus\Gamma$ and $B^1,\ldots,B^s$ of $\partial B\setminus\Gamma$.

By TPC-1, each component requires only one certified membership witness.

Thus classification cost becomes proportional to $r+s$ rather than to the number of cells generated by global recursive membership subdivision.

MEM-1 SHOULD therefore expose a mode suitable for proving the membership of one certified witness point associated with a component.

---

# 9. Boolean region selection

After component classification, boolean surface selection is purely combinatorial.

For intersection:

$$
\partial(A\cap B)
=
\bigcup_{\alpha:
A^\alpha\subset\operatorname{int}B}
A^\alpha
\;\cup\;
\bigcup_{\beta:
B^\beta\subset\operatorname{int}A}
B^\beta.
$$

For union:

$$
\partial(A\cup B)
=
\bigcup_{\alpha:
A^\alpha\subset\operatorname{ext}B}
A^\alpha
\;\cup\;
\bigcup_{\beta:
B^\beta\subset\operatorname{ext}A}
B^\beta.
$$

For subtraction:

$$
\partial(A\setminus B)
=
\bigcup_{\alpha:
A^\alpha\subset\operatorname{ext}B}
A^\alpha
\;\cup\;
-
\bigcup_{\beta:
B^\beta\subset\operatorname{int}A}
B^\beta.
$$

The negative sign indicates orientation reversal.

Intersection curves themselves have zero surface measure and therefore require no separate flux contribution.

---

# 10. Theorem TPC-2 — equivalence to cellwise classification

Assume the certified SSI stage finds the complete intersection set $\Gamma=\partial A\cap\partial B$ within the admitted regular regime.

Assume each connected region of $(\partial A\cup\partial B)\setminus\Gamma$ is classified by one sound MEM witness.

Then componentwise Boolean selection produces the same oriented boundary, up to measure-zero intersection curves, as arbitrarily fine sound cellwise classification.

### Proof

By TPC-1, membership is constant on every connected component.

Therefore every sufficiently small cell contained in one component receives exactly the component's classification.

Cellwise selection and componentwise selection thus choose identical subsets of the boundary except for cells touching $\Gamma$.

The intersection set $\Gamma$ is one-dimensional inside a two-dimensional boundary and has zero surface measure under the admitted regular regime.

Therefore both selections produce identical boundary flux.

By the imported divergence-theorem result, $\operatorname{Vol}(A\mathbin{\mathrm{op}}B)$ is identical.

$$
\Box
$$

Thus the topology-first algorithm is not an approximation or heuristic.

It is a certified amortization of repeated membership decisions.

---

# 11. Independent interaction components

The cross-operand candidate graph and intersection graph may themselves split into disconnected components.

Let $G_\Gamma = G_1\sqcup G_2\sqcup\cdots\sqcup G_k$.

Each $G_i$ represents an independent interaction complex.

SSI refinement, stitching local to that component, topological cutting, and local flux processing MAY proceed independently.

This supplies coarse-grained parallelism beyond individual patch-pair tasks.

---

# 12. Parallel execution model

The implementation SHOULD expose at least three levels of parallel work.

## P1 — patch-pair SSI

Every surviving pair $(A_i,B_j)\in E_\times$ is an independent work item until stitching.

Use a work-stealing queue.

## P2 — interaction-component processing

After partial stitching reveals disconnected interaction complexes $G_1,\ldots,G_k$, process those complexes independently.

This level is preferred when sufficient parallelism exists because it minimizes shared state.

## P3 — region flux

After Boolean region selection, every retained connected component has an independent flux contribution.

For selected regions $C_i$,

$$
\Phi
=
\sum_i\Phi(C_i).
$$

Each $\Phi(C_i)$ MAY be computed in parallel.

The final interval reduction MUST use deterministic outward-rounded accumulation.

---

# 13. Determinism

Parallel scheduling MUST NOT alter the certified result except for permitted differences in interval widening caused by reduction order.

Preferred implementation:

1. assign stable IDs to interaction components and boundary regions;
2. compute each region's interval independently;
3. sort completed intervals by stable ID;
4. perform deterministic outward-rounded reduction.

Where bitwise reproducibility is a project requirement, reduction order is fixed regardless of thread completion order.

---

# 14. Runtime model

Let:

* $N=N_A+N_B$: compiled patch count;
* $H$: BVH node-pair visits;
* $M=|E_\times|$: broad-phase candidate patch pairs;
* $I$: patch pairs with actual intersection;
* $G=|G_\Gamma|$: size of stitched intersection topology;
* $R=r+s$: connected boundary regions after cutting;
* $F$: retained region/cell flux work.

Then the topology-first serial work is

$$
T_{\mathrm{serial}}
=
O(
N\log N
+
H
+
T_{\mathrm{SSI}}
+
G
+
N
+
R
+
F
).
$$

The graph/flood-fill component itself is only $O(N+G)$.

The important replacement is: global cellwise membership work becomes approximately $O(R)$ membership witnesses.

For sparse intersection topology, $R\ll C_{\mathrm{MEM}}$, where $C_{\mathrm{MEM}}$ is the number of cells that would otherwise be classified recursively.

---

# 15. Parallel runtime

Let the certified patch-pair intersection costs be $t_1,\ldots,t_M$.

On $P$ worker threads, an idealized lower bound is $\sum_i t_i / P$.

A realistic work-stealing bound is of the form

$$
T_{\mathrm{SSI,parallel}}
\approx
\frac{\sum_i t_i}{P}
+
T_{\mathrm{critical}}
+
T_{\mathrm{sched}}.
$$

Similarly, for independent flux jobs $f_j$,

$$
T_{\mathrm{flux,parallel}}
\approx
\frac{\sum_j f_j}{P}
+
T_{\mathrm{reduce}}.
$$

No linear-speedup theorem is claimed.

Parallel efficiency depends on interaction sparsity and task balance.

---

# 16. Favorable regime

LP-ADM-1A is expected to be particularly effective when:

$$
M\ll N_A N_B,
$$

the true intersection set occupies only a small fraction of each boundary,

and $R$ is small relative to the number of cells the membership funnel would otherwise visit.

Typical favorable topology is:

* a small number of closed transversal intersection loops;
* localized cuts or openings;
* spatially separated Boolean interactions;
* large untouched surface regions.

In this regime, expensive certified predicates are concentrated near $\Gamma$, while most of each operand is classified by topological propagation.

---

# 17. Adverse regime

No major asymptotic improvement is promised when:

* the two boundaries remain close over large areas;
* the candidate graph is dense;
* intersection curves are highly oscillatory;
* many patch pairs intersect;
* tangencies/coincidences dominate;
* the interaction graph forms one large inseparable component.

In such cases the existing subdivision machinery remains the fallback.

LP-ADM-1A does not remove the need for the general certified funnel.

It establishes a faster primary route for sparse regular Boolean interactions.

---

# 18. Interaction census

Before committing to deeper optimization, implement a cheap census mode that performs boundary compilation and broad-phase analysis without running the full Boolean.

For every corpus row report:

```text
A patch count
B patch count
naive pair count
BVH node-pair visits
AABB candidate-pair count
normal-cone-rejected pair count
SSI candidate-pair count
candidate interaction-component count
```

After SSI is available, additionally report:

```text
actual intersecting patch-pair count
intersection segment count
stitched intersection-component count
closed-loop count
cut boundary-region count
membership witness count
```

This census should be extremely cheap relative to the existing full funnel and immediately determines whether the row lies in the favorable sparse-interaction regime.

---

# 19. Performance target revision

The 120-second corpus ceiling remains an acceptance requirement.

It should no longer be treated as the intended steady-state performance target.

For sparse regular interaction topology on `monocoque` and `engine_cover`, the implementation SHOULD aim for single-digit-second execution on a modern multicore workstation.

This is an engineering target, not a theorem.

The primary quantitative objective is to reduce the ratio of membership predicates to boundary cells from approximately cellwise behavior to approximately $R/C\ll1$.

A second objective is high utilization of independent SSI and flux work across available cores.

---

# 20. Relationship to MEM-1

MEM-1 remains authoritative for point/region membership certification.

Its role changes from: recursively classify most of the boundary — to: certify representative witnesses for topologically coherent regions, and handle exceptional unresolved local cells.

Thus MEM-1 becomes a local theorem oracle rather than the global decomposition engine.

No MEM soundness theorem is changed.

---

# 21. Relationship to retirement

Existing hierarchical retirement remains useful before and during SSI.

In particular:

* BVH nodes certified disjoint from the opposite boundary can be excluded from SSI;
* entire untouched patch subtrees can survive into a single connected region;
* cached flux sums may be attached to those nodes;
* once the region is classified, its flux can be accepted in bulk.

Therefore the best implementation combines hierarchical geometric retirement with topological membership propagation.

These are complementary.

---

# 22. Hierarchical flux reuse

For any BVH node $v$ whose descendant patch set forms a known oriented subset $S_v$, precompute $I_v \supseteq \Phi(S_v)$.

If topology determines that all of $S_v$ belongs to one selected Boolean region, consume $I_v$ directly.

Do not revisit descendant patches.

This yields the fast path:

```text
node does not meet Γ
+
node belongs to one connected classified region
+
cached node flux exists
--------------------------------
retire entire node in O(1)
```

This SHOULD be the preferred route for large untouched portions of a part.

---

# 23. Topological cutting representation

The implementation need not immediately construct a new trimmed-BRep object.

For volume certification, it is sufficient to represent a region as:

* a set of whole patches;
* plus local patch subdomains cut by $\Gamma$;
* plus adjacency information connecting those pieces.

Therefore LP-ADM-1A SHOULD avoid a large general-purpose trimming/sewing subsystem if one is not already required.

The topology object exists to support classification and flux selection.

It need not become a permanent user-visible BRep unless later packets require that.

---

# 24. Minimal implementation path

The first implementation SHOULD proceed in the following order.

### A. Interaction census

Compile both boundaries and produce candidate-pair/component statistics.

Do this before changing the solver.

### B. Parallel candidate SSI

Schedule candidate patch pairs independently using existing certified SSI machinery.

### C. Certified stitching

Join SSI segments across patch seams using exact provenance and interval endpoint evidence.

### D. Surface cut graph

Mark patch-adjacency edges and patch interiors crossed by $\Gamma$.

### E. Flood-fill components

Compute connected components of each operand boundary after removing the intersection graph.

### F. One MEM witness per component

Classify each component once.

### G. Region-level flux

Sum whole-patch and cut-cell flux contributions per selected component.

### H. Hierarchical flux retirement

Only after the topology route is green, attach cached node-level flux intervals for bulk retirement.

This ordering gives useful performance measurements after each step and avoids mixing several optimizations into the initial correctness bring-up.

---

# 25. Required fallback

If complete certified intersection topology cannot be constructed for a local region, the implementation MAY hand that region back to the existing cellwise funnel.

Thus execution may be hybrid: topology-first on certified regular regions, and MEM/subdivision fallback on unresolved regions.

Soundness requires only that no region be bulk-classified without TPC-1's preconditions being certified.

The fallback prevents LP-ADM-1A from broadening the refusal surface unnecessarily.

---

# 26. Main addendum theorem

## LP-ADM-1A Main Theorem

Let $A,B$ satisfy LP-ADM-1 and let the certified SSI stage construct the complete regular intersection set $\Gamma=\partial A\cap\partial B$.

Suppose the induced boundary complexes are partitioned into connected components $A^1,\ldots,A^r$ and $B^1,\ldots,B^s$ of the complements of $\Gamma$.

If each component receives one sound membership classification from the existing membership oracle, then Boolean selection performed componentwise produces a boundary-flux interval containing exactly the same Boolean volume as the sound cellwise funnel.

Therefore global repeated membership evaluation may be replaced by one certified membership witness per connected region.

Furthermore, independent SSI candidate pairs, disconnected interaction complexes, and selected region fluxes may be evaluated in parallel without affecting soundness, provided all joins, classifications, and interval reductions retain their existing certificates and outward-rounding guarantees.

$$
\Box
$$

---

# 27. Revised architectural target

The preferred Boolean architecture after LP-ADM-1A is therefore:

```text
SolidSpec
   |
   v
CertifiedBoundaryCycle
   |
   v
BVH pair traversal
   |
   v
candidate interaction graph
   |
   v
parallel certified SSI
   |
   v
certified intersection graph Γ
   |
   v
boundary connected components
   |
   v
one MEM classification/component
   |
   v
Boolean region selection
   |
   v
parallel / hierarchical flux
   |
   v
deterministic interval reduction
   |
   v
CertifiedVolumeBracket
```

The old global cellwise funnel remains the certified fallback.

It should no longer be assumed to be the fastest primary path for complex regular BRep solids.

---

# 28. Acceptance criteria

LP-ADM-1A is ready to land when:

1. an interaction census exists for `monocoque` and `engine_cover`;
2. candidate patch-pair SSI can execute independently in parallel;
3. SSI fragments stitch into certified intersection components;
4. the intersection graph partitions each operand boundary into connected regions;
5. one membership witness per region reproduces the current cellwise Boolean selection on analytic regression cases;
6. topology-first and cellwise modes return mutually containing/compatible certified brackets;
7. hybrid fallback remains sound for unresolved local regions;
8. parallel and single-threaded executions are deterministically reproducible under the chosen interval-reduction policy;
9. instrumentation demonstrates the reduction from cellwise membership work to regionwise membership work;
10. `monocoque` and `engine_cover` are re-profiled with thread utilization, candidate-pair counts, connected-region counts, and per-stage wall times.

---

# 29. Immediate authoring question

Before implementing the full topology path, obtain the interaction census for both target parts.

The first question is empirical:

$$
\boxed{
\text{How sparse is }
\partial A\cap\partial B
\text{ on the actual corpus geometry?}
}
$$

If the candidate graph collapses from a large theoretical patch-pair product to tens of interactions and a small number of connected components, LP-ADM-1A should be treated as a high-priority runtime path rather than an optional optimization.

If the candidate graph is dense and globally connected, retain the simpler LP-ADM-1 execution path and optimize MEM/SSI locally.

The census determines which regime applies.
