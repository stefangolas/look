# The never-seen coverage inventory — what we don't know, persisted

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

*Written 2026-10-06 (session 71, HEAD `b5ba03c8`). Source: the
CARRIER_COVERAGE_MATRIX.md §1b/§3 audit crossed with the session-70
corpus map (54/54 rows, every observed refusal class named). This file
is the durable roadmap for the gaps that NO corpus row exercises; STATE.md
points here but gets rewritten every session — this file does not rot
with it. Update it when an item converts to a packet.*

## Why this file exists

The corpus is F1/hypercar/falcon-authored: spline-loft-heavy,
unit-weight, low-depth, degenerate-poor *by construction*. The
program's coverage claim ("every input either computes exactly or
refuses typed") is currently true for the OBSERVED sub-box and unknown
outside it. The serde vocabulary prevents silence everywhere, but
three carriers are not even known to be correct-or-guarded — the only
place a wrong answer can currently hide. The items below convert the
unknowns to typed cells, cheapest-risk-first.

## The inventory (sized 2026-10-06, priorities in order)

### P1 — the three unaudited carriers (survey packets, ~a day total)

SectionPrism, Member, SectionLathe-per-class (matrix §1b "UNAUDITED").
No row exercises their exactness coverage. Survey class: read the code
path, verify the exactness claim, produce a typed classification
(exact / unshipped / guarded / defective). Read-only write sets, fill
idle slots. **The tail is the reason they rank first**: an audit
finding "defective" means a wrong-facts cell, and the fix is unbounded
until known. Booked names from the matrix: LP-SECTION-PRISM-1,
LP-MEMBER-COVERAGE-1 (+ a SectionLathe per-class addendum).

### P2 — the degenerate-input census (survey + fixture kit, 1-2 packets, days)

The fan cap (register 4b, 2 suspension rows) is the one OBSERVED
instance of an entire unobserved class: collapsed stations, zero-area
sections, seam coincidences, degenerate control nets. One packet
generates the degenerate families per carrier, records typed behavior,
classifies (~300-600 LOC of fixtures). Converts the whole class to
"typed-guarded" in one sweep instead of one incident at a time. Matrix
§4 item 8's generalization, never run.

### P3 — Fillet x carrier interaction (audit + fixtures, ~1 packet, half-day)

Blend-profile certificates landed (AUTHOR-EXT-FILLET-HALO); the
composition of fillet profiles with boolean operands' exact facts is
unaudited. ~200-500 LOC of composition fixtures + the audit read.
Same defect-tail caveat as P1.

### P4 — loft correspondence UN_SHIPPED cells (wiring, ~2 packets, days)

Mixed-station ellipse and spline lofts: the landed algebra covers them
(the trig-atom engine, the MATCH-1/2 common substation), the wiring
does not — any future row refuses typed. Precedent LOFT-SPLINE-STATIONS
(~300-500 LOC, first-try landing). Rational-mixed stations are blocked
behind the rational-flux program (below), not counted separately.

### P5 — composition depth >1 (a decision, then 0 LOC or ~1 day)

Seen once as `BooleanResultOperand` (hypercar/aero). Owner call:
declare the boundary (update register/SKIPS, zero code) or flatten
depth>1 compositions in the door (~100-300 LOC). Nothing in between.

### P6 — rational prism profiles (new math, ZERO demand — optionally never)

Exact Green moments for rational profile edges. The RI1 substrate
(reciprocal Green enclosures, boundary operators) landed, so realistically
400-800 LOC, 1-2 packets — but no row needs it and none is forecast to.
Do not book until a row or external user hits the guard.

## The open class boundary (not "never-seen" but still open)

**Rational-weight patch flux** (register gap 1, matrix Boolean x
Rational): the ONE theory-adjacent cell. The corpus is unit-weight so
nothing exercises it, but it is the difference between "booleans of
unit-weight polynomial patches" and "booleans of patches, period."
The curve-flux rational case (Gauss-Legendre in ball arithmetic) is
the landed plan-7 follow-on; the gap register names it s1. Deliberately
unpacketized while the corpus stays unit-weight — revisit on demand.

## The standing non-coverage items (tracked elsewhere, listed for completeness)

- **External validation at scale**: ~6 rows vs converged-OCC at
  1e-8..1e-10 as of 10/6. "Constructs" = "the certificate chain says
  so" until the oracle sweep runs at volume. Orchestrator script work.
- **The kind-3 (genuine rank-2) tangential residual**: build-or-bound
  owner decision still owed (session-67-era).
- **engine_prototype**: the one genuine divergence with no attribution
  beyond "composite-oracle defect" (composite oracle records volume 0
  on two of three composites — oracle suspect, not kernel).
- **The serial-scheduler parallelization** (leveled-batch, deterministic
  fold): identified 10/6 from the timing work; Amdahl-gated behind the
  post-bridge read. ~300-600 LOC + a soundness argument for the global
  bracket acceptance under reordering.

## The accounting

~8-12 packets; 5 are hours-scale surveys; 1-2 weeks of loop time,
mostly parallelizable. After P1-P5 run, the coverage claim becomes
UNCONDITIONAL for the recorded vocabulary: compute exactly or refuse
typed, with the only remaining wrong-answer risk being whatever P1's
audits surface. The honest remaining limits are then: rational-weight
operands (a class boundary, on demand), verified-at-volume (oracle
sweep), and the wall (the perf program).
