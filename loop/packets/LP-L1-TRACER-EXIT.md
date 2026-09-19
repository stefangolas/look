# WORK PACKET LP-L1-TRACER-EXIT — the production tracer reports certified domain exits

Per `docs/SEED_STAGE_THREE_LEVER_SPEC.md` (L1's completeness machinery) and
`docs/SEED_STAGE_LEVER_REUSE_MAP.md` (Read 1): the production slab tracer
`continue_trace` (tangent_tube.rs:717, inner loop :758) TERMINATES at the
domain edge — the arm at :795-797 discards the boundary-straddling slab and
breaks; `TraceOutcome` (:676-695) has no exit-face or exit-point field; and
because the whole straddling slab is discarded, the last accepted anchor can
be a full slab short of the true face crossing. The certified exit pattern
ALREADY EXISTS in the landed inert census marchers: `endpoint_face`
(trace_march.rs:734-765) and `endpoint_face4` (coverage4.rs:1321-1352) return
the touched BoundaryFace with a certified enclosure (`endpoint_enclosure`,
trace_march.rs:671-690). This packet ports that pattern into the production
tracer. It is the prerequisite of component-level marching (the L1 handoff
reads the exit); it changes nothing else about tracing.

Scope guard: ~150-300 production LOC.

```yaml
id:          LP-L1-TRACER-EXIT
contract:    [LP-L1-TRACER-EXIT]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  []
write_allow:
  - truck123d/src/atlas/tangent_tube.rs
  - truck123d/tests/lp_l1_tracer_exit.rs
read_allow:
  - docs/SEED_STAGE_THREE_LEVER_SPEC.md
  - docs/SEED_STAGE_LEVER_REUSE_MAP.md
  - truck123d/src/atlas/trace_march.rs
  - truck123d/src/atlas/coverage4.rs
tests_required: [truck123d/tests/lp_l1_tracer_exit.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn continue_trace' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A2, min: 1, cmd: "grep -cE 'fn endpoint_face4' truck123d/src/atlas/coverage4.rs"}
  - {id: A3, min: 2, cmd: "grep -cE 'outside_domain' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'struct TraceOutcome' truck123d/src/atlas/tangent_tube.rs"}
  - {id: A5, min: 3, cmd: "grep -cE 'fn certify_slab' truck123d/src/atlas/tangent_tube.rs"}
budget:      {turns: 25, ctx_tokens: 90000}
```

## Pre-made judgements

1.  **New exit arm, no behavior change elsewhere.** At the domain-exit arm
    (:795-797), before breaking: the march BISECTS the boundary-straddling
    slab — re-run `certify_slab`/`certify_slab_inner` (:524/:549) on the
    truncated sub-slab from the last certified anchor toward the face until
    the remaining reach is inside the domain or the slab is below a small
    floor — and records an EXIT event. Everything else (closed/ambiguous/
    rejection/budget semantics, slab acceptance, certification) is
    byte-identical for traces that never reach the domain edge.
2.  **The exit event.** `TraceOutcome` gains: `exit_face: Option<u8>` (the
    [0,1]^4 domain face touched, encoded axis*2+side like the landed
    BoundaryFace encoding), `exit_anchor: Option<[f64;4]>` (the certified
    anchor nearest the face, absolute (u,v,s,t)), `exit_tangent: Option<[f64;4]>`
    (the slab tangent there — the future handoff's gauge), and
    `exit_certified: bool` (true iff the final truncated slab passed C-tube
    verification; false when the march exhausted halvings short of the face —
    an HONEST unsealed exit). The termination-reason conflation is resolved:
    a domain exit is no longer indistinguishable from budget/rank
    termination.
3.  **Reuse the proven pattern.** Face identification follows
    `endpoint_face4`'s logic (coverage4.rs:1321-1352): which face the reach
    (or the Krawczyk box) crosses. The certified-enclosure idea follows
    `endpoint_enclosure` (trace_march.rs:671-690). Port, do not reinvent:
    same encoding, same certification standard.
4.  **`outside_domain` stays [0,1]^4 with its margin** (:106-108) — leaf-
    relative domains are the MARCHER's job (a later packet), not this one.
    This packet only makes exits VISIBLE and CERTIFIED.
5.  **H-1**: no unwrap/expect/panic on new paths; the bisection floor is a
    config constant with an H-3 same-line opt-out if compared in tests.

## Done-when

1. `cargo fmt --all -- --check` exit 0; `cargo check -p truck123d --locked
   --all-targets` green.
2. New suite `truck123d/tests/lp_l1_tracer_exit.rs` green on BOTH dev and
   quick profiles: (a) a fixture whose curve EXITS the domain (build or
   reuse a transversal pair whose trace runs off the face — the
   lp_seed_leaf_accounting / lp_seed_domain_wiring fixture families are the
   starting point) yields `exit_face = Some(_)`, `exit_certified = true`,
   and an exit anchor within one truncated slab of the face; (b) a fixture
   whose curve CLOSES (loop) still reports `closed` with NO exit fields —
   no regression on loop closure; (c) traces terminating by budget or rank
   deficiency remain distinguishable and unchanged; (d) determinism:
   repeated runs byte-identical.
3. Existing suites green unmodified (lpadm_2n3_tangent_tube,
   lp_seed_leaf_accounting, lp_seed_domain_wiring, lp_diag_1_stage_counters
   — recorded pre-existing failures excepted).
4. clippy clean on the diff (recorded pre-existing warnings excepted; ZERO
   new diagnostics on tangent_tube.rs or the new test file).
5. RESULT.json at the worktree root AFTER the code commit (COMMIT BEFORE
   RESULT).

## Stop conditions

- `anchor_mismatch`: any measured anchor below its min — STOP, record.
- `exit_unsound`: an exit event fires on a fixture whose trace does not
  approach the domain edge — STOP, record.
- `closure_broken`: any previously-closing fixture fails to close — STOP
  (loop-closure semantics must not regress).
- `scope_guard`: >300 production LOC — STOP and record.

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path; do not unset the shim. H-3
same-line opt-outs for float comparisons in tests. No `vendor/truck/**` or
`corpus/ttc/**` edits. RESULT.json at the worktree root, committed before
writing it.
