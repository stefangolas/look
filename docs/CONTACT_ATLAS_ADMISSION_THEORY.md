# CONTACT ATLAS ADMISSION THEORY

Theory of record for the contact-atlas admission frontier (wave A1,
`TOPO-ATLAS-A1`). It grounds the persistent candidate frontier and the
allocation fix in the admission/containment loop of
`truck123d/src/bd_bridge.rs` (`integrate_patches_global`, `cover_boxes`,
`is_clear`, `q_has_contact`, `ranges_separate`).

The setting. A cover cell `U` is a closed axis-aligned cell of one patch
`p`'s unit parameter square. The restriction predicate

    Sep(p, U, q, W)

is the one-sided certified coordinate-range exclusion `ranges_separate`:
it is `true` only when the exact child control hulls of `p` over `U` and of
`q` over `W` are disjoint on some axis. `Sep = false` is the conservative
"may intersect" answer; `Sep = true` is a proof of disjoint images. The
predicate is one-sided by construction (the control hull is an enclosure),
so refusing to separate never loses a contact, and certifying a separation
never invents one.

An opposing restriction `q` is *cleared* at `U` when the recursive
`q_has_contact` walk over `q`'s domain proves `Sep(p, U, q, W)` on every
visited `W`. A cover cell is clear when every opposing restriction is
cleared; otherwise it is a contact cell and is refined.

## Part II - Persistent candidate sets

Definition 2.1 (candidate cover). A set `C(U)` of opposing restrictions is
a certified candidate cover of `U` when every `q` not in `C(U)` is cleared
at `U`. The contact decision at `U` therefore depends on `C(U)` alone.

Theorem 3 (candidate inheritance). Let `C(U)` be a candidate cover of `U`
and let `U'` be a descendant cell of `U`. Then

    C(U') = { q in C(U) : q is not cleared at U' }

is a candidate cover of `U'`. Moreover `C(U')` is a subset of `C(U)`, so
the candidate set is monotonically non-increasing down the cover tree.

Proof. `U'` is a subset of `U`, so the image of `p` over `U'` is contained
in its image over `U`. If `Sep(p, U, q, W)` holds for a `W`, then
`Sep(p, U', q, W)` holds as well: shrinking the `p`-side control hull only
enlarges the certified gap. Hence every `q` cleared at `U` is cleared at
`U'`, and the filtered set still contains every restriction that is not
cleared at `U'`. QED.

Corollary 3.1 (permanence of separation). A separation certified at `U` is
permanent for every descendant of `U` and is never retested. Equivalently,
if `q` is cleared at `U` then `q` is cleared at every descendant `U'`.

Proof. Immediate from the containment argument of Theorem 3: the same
`W`-witness certifies separation at `U'`. QED.

Consequence (the frontier schedule). The cover traversal seeds the root
cell with the CT-200 hierarchy's candidate enumeration (a certified
superset of the uncleared unit-cell restrictions) and carries `C(U)` down
the tree, filtering with `Sep` and never reprobing a cleared restriction.
The partition produced is identical to the full-scan partition: at every
cell the clear/contact verdict is the same AND over the same relevant
restrictions, by Definition 2.1 and Corollary 3.1.

## Part III - Dual-tree form and the allocation law

Theorem 4 (work identity). In the dual-tree form the `q`-side may also
subdivide inside `q_has_contact`. Every product node `(U, W)` is created
and tested at most once: the cover traversal creates each `U` once, and
for a fixed `U` the `q_has_contact` walk visits each `W` once. The
schedule is node-pair memoized by the canonical dyadic address and is
deterministic.

Proof. The cover stack pushes each child exactly once and the `q`-side
walk pops each `W` once per root `U`; the parent relation is a tree, so no
product node has two parents. Addresses are dyadic and canonically
ordered, so the traversal order is a function of the input alone. QED.

Lemma 5 (restriction reuse bound). For a fixed cover cell `U`, the `p`-side
restriction `control_range(p, U)` is a pure function of `(p, U)` and is
consulted once by every restriction test at `U`. Computing it once per `U`
and passing it to the `q`-side probe is bit-identical to recomputing it in
each `Sep` call, and removes `|C(U)| - 1` duplicate restrictions per cell.
The child control nets are `4 x 4` or `4 x 2` for the admitted carriers, so
their storage is bounded by sixteen control points and fits a fixed-size
stack buffer; the per-call heap allocation is not part of the predicate.

Proof. `control_range` is a deterministic min/max over exact control
points; reuse returns the same `f64` values. The rational channel divides
the same numerator by the same certified positive weight. The net bound is
the carrier arity of the admitted spline rows. QED.

## Soundness and cost model

Soundness is unchanged: the same one-sided `Sep` predicate is consulted,
on fewer restriction pairs, and `C(U)` is a certified candidate cover
(Definition 2.1) at every node. A "may intersect" answer is unchanged in
kind. The frontier is a work schedule, never a predicate change, so every
cover, witness verdict and flux bracket is bit-identical to the full scan.

The measured cost model (Phase 1 stage table) decomposes the baseline as
`ranges_separate` 157.8 s over 29,526,022 calls, 99.4 percent of it
`control_range` net restriction under ~21,531 `is_clear` calls scanning the
full opposing set. The frontier replaces the per-cell m-scan with
`|C(U)|`, and Corollary 3.1 removes the descendant re-probes; the
allocation law of Lemma 5 removes the repeated `p`-side restriction. The
falsifying counter is `ranges_separate_calls`: a value above five million
means the frontier failed fitness.
