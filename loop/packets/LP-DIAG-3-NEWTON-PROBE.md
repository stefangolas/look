# WORK PACKET LP-DIAG-3-NEWTON-PROBE — float Newton existence probe on the seed-refused pairs

M3 of the runtime-recovery program (owner-adjudicated spec; amended by the
M1/M2 code-reading finding in `loop/results/M1-M2-CENSUS-STRUCTURE.json`).
The seed stage refuses 48% of transversal pairs with `proposals=0` from
full-box search. The question this probe answers, per refused pair: **does a
zero of the contact system exist in the searched box at all?** Float Newton
finds zeros a certified interval predicate is too blind to see; if it finds
none, the defect is upstream (SSI verdict vs seed domain disagreement) and
the conditioning layer must not be built.

This is a DIAGNOSTIC, never an admission: a Newton "found" is a float
residual small at a point - it certifies nothing and feeds nothing. The
probe is FLOAT BY DESIGN; no interval arithmetic on its path. It runs only
under `LOOK_NEWTON_PROBE=1` and is otherwise one atomic check.

Scope guard: ~120-200 production LOC.

```yaml
id:          LP-DIAG-3-NEWTON-PROBE
contract:    [LP-DIAG-3-NEWTON-PROBE]
class:       measurement
crates:      [truck123d]
needs:       [LP-DIAG-1-STAGE-COUNTERS]
depends_on:  [LP-DIAG-1-STAGE-COUNTERS]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_diag_3_newton_probe.rs
read_allow:
  - loop/results/M1-M2-CENSUS-STRUCTURE.json
  - docs/DIAGNOSTICS.md
tests_required: [truck123d/tests/lp_diag_3_newton_probe.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'seed_and_project' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'stage_seed_end' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'seed_prune_consults' truck123d/src/bd_bridge.rs"}
budget:      {turns: 18, ctx_tokens: 90000}
```

## Judgements

1.  **Probe site**: inside `pair_projection_census`, immediately after the
    seed outcome is known, for every pair whose seed refused (both
    `boundary_nontransverse` and `seed_direction_unresolved` classes - both
    are diagnostic). Gated on `LOOK_NEWTON_PROBE=1`; the probe-off path is
    one atomic load and changes NOTHING (counters byte-identical).
2.  **The probe**: multistart damped least-squares (Levenberg-Marquardt,
    fixed damping schedule) on `||F~||^2` where `F~` is the pair's contact
    system in CLEARED POLYNOMIAL form - `G~ = N_p*w_q - N_q*w_p`
    componentwise (owner review round 4: the rational quotient form is
    the wrong system for interval/conditioning work, and conditioning
    numbers measured on it do not transfer to the cleared world that
    RES-POLY will create). Reuse the SAME polynomial coefficients the
    seed stage evaluates - do NOT re-derive a second formulation. Plain
    f64 evaluation of the cleared polynomials; `// DIAGNOSTIC-FLOAT`
    same-line markers where the H-3 gate demands them. **256 starts on a
    fixed Sobol/stratified grid over the full [0,1]^4 box** (64 starts is
    2.8 per axis in 4D and produces false negatives that read as "no
    zeros exist"; 256 is the minimum honest density), <= 50 iterations
    each. Success: `||F~||_inf < 1.0e-9 * scale(w)` at an interior point
    (the cleared system's residual scales with the weights - record the
    scale used).
3.  **Emission**: one `[trace] newton_probe candidate=N found=0|1
    residual=<e> point=<u>,<v>,<s>,<t> cond=<c> bdist=<d>` line per probed
    pair - per FOUND zero, report the conditioning estimate
    `||J||*||J^-1||` (Frobenius, at the found point: it says whether
    Krawczyk will contract once a proposal is localized) and the distance
    to the searched box's boundary (a zero hugging the boundary is the
    signature of a domain/wiring defect rather than a predicate defect).
    Zero-free pairs report best residual only. Aggregates fold into the
    final `trace_projection` line: `newton_probe_pairs=...,
    newton_probe_found=...`, plus the pair's broad-phase contact leaf
    count (`leaf_boxes=N` - already computed upstream as `fragments`) so
    found-zeros correlate with leaf structure. LOOK_TRACE stderr only;
    the door stdout record is untouched.
4.  **The residual reuse rule**: the probe evaluates the SAME contact
    system object the seed stage uses. If the adapter's float path does not
    exist (interval-only), implement the float evaluation against the same
    polynomial coefficients (plain f64 evaluation of the same polynomials)
    and record that mapping in RESULT notes - never approximate by another
    formulation, or the probe answers about the wrong function.
5.  **Interpretation contract (pre-registered; amended rounds 3-4)**:
    FOUR branches, decided per pair against the leaf-accounting outcome
    once LP-SEED-LEAF-ACCOUNTING lands (until then the accounting is
    unavailable and every probe result is provisional):
    (i) **method defect** (LEADING candidate, pre-registered): zeros are
    found where the landed polish found none - the landed polish is
    square-system Newton on a 3x4 underdetermined system, which fails on
    every start BY CONSTRUCTION; the fix is a gauge-fixed polish or
    damped least squares, not conditioning work;
    (ii) **no-curve**: the pair's leaves are all certified-empty and no
    zero is found - expected, answers X1, evidence against both
    conditioning and tangency;
    (iii) **conditioning**: zeros found with moderate conditioning
    numbers on pairs that refused - supports RES-POLY;
    (iv) **near-tangency**: zeros found with divergent conditioning
    numbers - supports CTE routing; gated until exclusion lands, since
    no-curve pairs would otherwise misread as tangency.
    Boundary-distance near zero on found zeros implicates the search
    domain, not the predicate. Aggregates fold into the final
    `trace_projection` line: `newton_probe_pairs=...,
    newton_probe_found=...`, plus the pair's broad-phase contact leaf
    count (`leaf_boxes=N`). LOOK_TRACE stderr only; the door stdout
    record is untouched.
5.  **Soundness invariants**: probe results feed NOTHING (no seed, trace,
    stitch, counter used by any certificate path); a found point is never
    emitted as geometry; the existing 20.4 + DIAG-1 counter sets are
    byte-identical with the probe off.

## Done-when

1. fmt/check green (`cargo check -p truck123d --locked --all-targets`).
2. New suite green on BOTH profiles: (a) a synthetic pair with a known
   interior zero is FOUND (residual < 1e-9, point near the known zero);
   (b) a synthetic pair with a provably zero-free box is NOT found (best
   residual bounded away); (c) probe-off path leaves all counters
   byte-identical; (d) determinism: two probe-on runs byte-identical
   (fixed starts).
3. Existing suites green unmodified (2p/2n2/2n2r2/2n3/megaport/atlas
   battery; the 3 recorded pre-existing atlas_selector_semantics failures
   excepted as usual).
4. clippy clean on the diff (recorded pre-existing warnings excepted).
5. RESULT.json at the worktree root AFTER the commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min - STOP.
- `residual_divergence`: if the float evaluation of the reused contact
  system cannot be made to agree with the interval evaluation's midpoint
  values on a synthetic fixture (the mapping in judgement 4 is wrong) -
  STOP and record; the probe would be measuring a different function.
- `scope_guard`: >200 production LOC - STOP.

## House rules

cargoq shim; H-3 same-line opt-outs (this packet legitimately carries float
constants - mark them); no `vendor/truck/**` or `corpus/ttc/**` edits;
RESULT.json at the worktree root, committed before writing it.
