# WORK PACKET LP-HARN-3-DISPATCH-BRIEF — two dispatcher defect fixes + the dispatch-time READ_BRIEF

Loop-side harness packet (no kernel files, no vendor files). Three
independent items, each mechanically verified:

1. **DEFECT-1 FIX (stale-base fork)**: `run_packet.py` fresh dispatches
   fork at the slot worktree's CURRENT branch HEAD, which is stale after
   slot reuse (paid: 2B/2C silently self-recovered, 2J caught it, 2N3
   needed the manual `checkout -B` workaround). Fix: on a fresh dispatch
   (not `--resume*`) into a clean worktree, run_packet SHALL align the
   worktree branch to integration HEAD (`checkout -B <branch>
   <integration-HEAD>`) BEFORE capturing `base_sha`, so every attempt
   forks at current integration state by construction. Dirty worktrees
   keep the existing `--reset` requirement (no silent discard). The
   defect-#1 manual workaround becomes unnecessary; a regression test
   must prove a reused slot dispatches at integration HEAD.
2. **DEFECT-3 FIX (stopped-slot dispatch skip)**: `dispatch_ready.py`
   silently SKIPS slot-assigned packets whose slot holds a FINISHED
   attempt whose RESULT status is a stop (`stopped_unmet_dependency`,
   `stopped`, honest-stop classes) — the slot is neither DONE nor
   dead-no-RESULT, so the packet is never mentioned (paid: 2N3's stopped
   attempt parked unnoticed). Fix: the dispatcher SHALL treat a FINISHED
   slot whose RESULT status is not in the landable set {done,
   done_with_recorded_adaptation, DONE} and whose worker pid is dead and
   whose events are stale (>30 min) EXACTLY like the dead-dispatch class:
   `--reset-only`, remove the stale wt RESULT, re-dispatch the same
   packet fresh. Non-landable statuses that indicate adjudication debt
   (SPEC_GAP etc.) are NOT auto-redispatched — they route to escalation
   as today. Regression test: a slot with a stopped_unmet_dependency
   RESULT re-dispatches; a DONE_WITH_SPEC_GAP slot does not.
3. **READ_BRIEF (gen_context v2)**: extend the dispatch-time CONTEXT.md
   bundle with an auto-extracted, compressed per-packet brief:
   (a) for each write_allow file: the signature lines + line numbers of
   every function/symbol the packet's anchors and yaml name (reuse the
   anchor grep matches), plus one grep hop of callers, plus the module
   doc header;
   (b) the test inventory (test function names) of every
   `tests_required`/named suite;
   (c) ledger trap mining: fault_notes of prior packets whose write sets
   overlap this packet's, top 3 most recent, verbatim;
   (d) a deterministic read-order directive (packet -> brief -> named
   lines -> read_allow specs).
   ALL content is extracted at dispatch time from the actual tree and
   ledger — never hand-written, never stored in the packet. Advisory
   framing ("extracted context; verify against the tree") is mandatory.
   Additionally extend `gen_packet --check` with a staleness lint: WARN
   when the packet cites a file path (write_allow/read_allow) that does
   not exist at HEAD.

Scope guard: ~250-400 production LOC across the three files. No other
loop machinery may change; kernel and vendor are out of scope entirely.

```yaml
id:          LP-HARN-3-DISPATCH-BRIEF
contract:    [LP-HARN-3-DISPATCH-BRIEF]
class:       harness
crates:      []
needs:       []
depends_on:  []
write_allow:
  - loop/run_packet.py
  - loop/dispatch_ready.py
  - loop/gen_context.py
  - loop/gen_packet.py
  - loop/tests_loop_harn3.py
read_allow:
  - loop/STATE.md
  - loop/ORCHESTRATOR.md
tests_required: [loop/tests_loop_harn3.py]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'def dispatchable' loop/dispatch_ready.py"}
  - {id: A2, min: 7, cmd: "grep -cE 'base_sha' loop/run_packet.py"}
  - {id: A3, min: 8, cmd: "grep -cE 'def ' loop/gen_context.py"}
  - {id: A4, min: 3, cmd: "grep -cE 'rev-parse' loop/run_packet.py"}
budget:      {turns: 40, ctx_tokens: 120000}
```

## Judgements

1. **Defect-1 alignment is UNCONDITIONAL on fresh dispatch** — no flag, no
   packet-text opt-in. The only guard is the existing dirty-worktree
   requirement. If a worker depends on branch state across dispatches,
   that dependency is itself the bug being fixed.
2. **Defect-3's auto-redispatch is bounded**: only stop-class statuses,
   only dead-pid + stale-events slots, one re-dispatch per detection (the
   existing dead-dispatch path already increments attempts and refuses
   runaway redispatch). SPEC_GAP/LANDED-WITH-FINDINGS stay escalation-only.
3. **READ_BRIEF is advisory and self-contained**: the worker's obligations
   remain the packet text and the tree; the brief is extracted context
   with a printed caveat. The staleness lint WARNS (never blocks) on
   missing cited paths — blocking is a future decision after data.
4. **Determinism**: the brief's extraction order and truncation limits are
   fixed constants; identical tree + ledger -> byte-identical CONTEXT.md.
5. **H-1 policy**: loop code is stdlib-only (house rule for loop/*.py); no
   unwrap-equivalents, no new dependencies.

## Done-when

1. New pytest suite `loop/tests_loop_harn3.py` green: (a) a simulated
   reused-slot dispatch forks at integration HEAD (temp git fixture or
   the recorded-workaround assertion pattern — worker's choice, must be
   deterministic); (b) a simulated stopped-status slot re-dispatches and
   a SPEC_GAP slot does not; (c) gen_context emits the four brief
   sections on the loop's own packets as fixtures and is byte-stable
   across two runs; (d) the staleness lint flags a packet citing a
   nonexistent path and stays silent on a clean one.
2. Existing loop tests green: `pytest loop/ -k "mach1 or slot_guard or
   selftest"` unmodified.
3. Live-fire evidence (recorded in RESULT): run
   `python loop/gen_context.py` for an existing READY packet (fixture:
   RI1-D or 2N2R2) and attach the brief's first 40 lines; run
   `python loop/dispatch_ready.py --dry-run` and attach output showing
   the RI1 chain gating still correct.
4. fmt-equivalent: `python -m py_compile` green on all four files; the
   house style (stdlib only) holds.
5. RESULT.json at the worktree root AFTER the code commit.

## Stop conditions

- `machinery_ambiguity`: if the dispatch paths have behaviors this packet's
  analysis missed (a fifth state class, a guard interaction), STOP and
  record — dispatch correctness outranks the fix.
- `test_fixture_wall`: if simulating slot dispatch in a test fixture
  requires network/model calls, narrow the fixture to the pure decision
  functions and record the narrowing — do not call live dispatch.
- `scope_guard`: >400 LOC or any file outside the write set — STOP.
