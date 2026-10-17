# WORK PACKET RZ-40-shim — the Carrier trait, the generic R2 dispatch, and the impl skeletons

Status: **READY** (authored 2026-10-16; the RZ-40 split — see the amendment
history: 40+41a/b/c re-split for parallel dispatch). Base: RZ-30's merge.
`needs: [RZ-30]`.

```yaml
id: RZ-40-shim
class: design
crates: [truck-shapeops]
write_allow:
  - vendor/truck/truck-shapeops/src/boolean/nary.rs
  - vendor/truck/truck-shapeops/src/boolean/carrier_analytic.rs
  - vendor/truck/truck-shapeops/src/boolean/carrier_bspline.rs
  - vendor/truck/truck-shapeops/src/boolean/carrier_sweep.rs
links: [R2-contact]
target_level: 1
island: true
island_link: R2-contact
```

## Task

The contract-freeze packet for the carrier-generic wave (spec Wave 4). One
design, frozen before the three impl packets (RZ-40a/b/c) dispatch in
parallel against it:

1. **The `Carrier` trait**, exactly the spec 5 operations: `eval` /
   `jet` / `enclose` (certified range enclosure) / `invert` (returns a
   `ClaimVerdict` — uncertifiable refuses, never guesses) / `class` (for
   R2's residual-family dispatch only). One judgement is delegated to the
   worker, named here: the exact Rust signature set realizing those five
   operations over the RZ-29 seam types (`LeafSolid { digest, LeafBoundary }`,
   `Contacts`, the RZ-30 `IntersectionCover`) — the obligations above are
   frozen, the signatures are yours, and they are frozen the moment you
   commit. Record the signature rationale in RESULT.json notes.
2. **The generic R2 dispatch**: `nary_contact`'s surface-kind match becomes
   the trait dispatch point. The `CarrierClass` tag (RZ-29) maps to the
   carrier; a kind with no usable impl refuses
   `NotBuilt { link: "R2-contact" }` — same as today.
3. **Three honest impl skeletons**: `carrier_analytic.rs`,
   `carrier_bspline.rs`, `carrier_sweep.rs` each exist with the trait
   implemented as typed `NotBuilt` refusals (the walking-skeleton rule —
   the pipeline compiles end to end and names what is missing). RZ-40a/b/c
   fill these files; their write sets are exactly one file each.
4. **Contract-pinning tests**: a test that the five trait operations are
   pinned against the RZ-29 seam types (compile-time signatures); a test
   that a `NotBuilt` carrier refusal carries the link id; a test that the
   R2 dispatch refuses an unimplemented kind exactly as before (behavior
   preserved at level 1).

## Five sections (compact)

1. **Claim.** The carrier contract is frozen and tested; R2 dispatches
   through it with behavior identical to today (all three carriers
   NotBuilt-backed).
2. **Chain.** L1 trait + dispatch -> L2 skeletons compile as refusals ->
   L3 behavior-preservation tests green -> L4 the three impl packets
   dispatch in parallel against the frozen contract.
3. **Observables.** The pinning tests; `check.py --all` unchanged levels
   (this packet must NOT move any level — it is scaffolding).
4. **Outcome table.** (a) tests green, levels unchanged -> 40a/b/c
   dispatch. (b) a signature obligation cannot be realized over the RZ-29
   seam -> STOP, name the seam gap (that is SPEC_GAP class, the loop's
   most valuable output). (c) behavior preservation fails -> the dispatch
   point was misidentified; fix in packet, do not widen.
5. **Real-data run.** The existing RZ-00 fixtures through the untouched
   R1->R2 path (must refuse exactly as the census banked: R2-contact on
   mono/engine_cover).

## Done-when / traps

fmt/check/tests via the cargoq shim; G9 budget ~600 lines; the three
skeleton files count. Do NOT implement any carrier body — that is
40a/b/c's work and their write sets. Do not touch split/classify/assemble
(the de-branching is RZ-40's, after the impls land).

## House rules for this packet

- Every new module in this packet's write set carries
  `#![deny(clippy::unwrap_used)]` at the top of the file (H-1).
- Write `RESULT.json` AT THE WORKTREE ROOT (next to PACKET.md), after your
  final commit, with the commit SHA in it. Nowhere else.
