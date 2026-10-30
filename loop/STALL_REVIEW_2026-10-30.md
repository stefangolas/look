# Stall review — 2026-10-30 (tripwire: 4 landed packets, no row moved a stage)

Written per ORCHESTRATOR "Directive: build first, certify as coverage", rule 3.
No packet on the G line is dispatched until the owner answers the decision
at the bottom.

## What tripped

| packet | landed | row delta | what it produced |
|---|---|---|---|
| G-4 | 2026-10-28 | none | survey: 4 grown bodies hit the cut's class; 13 refuse alone (-> G-6) |
| G-1 | 2026-10-28 | none | grade plumbing (P2Grade on leaves/fragments; R3 accepts graded gaps) |
| G-2 | 2026-10-29 | none | float cover: exact NURBS, mesh SSI curves, model-space joins, chaining, float DCEL (3 attempts) |
| G-2B | 2026-10-30 | none | exact-intersection marcher from every dangling end |

f1/monocoque has been at R3 (skin − cavity: the cover is incomplete) since
~2026-10-21.

## Is this the October grind again? No — the gap metric is moving fast

The October stall was certification work whose metric did not touch
construction. This line's metric is the R3 gap itself, measured on the real
cut, and it is closing every packet:

| after | crossed faces excluded | crossed faces split | dangling curve ends |
|---|---|---|---|
| G-1 (Stage 0) | 176 | 0 | — |
| G-2 | 156 | 2 | 1021 (after chaining) |
| G-2B | **91** | **67** | **179** |

Every number is from the production path, 2x deterministic, and honest: the
3832 certified faces are untouched, every new leaf is FloatDecided with a
recorded residual (marched points within 8.8e-11 of both surfaces), and no
face is covered by a false whole-face leaf (that was rejected in G-2 attempt
2). The marcher stopped `Singular` zero times out of 1021: the cut is not
tangential where the mesh SSI broke, which rules out the expensive branch
(TAN-SNAP before the cut).

## What remains before R3 passes

**179 dangling ends on 91 faces, one known cause (H-16):** an arc on face A
leaves its partner face B and should continue against B's neighbour B' on
the same face A, where no arc exists yet. 215 marches stopped exactly there
(`PartnerDomain`). The fix is local to `float_march.rs`/`float_cover.rs`:
when a march leaves B through one of B's trim edges, continue marching on
(A, B') from that point. Estimated one packet (G-2C).

## Risks I can already see past R3

1. **8232 float leaves on 67 split faces (~123 per face).** Unexplained. If
   these are slivers from many near-coincident arc pieces, R4 (classify) and
   R6 (assemble) will choke on them. G-2C must report the leaf-size
   distribution, and merge collinear/overlapping arc pieces before the DCEL.
2. **R4–R6 are untested on float fragments of the whole cut.** G-2 attempt 2
   reached R4 once (on a wrong cover) and failed ClassificationParity. With
   a true cover this may pass or may expose the next gap.
3. **The 4-packet render budget (§16.3) is spent.** Realistic remaining to a
   render: G-2C (R3 passes) + G-3 (R4–R6, P1, render) + 1–2 amendments for
   whatever R4–R6 expose = **3–4 packets**, about 2–3 days at the current
   pace (G-2B took 35 minutes of worker time; adjudication is the slower
   part).

## Infrastructure cost in this window (fixed, recorded in STATE TRAPS)

~14 hours lost to: the cargoq timeout wedge (fixed 8f12ef65), the 72-minute
truck123d lib suite in worker done-whens, two slots overwriting each other's
builds in the shared target, and a `--help` that dispatched for real. None
was a kernel problem.

## Options

| option | cost | expected result |
|---|---|---|
| **A. Continue: G-2C (cross-pair march + arc dedup), then G-3** *(recommended)* | 1 packet to R3, ~3–4 to render | the gap closed 176 -> 91 in two packets with one well-understood remainder; the mechanism is proven (0 Singular) |
| B. Re-scope to a smaller row first (e.g. a single grown body against the cut) | 1–2 packets | an earlier first render, but on a less informative row |
| C. Revisit the OCCT question (BO-070 / OCC timing script) as a reference implementation | owner decision | an external Boolean to diff against; does not itself move our row |

**Recommendation: A**, with the tripwire re-armed at 2 packets: if G-2C does
not take the cut past R3, or G-3 does not reach a render or a named R4–R6
gap, stop again.

## Owner decision needed

Continue with A (G-2C, then G-3), or choose B/C.

## Owner answer (2026-10-30)

"Yeah whatever you think is best" -> option A. G-2C authored and dispatched;
tripwire re-armed at 2 packets (G-2C must pass R3; G-3 must reach a render or
a named R4-R6 gap).
