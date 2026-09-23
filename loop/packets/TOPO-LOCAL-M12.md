# WORK PACKET TOPO-LOCAL-M12 — membership localization, rational flux, and the overnight census (M1 + M2 combined)

Theory: docs/TOPO_LOCAL_THEORY_M2.md (Theorem M2 — PROVEN; the decision
cascade §"Complete decision cascade" is normative; the two binding
implementation notes at the top are mandatory). Spec: docs/TOPO_LOCAL_SPEC.md
§2-M (Phase M, M2 revision). Precedent: TOPO-LOCAL-A (restricted route),
TOPO-LOCAL-DE (combined-packet discipline).

```yaml
id:           TOPO-LOCAL-M12
contract:     [TOPO-LOCAL-M12]
class:        design
crates:       [truck123d]
needs:        []
depends_on:   [TOPO-LOCAL-DE]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/atlas/flux_rational.rs
  - truck123d/tests/lp_topo_local_m12.rs
read_allow:
  - docs/TOPO_LOCAL_SPEC.md
  - docs/TOPO_LOCAL_THEORY.md
  - docs/TOPO_LOCAL_THEORY_M2.md
  - truck123d/tests/lp_topo_local_a.rs
  - truck123d/src/atlas/flux_rational.rs
tests_required: [truck123d/tests/lp_topo_local_m12.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn cell_flux_exact' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn sub_net' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn restricted_patch_range' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 140, cmd: "grep -cE 'RationalRefusal' truck123d/src/atlas/flux_rational.rs"}
  - {id: A5, min: 9, cmd: "grep -cE 'RationalPoleInsideFace' truck123d/src/atlas/flux_rational.rs"}
budget:       {turns: 40, ctx_tokens: 120000}
```

## Segment 1 — M1: restricted evaluation in membership/classify

Exactly the TOPO-LOCAL-A pattern ported: every membership/classify-path
interval evaluation of a patch over a box calls the LANDED restricted helpers
(`restricted_patch_range`, `restricted_patch_derivative_u/v`,
`restricted_patch_hessian` — bd_bridge.rs, η = 4u, outward widening). The
three audits port from lp_topo_local_a.rs (outward splits; root-net-direct;
rational positive-weight). Counters (`net_products`, `restrict_passes`) thread
the membership census; route toggle mirrors Phase A's const pattern,
production default = restricted. EXPLICIT NON-GOAL for this segment alone:
rational cells (Segment 2's subject).

## Segment 2 — M2: the rational face-flux cascade (Theorem M2)

Implement `certified_face_flux` per the theory addendum's normative cascade
(Stage 1 positivity → Stage 2 numerator sign → Stage 3 coarse integral
C_f^(0) = μ_f[a_−,a_+][w_hi^−k, w_lo^−k] → Stage 4 constant weight → Stage 5
exact-affine (the COEFFICIENT-PATTERN test, never second differences — the
uv trap) → Stage 6 reciprocal-power with E_f = μ_f‖A_f‖∞,cert ε_r):

- `cell_flux_exact` STOPS manufacturing unit weights (bd_bridge.rs:13035 —
  the `weights = vec![vec![1.0; …]]` discard): it preserves/restricts the
  ACTUAL weight net and routes rational restrictions through the cascade;
  unit-weight restrictions keep the landed polynomial path (Stage 4's
  w₀ = 1 case).
- The reciprocal channel consumes the LANDED `certified_reciprocal_power`
  (vendor truck-certified construct — call it, read-only) and the landed
  `flux_rational` certificate shapes; the output is an ordinary
  `FluxCertificate` — the admission gate consumes it UNCHANGED (Theorem M2).
- The weight-certificate cache separates from numerator caches (theory
  §19); shared-face orientation negation per §12 composes with the landed
  FACE-MEMO.
- Binding note 1: every restricted hull is computed OUTWARD with the T1 ε
  (η = 4u) before the cascade consumes it.
- Binding note 2: `RationalPoleInsideFace` is aliased
  `RationalWeightPositivityUncertified` (recorded inline; 9 sites; the old
  slug stays machine-checked as the alias).

## Segment 3 — the overnight census (this packet's own branch HEAD)

After Segments 1-2 pass their suites, run the census ON THIS WORKTREE (the
driver builds this worktree's kernel — that is the measurement's point):

```
python loop/scripts/census_row_driver.py --row f1/monocoque \
  --out loop/results/TOPOLOCAL-M12-census-monocoque.json \
  --id TOPOLOCAL-M12-census-monocoque
python loop/scripts/census_row_driver.py --row f1/engine_cover \
  --out loop/results/TOPOLOCAL-M12-census-engine_cover.json \
  --id TOPOLOCAL-M12-census-engine_cover
```

Serial, 600 s cap (driver default — the owner's override stands), LOOK_TRACE
on via the driver, both JSONs recorded. Copy both JSONs' key fields (walls,
refusal codes, counters, membership certified-cell counts) into RESULT.json.
EXPECTATION to record honestly: the monocoque tub cut's previous outcome was
`Unresolved: uncertified_containment` after 307.4 s of 0-certified membership;
post-M12 it should ADMIT (Theorem M2 §22) — or refuse with a DIFFERENT named
refusal, which is also a pass for this packet as long as the refusal is typed
and named. The row proceeding PAST the tub cut is the success shape.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim); the census driver's own cargo call is the recorded direct exception
(machine facts). Do not invoke cargo by absolute path. Float comparison
epsilons in tests need `// H-3` ON THE SAME LINE. Write RESULT.json AT THE
WORKTREE ROOT. COMMIT BEFORE writing RESULT.json. `vendor/truck/**` is
read-only (call the landed APIs; never edit). No unwrap/expect outside tests.

## Done-when

1. fmt / check -p truck123d --all-targets / clippy -p truck123d --lib green.
2. New suite lp_topo_local_m12.rs green, covering: (a) Segment-1 restricted
   membership enclosure tighter-or-equal + the three ported audits; (b) the
   cascade stages each pinned (sign-only stop, coarse stop, constant-weight,
   affine via the coefficient-pattern test incl. the uv counterexample,
   reciprocal tail E_f); (c) a rational cell certifies where the unit-weight
   path could not; (d) verdict-neutrality on unit-weight fixtures;
   (e) `RationalWeightPositivityUncertified` alias pinned.
3. Landed suites green: lp_topo3_ledger, lp_topo5_subdiv, lp_w3_face_memo,
   lp_w4_radius_select, lp_topo_local_a/b/c/de.
4. Census JSONs filed for BOTH rows with walls, refusal codes, counters, and
   the membership certified-cell counts; RESULT.json compares them to the
   pre-M12 record (328.7 s / 307.4 s membership / 0 cells /
   uncertified_containment).
5. RESULT.json records the audited membership site list, η, ε_r values seen,
   and both routes' counters.

## Stop conditions

- `scope_guard`: >900 production LOC combined — STOP and record.
- `certified_shrink`: any landed-fixture certified element lost beyond
  tolerance.
- `soundness`: any manufactured probe value excluded by a restricted/cascade
  enclosure; any cascade stage returning a certificate violated by a direct
  solve.
- `memo_regression`: FACE-MEMO hit rate drops on any landed fixture.
- `verdict_drift`: unit-weight-fixture SeedSets change.
- `census_regression`: monocoque wall exceeds the pre-M12 328.7 s, or a
  NEW refusal class appears that is neither named above nor a direct
  consequence of a recorded audit — STOP and record.
