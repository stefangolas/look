# WORK PACKET TOPO-PROBE-3 — the admission envelope probe (L4: where and why the row refuses)

Status: **READY (dependency-gated on TOPO-T3-P2-G1's landing; write sets clash)**.
Theory of record: `docs/RECURSIVE_TOPOLOGY_SPEC.md` (section 9: X2/X3 named) and
`docs/F1_HYPERCAR_GAP_REGISTER.md` section 1 (the rational-weight flux gap). The
measured context: every monocoque census since GATE-1 ends in the typed refusal
`E_UNSUPPORTED_ENVELOPE` (phase=admission, witness `uncertified_containment`,
carrier `spline_loft*spline_loft`), with `membership_us_total=0` — membership and
everything downstream has never executed on this row. The register's
classification axiom ("no open blocker is a solver-numerics problem") has never
been tested at this layer. P6-SPHERE recorded the tractability question:
production rel-tol 1e-4 refuses the free rational-crossing flux while 0.1 closes.

THIS IS A MEASUREMENT TASK. Do not change any production verdict, numeric
result, or control flow. The probe LOCATES and QUANTIFIES the admission gap;
the fix is booked later, scoped by the verdict.

## Probe rows

- `f1/monocoque` (the primary: the current refusal)
- `f1/nose` (the register's canonical CYLINDER+CYLINDER fastener-union class —
  the horizontal generality check; the register says 6 rows refuse at this gap)
- CONTROL: any row that ADMITS today (record from the corpus logs; if none
  completes, the nearest that gets furthest before refusing).

## Hard constraints (carried from PROBE-1/2)

1. All production-file instrumentation behind `TOPO_PROBE=1` (one flag,
   process-global atomic). Flag off = behavior byte-identical, evidenced by
   the scoped suites staying green.
2. Probe computations in a separate entry point; never feed back. No new
   geometric primitives where landed ones exist. Determinism: canonical
   order, no wall clock in computed quantities. ASCII prints; cargo via the
   cargoq shim; long runs detached from script FILEs; cap any step at 60 s
   per row and record `capped`.

## A1 — locate the refusal decision site (the instrument the last two refusals never had)

Behind `TOPO_PROBE=1`, at every site that can emit
`E_UNSUPPORTED_ENVELOPE`/`uncertified_containment` (and every predicate that
feeds it), log ONE line per firing: the site file:line, the verb/carrier, the
exact predicate that failed (containment test? envelope width? weight
positivity? tolerance comparison?), the witness values (gap, tolerance,
weight range, cell id, face ids). One instrumented run per probe row produces
a1_refusal_sites.csv. Cross-check the count against the door refusal payload.

## A2 — quantify the flux-tolerance tractability question on the real carriers

For the faces/cells the refusal names (and their patches):
- Which are rational (non-constant weights)? Min/max weight per patch.
- For each: the certified flux bound from the landed six-stage cascade
  (`certified_face_flux`) at rel-tol {1e-4, 1e-2, 1e-1} — which stages fire,
  which tail width results, and whether the envelope containment test would
  close at each tolerance. This is the P6-SPHERE 1e-4-vs-0.1 question on the
  monocoque's ACTUAL carriers, measured, not extrapolated.
- One row per face in `a2_flux_tolerances.csv`; verdict per face:
  `closes-at-1e-4` / `closes-at-1e-2` / `closes-at-1e-1` / `no-stage-closes`.

## A3 — membership first light (the dark module, instrumented)

Run the membership machinery (`cover_boxes`, CT-100 refinement, the M12
restricted route + cascade) directly on the refusal-adjacent cells with
LOOK_TRACE=1, bypassing admission via a probe-only entry (flag-gated, never
production): per cell, which predicate fails (exclusion / q_has_contact vs
classify_point / flux tail), the cell's gap/angle at centre (P1 method), and
the would-be certified count. This answers "what does downstream look like IF
admission passes" with zero production change. Output `a3_membership.csv`.

## A4 — the horizontal check (one fastener-union row through the same instruments)

`f1/nose` (or the first fastener-union row that dispatches) through A1+A2:
same refusal? same predicate? same carrier class? This is the generality
evidence for the L4 fix — whether one demonstration packet covers 6 rows or
one.

## Deliverables

Write to `probe_out/<date>/` and COMMIT the directory: a1_refusal_sites.csv,
a2_flux_tolerances.csv, a3_membership.csv, a4_nose_*.csv, REPORT.md containing:
1. The refusal decision site(s), cited file:line, with the exact failing
   predicate per probe row.
2. The tolerance table (A2) — does the gap close at any landed tolerance, and
   at which; is the blocker the carrier (no exact rational integrand) or the
   tolerance policy (the integrand exists, the bound is too wide)?
3. Membership first light (A3): what downstream would certify if admission
   passed — count and per-predicate failures.
4. The horizontal verdict (A4): same-gap-or-not for the fastener class.
5. The BRANCH VERDICT for the admission layer, one of:
   `representation-gap` (new carriers needed) / `tolerance-policy` (owner
   decision on rel-tol) / `wiring-gap` (the landed machinery suffices, a
   named admission path is missing) / `mixed`, with the numbers that decide
   it. No fix proposals.
6. Anomalies.

## Pre-made judgements

1. The probe bypasses admission ONLY behind the flag and only in the probe
   entry point — the production admission path is never edited.
2. Reuse `certified_face_flux`, `cover_boxes`, the census drivers, and the
   PROBE-1 P5 instrumentation pattern at their landed sites (re-verify cites
   at HEAD before use).
3. Tolerance sweep is read-only over the landed cascade — no re-tuning.
4. No unwrap/expect/panic on new paths (H-1); float assertions in the new
   test file need the same-line `// H-3` opt-out.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green; every named
   test target compiles and runs.
2. New suite `lp_topo_probe3` green (the flag-off evidence + the A2 method
   fixture on a synthetic rational pair with known flux).
3. Landed suites green scoped: lp_topo3_ledger, lp_topo5_subdiv,
   lp_topo_local_m12, lp_topo_probe1, lp_topo_probe2, lp_topo_s1_dodge,
   lp_topo_e4_float (flag-off behavior evidence).
4. probe_out/<date>/ committed with all CSVs + REPORT.md; A1's verdict at the
   top of REPORT.md.
5. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-PROBE-3
contract:    [TOPO-PROBE-3]
class:       measurement
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-T3-P2-G1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/probe_tub.rs
  - truck123d/tests/lp_topo_probe3.rs
  - probe_out/
  - .gitignore
read_allow:
  - probe_out/
  - loop/results/TOPO-GATE-1-ACCEPT.json
  - loop/results/TOPO-S1-DODGE-ACCEPT.json
  - loop/results/TOPO-E4-FLOATARM-ACCEPT.json
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
  - docs/F1_HYPERCAR_GAP_REGISTER.md
  - docs/TOPO_LOCAL_THEORY_M2.md
tests_required: [truck123d/tests/lp_topo_probe3.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'E_UNSUPPORTED_ENVELOPE' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn certified_face_flux' truck123d/src/atlas/flux_rational.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn cover_boxes' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn cell_flux_exact' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'rational-weight patch flux' docs/F1_HYPERCAR_GAP_REGISTER.md"}
  - {id: A6, min: 1, cmd: "grep -cE 'Theorem C' docs/RECURSIVE_TOPOLOGY_SPEC.md"}
  - {id: A7, min: 1, cmd: "grep -cE 'uncertified_containment' truck123d/src/marshal.rs"}
budget:      {turns: 30, ctx_tokens: 110000}
```
