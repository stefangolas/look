# Stall review — 2026-10-31 (tripwire: 5 landed packets since the row last reached a new stage)

Written per ORCHESTRATOR "Directive: build first, certify as coverage", rule 3.
**No packet on the G line is dispatched until the owner answers (d).**

## (a) What is stuck, and since when

f1/monocoque, `skin - cavity`, first unpassed stage **R4 (classify)**. The row
first reached R4 on **2026-10-30** (G-2D, merge 8814542f). Since then:

| packet | landed | row delta | what it did |
|---|---|---|---|
| GM-1 | 10-30 | none | geometry map; R4 refusal attributed (R4-b adjacency across arcs, R4-a seeds) |
| G-3A | 10-31 | none | R4 by T3 propagation; refusal moved to an island = R3 incidence defect |
| G-3B | 10-31 | R4 -> R3 (a new checker exposed G-2D's R3 pass as unsound) | R3 identity/incidence contract; unpaired 584 -> 53 |
| G-3C | 10-31 | none (R3) | boundary-seed conformity; unpaired 53 -> 16; exposed 259 silently dropped slits |
| G-3C2 | 10-31 | R3 -> R4 | single-point DCEL arrangement; unpaired 16 -> 0; slits 259 -> 158 |

The row is at the same stage it reached on 10-30. What has changed is that R3
now passes the checked identity and incidence contract (`foreign_ids=0
unpaired_cells=0`). G-2D's R3 pass did not. The gap metric moved every packet
(1366 foreign ids -> 0; 584 unpaired -> 0), and each packet was one small
proved fix. This is not the October certification grind: every packet was
construction work. It is still 5 packets without a new stage, and the
§16.3 4-packet render budget was spent at G-2.

## The new refusal (measured, G-3C2 L3)

`R4-classify: fragments 3993 and 3992: T3 cycle conflict across trace 1-cell
(4611686018427387983, 5764607523185229825)`. Per spec §19.3, a cycle conflict
falsifies one of A1 / A2' / A3 in the data.

Same run: **158 slits remain**, 79 on leaf 1 face 140 and 79 on face 153.
Each is a trace chain of ~0.5-unit march steps that the face walk retraces out
and back, so the arc **dangles inside the face**: it does not separate the
face. Identical counts on two faces suggest one feature and its mirror image.

**Hypothesis H-17 (unmeasured):** the conflict pair 3992/3993 lies on leaf 1
face 140 or 153. A dangling trace arc puts one fragment on both sides of a
trace 1-cell (A2' fails). Propagation then reaches it with both parities.
*Falsifier:* print `(leaf, face)` for fragments 3992/3993 and the dangling
chain's free end (where it stops, and how far it is from the face boundary).

## (b) What OCCT does at this spot

- **Splitting:** BOPAlgo_PaveFiller splits section edges with one shared vertex
  per intersection (pave blocks, tolerance-grown vertices). G-3C2 brought this
  kernel to the same model. BOPAlgo_BuilderFace builds split faces from closed
  loops only. A hanging section edge does not split the face; it is dropped or
  kept as an INTERNAL edge.
- **Classification:** OCCT does not propagate parity. Each split face is
  classified on its own: a point inside it is tested against the other solid
  (BRepClass3d_SolidClassifier, a float ray or point test). A dangling edge
  therefore cannot create a contradiction. At worst one split face is
  misclassified.

## (c) Would the graded path move the row, and at what cost

Two options. Both stay inside §16:

1. **Close the trace (the honest fix).** March each dangling chain's free end
   on, using G-2B's marcher, until it reaches the face boundary or another
   arc. Then the arc separates the face and A2' holds. Cost: one packet, plus
   one probe line in the same packet (H-17's falsifier first). Risk: if the
   chain stops because the contact turns tangent there, this becomes G-5
   (TAN-SNAP) territory, a larger packet.
2. **OCCT-style fallback (FloatDecided).** When propagation conflicts inside
   a component, classify that component's fragments one by one with a float
   point-in-solid test against the partner leaf, graded FloatDecided. Cost:
   one packet. It moves the row past R4 even if the trace stays open. Risk:
   a fragment that genuinely straddles in and out, because the cut is
   incomplete there, is classified whole: a wrong-solid sliver on two
   faces, visible against REF-1's volume (608993432.7).

Recommendation: one packet that (i) measures H-17, (ii) closes the dangling
chains by marching, and (iii) if any conflict remains, falls back to option 2
for that component only, with the grade recorded and the fragments listed.
After R4 come R5/R6 (assembly) and the faceted render, which is G-3D. A
realistic estimate is 2–3 packets to the faceted cut, if R6 does not expose a
new defect class.

## Owner answer (2026-10-31, in session)

"It can't hurt to measure the underlying geometry and think broadly about the
different possibilities. Do what you think is best." The owner asked whether
the misclassification risk has good epistemics. It does not yet: R6 closure
probably catches a straddling fragment, but that is unproven; REF-1 volume
misses slivers; and the at-risk area is unmeasured. Decision taken:
**measurement first** (GM-3, a survey: geometry at the conflict + the
possibility space + the at-risk bound). Option 2 (the point-in-solid fallback)
stays OPEN until GM-3 bounds what it could get wrong. The "march on" fix is
not assumed: G-2C's partner-continuation attempt was held for lassos, so the
stop reason decides the fix.

## (d) The owner's decision (original questions)

1. Authorize the next packet on the G line (recommended: the combined
   probe + close-trace + graded-fallback packet above), or redirect.
2. Is option 2 (a FloatDecided point-in-solid fallback for conflicting
   components) acceptable on the construction path? Its wrong-solid risk is
   bounded by the REF-1 volume check.
3. Reset the render budget: §16.3's 4 packets are spent. Proposed new budget:
   faceted cut within 3 more packets; if not, stop and run another review.
