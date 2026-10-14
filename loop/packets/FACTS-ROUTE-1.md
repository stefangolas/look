# WORK PACKET FACTS-ROUTE-1 — the facts path materializes booleans through the shared realization chain

Status: **READY** (authored 2026-10-13; the mono unblock's root fix).
Diagnosis (static, complete — see STATE): `tree_facts_uncached` handles
Boolean roots through its own machinery (`collect_boolean_events` +
`facts_volume_bracket`) and NEVER calls `tree_boolean_bracket` /
`tree_boolean_with_coverage` — a second, divergent boolean walk. The
client guard's fuse materializes through THIS walk; the emit walk's
flatten/fuse_nary/realize chain (with BO-072's memo fix) is never
reached. Zero diag lines at two HEADs prove it dynamically.

```yaml
id: FACTS-ROUTE-1
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/bd_bridge.rs
links: [C5-facts-uncached, L8-fuse-on-trimmed]
target_level: 2
```

## Task

Route the facts walk's boolean materialization through the shared
realization chain:

1. Where `tree_facts_uncached` (anchor `fn tree_facts_uncached`)
   materializes a Boolean node's result for face/volume facts, resolve
   it through the SAME realization the emit leg uses: memo consult
   (`realized_result_of`) -> `realize_boolean_node` (flatten ->
   `fuse_nary` for same-mode chains per `is_fold_chain`/`fold_operands`)
   -> recorded result. The facts then measure the SHARED result, not a
   privately materialized one.
2. The facts walk keeps its OWN outputs (brackets, events, face
   counts) — only the MATERIALIZATION is unified. No facts semantics
   change beyond measuring the shared solid.
3. Typed refusals propagate; no catch-all arms. The FUSE-OBS-1 diag's
   `consumed_realized_base` must read TRUE on the real row after this
   (the fuse finally flows through the memo-consuming path).
4. If the facts walk's materializer and the emit leg's realization
   differ in some output the facts need (an event stream the realize
   chain does not produce), keep the events collection as a WRAPPER
   around the shared realization and say so in RESULT — do not fork the
   realization to preserve an event.

## Callers

- Map links: C5-facts-uncached (this packet adds the routing the link
  implies), L8-fuse-on-trimmed (the widened post finally executes on
  the real row). Target level 2; the §4 read is the census.
- Production callers: `_kernel_facts` -> tree_facts (the door's
  admission consult and every client guard).

## Five sections

1. **Claim.** Mono's guard measures the SHARED realization: after this
   packet the census emits `fuse_obs_diag` with
   `consumed_realized_base=true` (or a typed refusal naming where the
   shared chain refuses — both close the divergence), and the guard
   either passes or its per-tool fields attribute the remainder.
2. **Causal chain.** L1 the facts walk routes boolean materialization
   through realize/memo -> L2 the grouped flatten executes (or the
   typed refusal names why not) -> L3 the guard measures the shared
   result -> L4 the §4 table reads.
3. **One observable per link.** L1: the diff at the facts site. L2:
   `fuse_obs_diag` present on the census run. L3: the guard payload
   with the shared solid's identity. L4: the verdict.
4. **Pre-registered outcome table.**
   - (a) Guard passes -> mono flips; render vs ref_occ_views.png.
   - (b) Guard still fails with consumed_realized_base=true -> per-tool
     attribution (the FUSE-OBS-1 table's class (b)).
   - (c) The shared chain refuses where the private walk succeeded ->
     the realization is STRICTER than the facts materializer: that is
     the honest verdict (the old facts were unearned); the typed
     refusal names the stage, and the fix is the named stage's packet.
   - (d) fuse_obs_diag still absent -> the facts walk uses yet another
     site; STOP, file the site list.
5. **Real-data run.** The orchestrator census (quiet machine) at merged
   HEAD; the diag line quoted in adjudication.

## Done-when

fmt green; check green at `-j 2`; battery green (quote counts);
`check.py --all` identical; the census's diag present with the guard
outcome quoted by the orchestrator.

## House rules and traps

Shim cargo; pinned target dir; `-j 2`; H-3 same-line; RESULT AT
WORKTREE ROOT; commit BEFORE RESULT. bd_bridge.rs shared with the
split queue — your regions are `tree_facts_uncached` and the
realization entry; touch nothing else.

## Stop conditions

- Unifying requires changing realization semantics (not routing) ->
  STOP with the difference list (that is a design decision).
