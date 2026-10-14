# WORK PACKET RZ-22a — leaves: analytic, lathe, prism, member, fillet (merged: RZ-22a/b/c/e)

Status: **READY** (authored 2026-10-14; Wave 2; **compressed 2026-10-14** —
absorbs RZ-22b/c/e, SUPERSEDED). Base: RZ-12's merge.

```yaml
id: RZ-22a
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/realize/leaf/analytic.rs
  - truck123d/src/realize/leaf/lathe.rs
  - truck123d/src/realize/leaf/prism.rs
  - truck123d/src/realize/leaf/member.rs
  - truck123d/src/realize/leaf/fillet.rs
links: [R1-leaf]
target_level: 1
```

## Task

`build_leaf` + `check_leaf` for ALL recipe families except Loft (T0/T1,
spec §4/§5) — nine recipes across five files:

- **Analytic** (Box, Cylinder, Cone, Sphere, Torus): K authored with the
  shared-edge discipline — every shared edge's geometry constructed ONCE
  and referenced by both faces (D7 identity, not tolerance). Reuse truck's
  primitive constructors; the packet's value is the identity discipline +
  the checker they lack.
- **Lathe / SectionLathe**: profile ring segments revolved into bands;
  adjacency AUTHORED (D3 — the anti-τ_col; `stitch.rs`'s 0.1 mm interning
  is exactly what this replaces, E6). The revolution seam is one edge
  shared by both end-face copies. Axis-contact degenerate caps: part of K
  or typed refusal — EXPLICIT, never welded.
- **Prism / SectionPrism / TrimPrism**: caps from section curves; trim is
  an authored boundary; keep the prism conics' rational-fallback carrier
  data (RZ-40's Carrier classifies it later).
- **Member, Filleted**: the fillet's blend patches are part of the leaf's
  authored K; a radius that swallows an adjacent face refuses typed.

`check_leaf` (one checker, all families): closed, oriented, Euler char =
χ(K), signed volume > 0, membership agrees with the recipe's own
membership at N points; per-edge consistency certificate (both
referencing faces agree on edge geometry IDENTITY, not coordinates).

Placement via the det-sign-aware transform (RZ-20's T1 finding governs
where the flip lives).

## Five sections (compact)

1. **Claim.** Every non-loft recipe family realizes to a checked closed
   solid with authored topology and zero tolerance interning.
2. **Chain.** L1 K authored per family -> L2 patches consistent -> L3
   check_leaf green -> L4 the V1 oracle at leaf level.
3. **Observables.** check_leaf verdicts per family; grep: no distance-
   based interning in the five files; oracle agreement counts.
4. **Outcome table.** (a) all green -> RZ-22d (loft) is the only R1 gap.
   (b) a family fails T0(a)/(b) -> the recipe's authored adjacency is
   wrong; the failure names the edge; file against extraction, never heal
   (D9). (c) fails T0(c) regularity -> `LeafPatchIrregular`'s subject
   (D4); the certifier gap is a separate packet. (d) a family needs
   geometry outside the recipe vocabulary -> STOP, name it.
5. **Real-data run.** Corpus fixtures per family + the RZ-00 mono fixtures
   where they are lathe-family.

## Done-when / traps

fmt/check/tests `-j 2` shim; per-family fixtures green (closed forms
bound the intervals — H-3 same-line opt-outs); battery at the Wave-2 exit
orchestrator gate (this packet is Tier B scoped: fmt + check + own tests +
check_leaf, full battery at the wave boundary per the compression policy).
G9: each file ≤ 1,500 lines. H-1 on new modules.

## Stop conditions

- A legitimate parameterization fails T0(a) (degenerate apex etc.) -> the
  case is EXPLICIT in K or refuses typed; if neither is expressible,
  STOP, name the parameters (D4 scope).
- An open profile cannot close a ring -> typed refusal; closing it would
  be healing (D9 forbids) -> STOP.
