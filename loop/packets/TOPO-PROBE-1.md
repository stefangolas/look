# WORK PACKET TOPO-PROBE-1 — instrumentation probe on the tub-cut seed-stage pathology

## Context

The certified-volume Boolean for the monocoque tub cut (A = tub loft, 2924 bicubic
tensor-Bernstein patches; B = tool net, 747 patches after CT-201 retirement) spends
~90% of wall time reaching a sound typed refusal (`uncertified_containment`,
phase=admission). Measured on the quiet machine at merged HEAD
(loop/results/TOPOLOCAL-DIAG-silence-monocoque.json, wall 340.9 s): 18 of the 159
admitted candidate pairs take 11-197 s each and account for >99.8% of seed-stage
search cost; the other ~141 have a median of ~30 ms. On the 18 hard pairs the
hull-separation exclusion never fires (`hull_sep_never=159` over transversal pairs),
Krawczyk never closes, float Newton never converges (`face_newton_converged=0`).
Membership/integration then certifies 0 cells in the affected regions.

We do not know WHY. Hypotheses:
(a) transversal but ill-conditioned; (b) tangential contact (point or along a curve);
(c) near-coincident surfaces (rank-deficient over open sets); (d) fine geometry
(many isolated roots).

This probe classifies the 18 pairs, tests the preconditions of the proposed
"volume-first" route (Addendum B, Theorem B.3 / Corollary B.3c), separates search
artifact from intrinsic failure, attributes cost inside a pair, locates the
membership refusal's cause, checks a flux-formula correctness question, and
measures the false-negative rate of an early-refusal shortcut.

THIS IS A MEASUREMENT TASK. Do not change any production verdict, numeric result,
or control flow.

## Hard constraints

1. All production-file instrumentation sits behind the env var `TOPO_PROBE=1`
   (one flag, checked once at entry into a process-global). With the flag off the
   build behaves exactly as before - evidenced by the existing suites staying
   green (the owner has waived any bitwise-identity harness; do NOT build one).
   With the flag on, production verdicts are unchanged: timers and logs are
   side-channel only.
2. Probe computations (P1, P2, P3, P6) run in a separate probe entry point that
   reads the same patch data. They never feed back into the pipeline.
3. Determinism: iterate pairs in canonical pair-id order; write outputs sorted by
   pair id; no wall clock in any computed quantity except the P4 timers.
4. cargo goes through the cargoq shim (the `cargo` on PATH IS the queue shim;
   never invoke cargo by absolute path). Long runs (>2 min: the instrumented
   production run, the probe) are launched from a script FILE, detached, with
   output polled from a log - never foreground. Keep every script print ASCII
   (cp1252 console; the arrow-character trap).
5. Use existing primitives; do not write new ones where these exist. CORRECTED
   locations (the task's citations had drifted; these are verified at HEAD):
   - patch evaluation / derivatives / second partials: `patch_range`
     (bd_bridge.rs:11026), `patch_hessian` (bd_bridge.rs:18330)
   - normals: `normal_interval` (bd_bridge.rs:11257 -> now :11296)
   - frame completion: `householder_complement` (tangent_tube.rs:255, exact)
   - 2x2 Krawczyk pattern / 4-D Krawczyk: `contract_square4`
     (characteristic.rs:3841), `certify_square4` (characteristic.rs:4369),
     `krawczyk4` (characteristic.rs:4806)
   - STALE CITATION: `positive_definite` / `definiteness`
     ("tangency/hessian.rs:419/469") DO NOT EXIST in the tree. Not load-bearing:
     P1's eigenvalues of the symmetric 2x2 D2q are closed-form float math
     computed inline. Do not invent a new primitive for this.
6. Budget: the P1/P2/P3 probe on the 28 pairs (18 hard + 10 controls) should
   finish in under 30 minutes. If any single probe step exceeds 60 s on a pair,
   cap it, record `"capped"` in the CSV row, move on.

## Pair selection (MEASURED substrate - do not re-derive the hard set)

Pair id = the candidate index N in the census stream (`candidate=N` in the
`seed_diag` / `hull_sep_diag` lines, 0-based over the CT-200 candidate list from
`candidate_pairs_visited`). The mapping id -> (index_a, index_b) is deterministic:
re-run `candidate_pairs_visited` on the same patch nets in the probe and index the
returned vector.

- HARD = seed-stage wall > 5 s (measured, TOPOLOCAL-DIAG run 1):
  `78 (197.5s), 179 (186.5), 108 (183.4), 105 (182.7), 180 (166.4), 147 (164.7),
  77 (160.8), 144 (153.8), 181 (113.1), 76 (102.0), 178 (99.7), 145 (97.0),
  140 (97.0), 112 (95.1), 80 (92.8), 107 (88.0), 89 (21.2), 119 (11.0)`
  (18 pairs; ids with measured seed seconds).
- CONTROL = first 10 pair ids in canonical order with seed wall < 100 ms:
  `0, 3, 4, 5, 6, 8, 9, 10, 11, 12`.
- The 4 pairs that CERTIFIED in production: `85 (0.267s), 87 (0.037), 121 (0.055),
  123 (0.186)` - these are the false-negative controls for P7.
- The 74 pairs refused at transversality admission (233 candidates - 159 admitted):
  derive the id list in-probe by re-running the production admission margin
  (sigma over the 9x9 sample grid, the landed `sigma_min` + floor) per candidate
  and recording the refused ids. Cross-check: the count MUST be 74; if not, record
  the discrepancy in REPORT.md anomalies.
- If your instrumented production run produces a HARD set that differs from the
  18 above, record the anomaly and proceed with the observed set.

## Definitions (use exactly)

For a pair (A-patch X_A: [0,1]^2 -> R^3, B-patch X_B: [0,1]^2 -> R^3):
- n-bar = normalize(n_A(w_c) + eps*n_B(z_c)), where w_c = (0.5, 0.5), z_c is the
  partner of w_c (below), n_A and n_B are unit normals, and eps = +/-1 is chosen
  so that n_A . (eps n_B) > 0.
- e1, e2 complete n-bar to an orthonormal frame; P = the 2x3 matrix [e1^T; e2^T].
- Partner sigma(w): solve P(X_B(z) - X_A(w)) = 0 for z by float Newton, starting
  from the B-patch control point whose projection is closest. At most 20
  iterations; converged if the residual < 1e-12 * diag(bbox); record "no partner"
  if it fails or z not in [0,1]^2.
- q(w) = n-bar . (X_A(w) - X_B(sigma(w))))   (signed gap along n-bar)
- nu = n-bar - (n-bar^T D X_B)(P D X_B)^(-1) P, evaluated at z = sigma(w)
- Dsigma = (P D X_B)^(-1) P D X_A
- grad q = D X_A^T nu
- D2q_ij = nu . d_i d_j X_A - SUM_kl (nu . d_k d_l X_B)(Dsigma)_ki(Dsigma)_lj
- angle(w) = arccos(|n_A(w) . n_B(sigma(w))|)
- R (the column base) = P X_A(D) for the chart box D.

## P6 — flux-formula sanity (DO THIS FIRST, report immediately)

The design notes state V(A n B) = integral over dA of chi_B dPhi (a single term
over dA). The divergence theorem needs both the flux over dA inside B and the
flux over dB inside A. Check which one the code implements.

Test 1: A = unit cube [0,1]^3; B = box [0.5,2]x[-1,2]x[-1,2]. True V(A\B) = 0.5.
Test 2: A = unit cube; B = {(x,y,z): (x,y) in [-1,2]^2, -1 <= z <= h(x,y)} with h
a bicubic over [-1,2]^2 whose values on [0,1]^2 lie in [0.2, 0.8] (pick
non-trivial coefficients and record them in the report). True V(A n B) =
integral of h over [0,1]^2; compute it exactly by restricting h to [0,1]^2 and
averaging the Bernstein coefficients. V(A\B) = 1 - that.
Test 3 (conditional): if the kernel accepts rational patches, add a two-sphere
test - unit spheres with centres 1 apart, true lens volume 5*pi/12. Build the
sphere nets through the landed rational path (the lathe arm on a rational
semicircular profile, or direct rational VolumeRows - your choice, recorded).
If constructing the sphere net turns out to require new primitives or exceeds
roughly a fifth of the total probe effort, record `SKIPPED` with the reason and
move on. Rational patches are the monocoque's regime - this test matters more
than Tests 1-2.

Represent all faces as degree-elevated bicubic patches. Run
`certify_boolean_volume_impl` (bd_bridge.rs:19902) on both. Report the certified
brackets and whether they contain the true values. Also read the code path and
state, citing file:line, whether the dB-inside-A flux family is integrated
(the GlobalPatchTask construction at bd_bridge.rs:20264-20282 builds tasks for
BOTH families; verify and cite).

If a bracket misses the true value: STOP and report immediately. That is a
soundness bug and takes priority over everything else.

## P1 — geometry classification (float, all 28 pairs)

On a 32x32 uniform grid of the A-patch chart (cell centres), compute sigma, q,
angle, |grad q|, and the two eigenvalues lambda1 <= lambda2 of D2q (symmetric 2x2,
closed form). Per pair, report:
- fraction of grid points with a partner
- min |q|, and quantiles (0, 1, 10, 50%) of |q| and of the angle
- quantiles of |lambda1|/|lambda2| and of max(|lambda1|, |lambda2|)
- the number of sign changes of q between 4-neighbours (a proxy for the length of
  the zero curve)
- the area fraction (grid-point fraction x patch area) with |q| < tau_gap AND
  angle < tau_ang, for tau_gap in {1e-9, 1e-7, 1e-5} * diag(bbox(A)) and
  tau_ang in {1e-4, 1e-3, 1e-2} rad
- a provisional class:
  (c) near-coincident: a positive area fraction with small gap AND small angle,
      and both eigenvalues small
  (b) tangential: the angle -> 0 where q changes sign, either at isolated points
      (report as b-point) or along the sign-change set with |lambda1|/|lambda2|
      near 0 (report as b-parabolic)
  (a) transversal: where q changes sign, the angle is not small
  (d) fine: sign changes greater than about 50 on the 32x32 grid
State the thresholds used, and include raw per-pair CSVs so the classification
can be redone.

## P2 — preconditions of the volume-first route (interval, all 28 pairs + the 74 admission-refused pairs)

At whole-patch-pair level (D = [0,1]^2, Q = [0,1]^2), and if that fails, on 2x2
and 4x4 subdivisions of D (report the certified area fraction):
- W: parametric 2x2 Krawczyk on Phi(z; w) = P(X_B(z) - X_A(w)) over Q with w in D:
  K = zhat - Y*[Phi](zhat, D) + (I - Y*[P D X_B](Q))(Q - zhat);  W holds iff
  K is contained in the interior of Q. Take zhat = mid Q, and Y = inverse of the
  midpoint of [P D X_B](Q).
- W-prime: every matrix in [P D X_A](D) is non-singular (sufficient check:
  rho(|mid^-1| * rad) < 1).
- C1: the convex hull of the two restricted control nets is disjoint from the
  hulls of all OTHER patches of A and B (BVH query). If it fails, record whether
  every failing patch is edge-adjacent to X_A or X_B.
- eps_A, eps_B = sign(n . n-bar), certified constant over each sheet.
- E_pair (Corollary B.3c), with F(x) = (x - o)/3, o = centre of bbox(A),
  ||DF|| = 1/3:
  E_pair = area(R) * ( mag[|F|] * mag[|grad_p q|] + (1/3) * mag[|q|] *
           mag[sqrt(1+|grad h_B|^2)] ),
  where grad_p q = (P D X_A)^(-T) grad q is the plane gradient, and every
  enclosure is over the pair's D (or the sub-box).
- Report E_pair / beta_pair for beta_pair = eps_rel*|V(A)|/233, and also for
  beta_pair proportional to area(R). eps_rel is read from the production
  configuration (`BooleanVolumeOptions::default()`) and its value stated.
Report SUM(E_pair) over all 233 candidates against eps_rel*|V(A)|.

## P3 — search artifact vs intrinsic failure (4-D system, the 2 slowest HARD pairs)

For each of the 3 grid points from P1 with the smallest (|q| + angle) that have a
sign change of q nearby:
- form the 4-D point (w, sigma(w)), and centre boxes of relative radius
  r in {1e-2, 1e-3, ..., 1e-12} on it;
- run ONE Krawczyk step of the production system S_a = (F, a*tau*(J)) for each of
  the 24 canonical directions a;
- record the contraction ratio max_i rad(K_i)/rad(X_i) and the norm
  |||I - Y*D|||_inf, per radius and direction;
- also record the smallest singular value of the float 3x4 Jacobian J at the
  centre, and the magnitudes of the 3x3 minors of J.
Verdict per point: "certificate exists at radius r, direction a" if the
contraction ratio < 1 and K is inside int(X) for some (r, a); otherwise "no
certificate down to 1e-12".

## P4 — intra-pair cost attribution (production run with TOPO_PROBE=1, all 159 pairs)

Scoped timers, accumulated per pair on each thread and merged by pair id:
- hull-separation gate
- each of the 8 face solves: interval B&B nodes, float-Newton time and proposals,
  Krawczyk time
- loop-free prune
- dovetail, per direction: contraction time and steps; float Newton time,
  proposals and converged count; Krawczyk certifications attempted and succeeded;
  time
- total per pair
Report the per-phase share for the HARD pairs individually and in aggregate, and
for CONTROL in aggregate. One instrumented production run (the census-recipe
f1/monocoque run, ceiling 600 s) produces all of P4, P5, P7.

## P5 — membership refusal cause (production run, TOPO_PROBE=1)

In cover_boxes (bd_bridge.rs:15246) and the CT-100 refinement, for every cell
left uncertified at the end, log: A-patch id; cell chart box; which predicate
failed (exclusion / q_has_contact vs classify_point); the nearest B patch id;
float distance and angle at the cell centre (P1 method against that B patch).
Report:
- the fraction of uncertified cell area lying in HARD-pair regions
- the gap/angle distribution of uncertified cells vs certified ones
- whether uncertified cells coincide with the P1 small-gap regions (overlap
  fraction)
NOTE: the open code question "where exactly does the cover walk refuse" is
ANSWERED by this instrumentation as a side effect - keep the failed-predicate
field honest (which predicate failed, at which site).

## P7 — early-refusal false-negative curve (production run, all 159 pairs)

At dovetail entry, log per pair: the smallest singular value of the mid 3x4
Jacobian over the leaf (sampled at the 8^4 scoring grid: min and median); P2's
E_pair and W/C1 results; and the final outcome (certified / refused) with seed
time. Report, for thresholds on each witness: the number of HARD pairs caught,
and the number of pairs that certified in production and would have been refused
(false negatives).

## Deliverables

Write to `probe_out/<date>/` and COMMIT the directory (if .gitignore blocks it,
add an exception line to .gitignore):
- p1_<pairid>.csv, p2.csv, p3.csv, p4.csv, p5.csv, p7.csv (raw data)
- REPORT.md, containing:
  1. P6 result first (pass/fail with brackets, plus the code citation for the
     dB-inside-A family).
  2. A per-pair table for the 18 HARD pairs: class (a/b-point/b-parabolic/c/d);
     min gap; median angle; eigen ratio; W / W-prime / C1 results; E_pair /
     beta_pair; P3 verdict; dominant P4 phase.
  3. An answer to each question in one or two sentences, citing the numbers:
     Q1 Which hypothesis (a-d) holds for each hard pair?
     Q2 Do W, W-prime and C1 certify, and does E_pair fit the budget, on most
        hard pairs?
     Q3 Is the failure a search artifact or intrinsic to the 4-D formulation?
     Q4 Which phase dominates the time on the hard pairs?
     Q5 Does the membership refusal share the root cause?
     Q6 What is the false-negative rate of the early-refusal witness at the
        threshold that catches all 18?
  4. Anomalies: anything that contradicts these definitions or the stated
     counters (e.g. HARD count != 18).
Do NOT propose fixes in REPORT.md. Measurements and direct answers only.

## Pre-made judgements

1. Flag mechanics: one `TOPO_PROBE` env check at process entry into a
   process-global atomic; all timers/log sites read the atomic. No behavioral
   branch on the flag anywhere except emission of side-channel data.
2. The probe harness mechanism is the packet's ONE delegated judgement: either an
   ignored test harness following the landed `#[path]` spine pattern (see
   truck123d/tests/lp_topo_local_m12.rs) or a pyd probe entry driven by a small
   Python script (the census_row_driver staging recipe). Record the choice and
   the reason in RESULT.json notes.
3. No unwrap/expect/panic on any new path (H-1); typed errors or recorded
   failures in the CSV row. Float-comparison assertions in the new test file need
   the same-line `// H-3` opt-out (kernel-gates accepts it ONLY on the same
   line).
4. The probe re-derives (index_a, index_b) from `candidate_pairs_visited`; the
   pair-id -> patch-index table is written into probe_out as `pairs.csv`.
5. Wall-clock appears ONLY in P4 timers. Every other computed quantity is
   deterministic float/interval math.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green.
2. Landed suites green, scoped: `cargo test -p truck123d --locked --test
   lp_topo3_ledger --test lp_topo5_subdiv --test lp_topo_local_a --test
   lp_topo_local_b --test lp_topo_local_c --test lp_topo_local_de --test
   lp_topo_local_m12` (this is the flag-off behavior evidence; no bitwise
   harness).
3. probe_out/<date>/ committed with all CSVs + REPORT.md; P6 executed FIRST and
   its result recorded at the top of REPORT.md.
4. RESULT.json AT THE WORKTREE ROOT. COMMIT BEFORE writing RESULT.json.

```yaml
id:          TOPO-PROBE-1
contract:    [TOPO-PROBE-1]
class:       measurement
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/characteristic.rs
  - truck123d/src/probe_tub.rs
  - truck123d/tests/lp_topo_probe1.rs
  - probe_out/
  - .gitignore
read_allow:
  - loop/results/TOPOLOCAL-DIAG-silence-monocoque.json
  - loop/scripts/census_row_driver.py
  - docs/TOPO_LOCAL_THEORY_M2.md
  - docs/TOPO_LOCAL_SPEC.md
  - docs/DIAGNOSTICS.md
tests_required: [truck123d/tests/lp_topo_probe1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn cover_boxes' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn pair_projection_census_body' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn certify_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'fn contract_square4' truck123d/src/atlas/characteristic.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn householder_complement' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A6, min: 1, cmd: "grep -cE 'fn patch_hessian' truck123d/src/bd_bridge.rs"}
  - {id: A7, min: 1, cmd: "grep -cE 'fn normal_interval' truck123d/src/bd_bridge.rs"}
  - {id: A8, min: 1, cmd: "grep -cE 'fn patch_range' truck123d/src/bd_bridge.rs"}
  - {id: A9, min: 1, cmd: "grep -cE '#\\[path' truck123d/tests/lp_topo_local_m12.rs"}
  - {id: A10, min: 1, cmd: "grep -cE 'certify_boolean_volume_impl' truck123d/src/bd_bridge.rs"}
  - {id: A11, min: 1, cmd: "grep -cE 'TOPOLOCAL-DIAG-silence-monocoque' loop/results/TOPOLOCAL-DIAG-silence-monocoque.json"}
budget:      {turns: 35, ctx_tokens: 120000}
```
