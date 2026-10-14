# WORK PACKET RZ-22a — leaves: Box, Cylinder, Cone, Sphere, Torus

Status: **READY** (authored 2026-10-14; Wave 2). Base: RZ-13's merge.

```yaml
id: RZ-22a
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/realize/leaf/analytic.rs
links: [R1-leaf]
target_level: 1
```

## Task

`build_leaf` for the five analytic recipes (T0/T1): construct the cell
complex K (vertices, edges, faces with incidences/orientations), each
shared edge's geometry built ONCE and referenced by both adjacent faces
(D7 — identity, not tolerance), faces from the recipe's certified patches;
`check_leaf` per spec §5 (closed, oriented, Euler char = χ(K), signed
volume > 0, membership agrees with the recipe's analytic membership at N
sampled points). Placement applied via the det-sign-aware transform
(RZ-20's finding governs where the flip lives).

Primitives already have truck constructors — reuse them; the packet's
value is the shared-edge identity discipline and the checker, which the
current constructors do not provide.

## Done-when

fmt/check/tests `-j 2` shim; `check_leaf` green on all five recipes
(analytic ground truth: volume/bbox closed forms asserted within
certified intervals — H-3 same-line opt-outs); the V1 oracle at leaf
level: `inside(leaf, p) == recipe membership` on sampled points.

## Stop conditions

- A recipe's K cannot satisfy T0(a) (every edge incident to exactly two
  faces) for a legitimate parameterization (e.g. degenerate cone apex) ->
  STOP, name the parameters; that is a D4-scope fact (LeafComplexInvalid's
  intended subject), not a coding one.
