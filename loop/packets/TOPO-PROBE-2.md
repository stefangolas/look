# WORK PACKET TOPO-PROBE-2 — the curvature-suspect discriminator on the residual hard pairs

## Context

TOPO-GATE-1 is wired and measured (loop/results/TOPO-GATE-1-ACCEPT.json): 12 of the
18 monocoque hard pairs now close at the recursive gate in <= 3.4 s, but the gate
still emits 6 R leaves on 4 pairs (105: 2, 108: 1, 144: 1, 147: 2; Tangential face
outcomes at depth <= 3), and pairs 89/119 were never consulted by the gate at all
(`gate_census candidate=89 nodes=0`) while burning 69-126 s in the dovetail with
ZERO float proposals. The probe CSVs (probe_out/2026-09-23/p1_*.csv) show the
suspect signature: |grad q| is O(100) everywhere it exists, but the Hessian
eigenvalues of q span 1e12..1e21 WITH NaNs (pair 105: median 3.7e19 max NaN;
108: max 2.3e21; 89: max 3.6e21). No monocoque panel has geometric curvature
anywhere near 1e20. Leading hypothesis: the 1e19..1e22 numbers are a
PARAMETERIZATION ARTIFACT (near-coincident knot spans, C0/C1 knots with one-sided
D2, or rational weights near 0) or an EVALUATOR BUG - not a property of the
surface. One mechanism would explain all three symptoms: 0/33480 float Newton
convergences, the 2-13% partner-solve rate, and Bernstein hulls containing 0 at
every practical box size (Kantorovich basin ~ 1/(beta*L) collapses).

THIS IS A MEASUREMENT TASK. Do not change any production verdict, numeric result,
or control flow. The probe DISCRIMINATES; the fix is booked later, scoped by the
verdict.

THEORY OF RECORD: `docs/RECURSIVE_TOPOLOGY_SPEC.md` (owner draft, committed). Its
section 8 defines this probe's decision tree and its section 1 the exact cleared
control net $g_{ijkl}=w_{ij}w'_{kl}(P_{ij}-Q_{kl})$ from which the constants
$L_0,L_1,\hat J,L_\tau$ and the certificate radius $r^*$ are computed WITHOUT any
evaluator. Its E2 remark argues analytically that near-zero weights CANNOT be the
1e21 source (first derivatives would scale $W^{-2}$; observed grad q is O(100)) -
so D2's weight dump is demoted to a one-line confirmation.

## Probe pairs (MEASURED substrate - one per distinct class, mirrors are free but optional)

- 105 (R-leaf class, both leaves refused; mirror 147)
- 108 (R-leaf class, one of two leaves certified; mirror 144)
- 89 (gate NEVER consulted class; mirror 119)
- CONTROL: 0 (fast pair, seed wall ~30 ms) and 85 (certified in production) -
  the FD method and the dump must look healthy on these.

Reuse the pair-id -> (index_a, index_b) mechanism from TOPO-PROBE-1
(`candidate_pairs_visited`, pairs.csv in probe_out/2026-09-23/).

## Hard constraints (carried from TOPO-PROBE-1)

1. All production-file instrumentation sits behind the env var `TOPO_PROBE=1`
   (one flag, process-global atomic, checked once at entry). Flag off = behavior
   exactly as before, evidenced by the scoped suites staying green.
2. Probe computations run in a separate probe entry point; never feed back into
   the pipeline. No new geometric primitives where landed ones exist.
3. Determinism: canonical pair order, sorted outputs, no wall clock in computed
   quantities. Every script print ASCII (cp1252 console). Long runs (>2 min)
   launched from a script FILE, detached, polled from a log. cargo via the
   cargoq shim only.
4. If any single probe step exceeds 60 s on a pair, cap it, record `capped`,
   move on. The whole probe should finish well under 30 minutes.

## D1 — FD vs analytic second derivatives (THE evaluator-bug discriminator; run FIRST)

For each probe pair, at the 16 grid points nearest the sign-change/near-contact
region of q (P1 method, probe_out/2026-09-23 definitions):
- Analytic: `patch_hessian` second partials d_i d_j X_A, d_i d_j X_B, and the
  assembled D2q (PROBE-1 definition s Definitions, unchanged).
- Finite-difference: central differences of `patch_derivative_u/v` with step
  h in {1e-3, 1e-4, 1e-5} * (parametric span), Richardson-extrapolated; also
  first-derivative FD vs analytic as the control.
- Record per point: rel error (FD vs analytic) for d_uu, d_uv, d_vv per patch;
  analytic value; FD value; NaN flags. Also record any grid point where the
  analytic evaluator returns NaN (coordinate + which quantity).
- CONTROL pairs must agree (rel err < 1e-6 at h=1e-4 scale) or the FD method
  itself is invalid - say so and stop D1.
- VERDICT per pair: `agree` (rel err < 1e-4), `disagree` (bounded rel err
  >= 1e-4), `nan` (evaluator non-finite), or `one-sided-jump` (FD straddling a
  parametric line shows a sign flip / order jump consistent with a C0/C1 knot).

## D2 — carrier and span dump (demoted: weights ruled out analytically by E2's remark)

For the A and B patches of each probe pair:
- Join pair id -> patch indices (pairs.csv). Identify the CONSTRUCTING carrier
  of each patch in the tree (which bd_bridge arm built it: loft/lathe/extrude/
  Boolean output; cite file:line). Record the carrier kind and the source
  surface kind.
- Confirm the weight regime in ONE line per patch (min weight; the E2 remark
  predicts O(1) - record and move on).
- State how the tensor-Bernstein patch was produced (per-span Bezier extraction
  vs whole-spline treatment; cite the conversion site file:line). Dump the
  control-point spacing of each probe patch (min adjacent control-point
  distance, per axis) as the span proxy.
- One row per patch in `d2_carriers.csv`; the verdict column names the suspect
  mechanism per patch: `tiny-span`, `high-multiplicity`, `none-visible`
  (`near-zero-weight` expected absent; record it only if actually observed).

## D3 — r* vs give-up depth, TWO ways (the closed-form radius ladder)

Way 1 (evaluator-based, the suspect numbers): as originally specified - at the
near-contact points compute ||tau*||, ||J||, L = ||D2F|| from the evaluator,
then r* = ||tau*||^2 / (C*L*||J||), C = 10 (sensitivity for C in {3, 10, 30}),
and compare against the gate's give-up widths (depth <= 3, smallest-width bits
4598175219545276416 ~ 0.457) and the depth at which width = r* would be reached.

Way 2 (CONTROL-NET, the spec's section-8 instrument - this is the decisive one):
build the exact cleared control net g_ijkl = w_ij w'_kl (P_ij - Q_kl) per E2(4)
for each probe pair (no evaluator, no division); read off L_0, L_1, J-hat, L_tau
(E3/E3' definitions); take tau_min and sigma_3 at the probe's sign-change points
(minSV ~ 56 already measured); compute r* = min(tau_min/(3 L_tau),
min(sigma_3,1)/(20 L_1)) and the Theorem-C leaf-count estimate for both the
evaluator scale and the control-net scale. Record both columns side by side in
`d3_rstar.csv` with the verdict per point: `certifiable-at-gate-depth`,
`needs-depth-N`, or `unreachable` - separately for each way, plus the branch
verdict: `evaluator-bug` (way-2 sane, way-1 insane), `control-data-degenerate`
(both insane), or `sane` (both agree).

## D5 — float Newton on E4 derivatives (the proposal-arm revival test)

At the same near-contact points, form the 4-D system on the CLEARED map G
(F = 0 and one direction equation) and run the production float Newton
(contracted to the probe, ~20 iterations, production step/tolerance constants)
with derivatives taken from E4 control-net finite differences of G instead of
`patch_hessian`. Record converged yes/no per start point and the residual
trajectory. Compare against the landed evaluator's 0/33480 baseline. Verdict
per pair: `revived` (converges from >= 1 of the starts) or `still-dead`. If
revived, record the basin radius estimate (largest h in {1e-2..1e-8} that
converges). This decides spec section-8 item 7 independently of the gate.

## D4 — routing provenance for the gate-skipped pairs (diagnostic only)

Behind `TOPO_PROBE=1`, at the point where each candidate pair's seed leaves are
handled, log ONE line per leaf: candidate id, leaf id, which consumer handled it
(`recursive_gate_partition` / first-order path / straight-to-dovetail) and the
reason (branch site file:line). One production census-recipe run (f1/monocoque,
ceiling 300 s - the 89/119 leaves burn ~90 s each; do not wait for the full row)
produces d4_routing.csv. Totality is a later packet; this only RECORDS.

## Deliverables

Write to `probe_out/<date>/` and COMMIT the directory:
- d1_<pairid>.csv, d2_carriers.csv, d3_rstar.csv, d4_routing.csv,
  d5_newton.csv (raw data)
- REPORT.md containing:
  1. V1 first: does the analytic second-derivative evaluator agree with FD on
     the controls and disagree (or NaN) on the residual pairs?
  2. V2: what is the suspect mechanism per probe patch (D2), with citations.
  3. V3: the r* table BOTH WAYS (evaluator and control-net) - is the
     certificate reachable at sane gate depths once the suspect scale is
     removed (recompute r* with per-span-normalized derivatives as the
     what-if column)? The branch verdict per distinct class:
     `evaluator-bug` / `control-data-degenerate` / `sane` / `dodge-failure`.
  4. V4: which path owns 89/119's leaves (D4), cited.
  5. V5: does E4-derivative Newton revive the proposal arm (D5), with the
     basin-radius estimate if revived.
  6. The BRANCH VERDICT per distinct class (105-class, 108-class, 89-class)
     with the numbers that decide it. No fix proposals.
- Anomalies section: anything contradicting the stated counters (e.g. a
  probe pair's gate census differing from TOPO-GATE-1-ACCEPT.json).

## Pre-made judgements

1. FD step h is relative to the LOCAL parametric span (control-point spacing),
   not the unit domain - the whole point is to probe inside the suspect scale.
2. The FD-vs-analytic test fixture (synthetic bicubic Bezier patch with known
   analytic D2) lives in the new test file and validates the FD method itself.
3. Reuse `patch_range`, `patch_hessian`, `patch_derivative_u/v`, `normal_interval`,
   `householder_complement`, `contract_square4`, `certify_square4`, `krawczyk4`
   at their landed sites; the PROBE-1 citation corrections apply (verified then
   at HEAD; re-verify before citing).
4. The probe harness mechanism follows the landed PROBE-1 pattern (probe entry +
   ignored test reader, `#[path]` spine); record the choice in RESULT.json notes.
5. No unwrap/expect/panic on any new path (H-1); float-comparison assertions in
   the new test file need the same-line `// H-3` opt-out.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked --lib`
   green (the PROBE-1-era all-targets resource caveat applies; every named test
   target must compile and run).
2. Scoped suites green: `cargo test -p truck123d --locked --test lp_topo3_ledger
   --test lp_topo5_subdiv --test lp_topo_local_m12 --test lp_topo_probe1`
   (flag-off behavior evidence) plus the new `lp_topo_probe2`.
3. probe_out/<date>/ committed with all CSVs + REPORT.md; D1 result recorded at
   the top of REPORT.md (it gates the interpretation of everything else).
4. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-PROBE-2
contract:    [TOPO-PROBE-2]
class:       measurement
crates:      [truck123d]
needs:       []
depends_on:  [TOPO-PROBE-1, TOPO-GATE-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/probe_tub.rs
  - truck123d/tests/lp_topo_probe2.rs
  - probe_out/
  - .gitignore
read_allow:
  - probe_out/2026-09-23/
  - loop/results/TOPO-GATE-1-ACCEPT.json
  - docs/RECURSIVE_TOPOLOGY_SPEC.md
  - docs/RECURSIVE_CERTIFIED_GATE_SPEC.md
  - docs/TOPO_LOCAL_THEORY_M2.md
  - docs/DIAGNOSTICS.md
tests_required: [truck123d/tests/lp_topo_probe2.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn patch_hessian' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn patch_range' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn recursive_gate_partition' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn recursive_certified_gate' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn candidate_pairs_visited' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn householder_complement' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A7, min: 1, cmd: "grep -cE '#\\[path' truck123d/tests/lp_topo_probe1.rs"}
  - {id: A8, min: 1, cmd: "grep -cE 'TOPO-GATE-1-ACCEPT' loop/results/TOPO-GATE-1-ACCEPT.json"}
budget:      {turns: 30, ctx_tokens: 110000}
```
