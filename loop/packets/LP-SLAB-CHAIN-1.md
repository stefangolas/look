# WORK PACKET LP-SLAB-CHAIN-1 - unclipped slab continuation + the pivot-a parametric exit seal (THEORY section 12, Lemma A/A' implementation)

Status: **READY** (authored 2026-10-04 at HEAD c3e736c8). Class: design
(the branch-completeness theorem's shippable core; THEORY section 12).
Evidence: the owner proof review - Lemma A (exit-composition) is true
once the seal is stated pivot-a parametric (Cert_a(B_phi x T_B), pivot =
the face axis, the carrying condition being M_a != 0, NOT rank DF = 3);
Lemma A' (lateral form) covers last slabs with pivot j != a; tangential
kinds 1-2 (grazes, isoparametric arcs) are LEAF-CLIPPING ARTIFACTS that
unclipped slabs dissolve; only rank < 3 (genuine tangency) is intrinsic.
The landed code already satisfies (S) (certify_slab_inner IS parametric
Krawczyk with pivot = the tangent direction) and (V) (enclosures are
box-valid by exact restriction); the leaf clipping is a CALLER choice in
continue_trace_leaf's domain parameter.

## Design (pre-made; the worker churns)

1. **Unclipped continuation.** A `continue_trace_chained` entry: the
   two-direction trace runs WITHOUT the leaf-box domain constraint -
   the slab chain follows the curve across leaf boundaries exactly as
   the projection-stage `continue_trace` already does, with the slab
   reach evaluated on the unclipped box ((V): the enclosures are
   box-valid by exact restriction; no re-restriction to the leaf).
   The landed leaf-scoped variant stays for the harness and remains
   byte-identical.
2. **The pivot-a parametric seal.** `bisect_exit_in`'s seal is RESTATED:
   on reaching face {x_a = c}, the bisection runs on x_a over the
   face-adjacent interval (not the arc parameter), producing
   Cert_a(B_phi x T_B) - B_phi the 3-box in the complement coordinates,
   T_B the pivot interval containing c - stated on the TraceExitSeed
   (domain carries the pivot-a form; a `pivot: usize` field names a).
   By Lemma A.1 this is the unique point of C on the face and a valid
   pivot-a certified root in the adjacent leaf.
3. **The chain.** The exit enclosure E roots the adjacent leaf's
   continuation WITHOUT re-running the E4 proposal or a fresh
   certify_direction_root (Lemma A.4/F2: E is literally the first slab
   of the next chain). A per-component bootstrap count: one E4 proposal
   + one certify_direction_root per connected component of C; the chain
   walk covers the branch. A component that closes (returns to a
   sealed slab) or exits the domain terminates per the landed rules.
4. **The soundness escalation, unchanged.** A zero cofactor tangent AT
   the certified root remains the loud `certified_root_cofactor_zero`
   marker (the whole route refuses; never papered over). Kind-3
   tangencies (rank < 3) remain the typed residual - the theorem covers
   D minus those boxes, and the die-hard characterization is the
   honest record.
5. **Scope guard.** The cover's per-cell classification is UNCHANGED in
   this packet (the (t) slab-contained leaf class is the follow-on once
   the chain is demonstrated). The projection-stage continue_trace is
   unchanged. Byte-identity: unarmed runs and leaf-scoped harness calls
   are bit-identical; the new path activates only via the chained
   entry.

## Cost model

The graze/isoparametric die-hard fixtures (tangential kinds 1-2) seal
with unclipped slabs: their pre-fix refusal was the leaf clip, not the
geometry. Falsifier: those fixtures' sealed-exit count goes from 0 to
>= 1 with the chained entry, and the per-component bootstrap count is
1 (not per-leaf).

## Pass criterion

Fixtures green (the graze fixtures seal; the chaining crosses leaf
boundaries without re-bootstrap; the soundness escalation fires on the
lying-certificate fixture) + determinism + the landed paths
byte-identical.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` does
   not block.
2. Fixtures in `tests/lp_slab_chain1.rs`: (i) the graze fixture (kind 1)
   seals via the unclipped chain (was unresolved); (ii) the chained
   trace crosses a leaf boundary and the continuation does not
   re-bootstrap (bootstrap count asserted 1 per component); (iii) the
   pivot-a seal states Cert_a(B_phi x T_B) with M_a sign-definite on
   B_phi (asserted via the landed minor computation); (iv) the
   lying-certificate fixture escalates `certified_root_cofactor_zero`;
   (v) the leaf-scoped harness path is byte-identical; (vi)
   determinism.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   Status exactly `"done"`. All cargo through the queue shim. RESULT at
   the WORKTREE ROOT.

```yaml
id:          LP-SLAB-CHAIN-1
contract:    [LP-SLAB-CHAIN-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-TRACE-EXIT-4]
write_allow:
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/tests/lp_slab_chain1.rs
  - probe_out/trace_exit4/
  - loop/results/LP-SLAB-CHAIN-1.json
read_allow:
  - docs/SEED_BOTTLENECK_THEORY.md
  - loop/results/CENSUS-LOFT-MATCH.json
tests_required: [truck123d/tests/lp_slab_chain1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn continue_trace_leaf_certified' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn certify_slab_inner' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'TraceExitSeed' truck123d/src/atlas/tangent_tube.rs"}
budget:      {turns: 24, ctx_tokens: 115000}
```
