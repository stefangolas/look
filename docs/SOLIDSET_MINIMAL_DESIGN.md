# SolidSet minimal design — Compound rows realize as N independent certified solids (track_rod's R0 unblock)

Status: DESIGN (2026-10-26, main session; the owner-rankable scope
question was posed and the minimal option chosen to move first —
see loop/STATE.md and the PZ-74-era roadmap discussion). Implementation
packet: RZ-76. Governing: docs/CSG_REALIZATION_BUILD_SPEC.md (the
realize pipeline), truck123d/src/realize/mod.rs (the R0 refusal site),
the TT-8 booking (docs/TRACE_TOPOLOGY_BUILD_SPEC.md — full assembly
semantics stay THERE; this design deliberately does not do them).

## 1. The failure, precisely

`track_rod_left` refuses at R0: its tree's top is a `Csg::Compound`
(members = several bodies: rod, rod-ends, joints), and
`realize::collect` (truck123d/src/realize/mod.rs) refuses Compound via
`not_built("R0-normalize")`. Every census shows the row refusing with
empty witnesses — no geometry statement licensed. The kernel has no
output representation for "more than one solid".

## 2. The minimal semantics (chosen)

**A Compound row realizes as N independent certified solids.** Each
member subtree runs the full landed pipeline (R1-R9) independently —
every certificate machinery already applies per member. The output is
a SolidSet: N realized members with their node identities.

- **Inter-member evidence: typed Unresolved, NAMED.** This design makes
  NO claim that members do not interpenetrate. The separation
  certificate (and, later, interface/joint semantics) is TT-8's —
  deliberately out of scope. The row's facts carry an explicit
  `inter_member_evidence: unresolved` field so no consumer can mistake
  the absence of a refusal for a separation proof.
- **No boolean across members.** Compound members are not fused, cut,
  or intersected with each other — the BoolFn composition question
  never arises. If a corpus row ever needs cross-member booleans, that
  is a different (fuller) design.
- **Emission**: the door emits N meshes/solids for the row (one per
  member), each satisfying the existing outcome self-checks
  (Solid::try_new, mesh != operand, bounds containment) INDEPENDENTLY.

## 3. What this deliberately does NOT do

- No inter-member separation/noninterference certificates (TT-8).
- No joint/interface semantics (TT-8; the RZ-60 shared-region question
  is likewise untouched).
- No change to single-solid rows: a Compound with one member behaves
  as today; every existing green row's witness is unchanged (I2).
- No pyd/door contract change beyond emitting N members where the row
  refuses today — a row that refused emits nothing, so N-member
  emission is additive, not breaking.

## 4. Invariants (each pinned by a test)

- **I1 — member equivalence**: each member's Realized is bit-identical
  to realizing that member's subtree standalone (the SolidSet path adds
  nothing per member). Pinned on a synthetic two-member tree.
- **I2 — no regression**: the analytic box row and every green lib row
  unchanged; the witness anchors hold.
- **I3 — the named gap**: the emitted facts carry the explicit
  unresolved inter-member field; a test pins its presence (the gap must
  be visible to consumers, not implicit).
- **I4 — deterministic order**: members are emitted in recorded tree
  order; two runs bitwise identical (G11 discipline).

## 5. Scope

Write set: `truck123d/src/realize/mod.rs` (collect + the Compound arm
+ SolidSet plumbing) and the door emission site it requires. The
pre-flight read (the packet's stage 1) verifies what the door walk
already does per node before any emission change is designed — the
diagnose-first discipline applies. Write-set disjoint from TT-6B
(loft.rs) and the whole vendor tree: NO vendor file is touched.

## 6. Risks

- The door walk may already handle per-node emission cleanly (then the
  packet is mostly collect + facts); or the row-level facts schema may
  assume one volume (then the facts gain a members list — additive).
- track_rod's members may individually hit OTHER frontiers (spline
  lofts etc.) — that is FINE and is the point: the R0 refusal stops
  masking the row's real frontier, whatever it is.
