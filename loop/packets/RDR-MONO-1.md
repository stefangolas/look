# WORK PACKET RDR-MONO-1 — the mono pipeline emits census records at its declared gates

Status: **READY** (authored 2026-10-14, owner-directed; the placement policy's
first application — `docs/EMISSION_INSPECTION_GUIDE.md` Part III). Base:
`1ffd247c`. Priority note: heads the bd_bridge queue — its FM1/FM4 fixes
unblock refusal attribution for every downstream mono packet.

```yaml
id: RDR-MONO-1
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/src/bd_bridge/telemetry.rs
  - truck123d/src/python.rs
links: [C5-facts-uncached, L8-fuse-on-trimmed, C1-emit-walk]
target_level: 2
```

## Task

Instrument the mono-construct pipeline (`loop/assembly/mono.yaml`) with the
three census record classes of the 2026-10-14 placement policy
(`docs/EMISSION_INSPECTION_GUIDE.md` Part III, operationalizing
`docs/ROUTE_DECISION_RECORD_SPEC.md`): **FM1 refusal attribution**, **FM2
decision records at the pipeline's declared gates**, **FM3 skip records at
short-circuits** — plus the two **FM4** seam fixes on the mono path (the
marshal extension slot; the no-discard fix at the stitch site).

**Emission only.** No routing, counter, verdict, volume, or geometry change.
Every emission is LOOK_TRACE-gated via a single new telemetry helper; with
LOOK_TRACE unset, all production paths are byte-identical. The records are
single-line JSON after a `[trace] rdr ` prefix on the existing trace channel —
one line, one self-describing object, joinable without per-field regexes.

**Why now (the paid archaeology bill this packet retires):** the
FACTS-ROUTE-1 census (`loop/results/FACTS-ROUTE-1-RUN1.json`) refused at the
grouped fuse's operand stitch with the stitcher's own error DISCARDED by
`.map_err(|_| …)` (mesh.rs:386) and all 17 operands anonymous
(`source=<unlabeled>`). The next packet on the mono line (rational-flux
certification) must author against a NAMED operand and a real inner reason.

## Callers

The production mono row chain, traced from the census evidence (not prose):

- `corpus/ttc/door.py` `fuse` (via `fuse_grouped`) -> `_kernel_facts` ->
  `bd_facts` (`truck123d/src/bd_bridge.rs`) -> `tree_facts_uncached` ->
  `facts_boolean_bracket` -> `tree_boolean_bracket` / `fuse_nary` ->
  `stitch_placed_operand` (`truck123d/src/bd_bridge/mesh.rs:379`).
- The refusal marshal: `bd_facts` Err arm -> `refusal_to_pyerr` ->
  `refusal_payload_value` (bd_bridge.rs) -> `marshal_refused`
  (`truck123d/src/python.rs`) — the frozen-struct round-trip that eats
  additive payload keys.
- The emission facade: `look_trace` and the record seam
  (`truck123d/src/bd_bridge/telemetry.rs`).

All caller files are in this packet's write set except `door.py`, which is
UNTOUCHED — the extension slot flows through the door's verbatim payload copy
(`_error_record` copies `exc.payload` as-is). The census driver's
`stage_execution` aggregation is separately booked harness work, not here.

Links declared: `C5-facts-uncached`, `L8-fuse-on-trimmed`,
`C1-emit-walk`. Target level: 2 — **no level move is intended** (this is
instrumentation, not wiring); `check.py --all` must print identical levels
before/after.

## The record schema (frozen here — do not redesign)

One JSON object per record, `"rdr_v1"`:

```json
{"rdr_v1": true, "decision": "<name>", "item": "<correlation id>",
 "context": "emit" | "facts", "chosen": "<arm>"?,
 "reason": "<short>"?, "operand": {"index": int, "kind": "<solid kind>",
 "bbox": [xmin, ymin, zmin, xmax, ymax, zmax]}?}
```

`context` is the walk dimension (RDR §5.1): `"emit"` for the realization walk
(`tree_boolean_with_coverage`/`tree_boolean_bracket` consumers) and `"facts"`
for the facts walk. Manifests are folded PER CONTEXT downstream; never merge.

## What to emit, exactly (the sites; pre-made judgements)

### FM2 — decision records at the declared gates

- **D1 `route-flatten`** at the flattener gate in
  `tree_boolean_with_coverage` (and its `tree_boolean_bracket` sibling): when
  a `TreeNode::Boolean` is routed, emit
  `decision="route-flatten", item=<operand count + mode, e.g. "fold17:Add">,
  chosen="grouped_fuse" | "boolean_chain" | "refused"`. This is the gate that
  census-3 could not see past.
- **D2 `facts-bracket-route`** at `facts_boolean_bracket`'s arm choice:
  `chosen="shared_grouped" | "shared_fold" | "coarse_bracket"`, item = the
  fold fingerprint. `"facts"` context.
- **D3 `fuse-admission`** at `fuse_nary`'s admission: per item,
  `chosen="accepted" | "refused"`, `reason=<envelope case>`.

### FM1 — refusal attribution (the paid instance)

- **R1** `stitch_placed_operand` (mesh.rs): at the `stitch_solid_spec` map_err
  site, CARRY the stitcher's error (its Display, truncated to 200 chars)
  into the `envelope_refuse!` detail string, and add the operand identity
  (index within the fold, solid kind, bbox fingerprint). Same at the
  depth-1 non-part arm (mesh.rs:381) — operand index + what was encountered.
  **No other `.map_err(|_| …)` on the mono path may be introduced; if you
  find another one ON THE NAMED PATH, fix it the same way and list it in
  RESULT.**
- **R2** `RefusedPayload` and `UnresolvedPayload` (python.rs) gain
  `#[serde(default)] pub extensions: BTreeMap<String, serde_json::Value>`
  (serialized as `"extensions"`). `refusal_payload_value` (bd_bridge.rs)
  puts `bc076_wiring` under `extensions["bc076_wiring"]` (keep the existing
  top-level facts-payload emission in `bd_facts` unchanged). The frozen
  round-trip in `marshal_refused`/`marshal_unresolved` then preserves it.
  Round-trip tests REQUIRED (see below) — this is the test class the
  WIRE-EMIT-1 worker should have been asked to write.

### FM3 — skip records at short-circuits

- **S1** the facts-cache hit short-circuit in `bd_facts` (before
  `tree_facts_uncached` runs): `decision="facts_cache_hit",
  item=<content key>`, context `"facts"`.
- **S2** the realization-memo consult hit (`realized_result_of`) on the mono
  fold path: `decision="realization_memo_hit", item=<root key>`, context
  `"emit"`.
- **S3** `materialize_fuse_base`'s part-base no-op and nested-chain skip:
  `decision="fuse_base_skip", reason="part_base" | "nested_chain"`.
- **S4** the BO-010 demotion to `fold_budget_bracket`:
  `decision="coarse_demotion", reason="budget_kind_deviation_uncertified"`.
  A warm run must never look like a cold one, and a demotion must never look
  like a measurement.

All records go through ONE new telemetry helper (telemetry.rs, next to the
existing record seam), LOOK_TRACE-gated, single-line JSON. Unit tests pin the
line format and the gating (unset LOOK_TRACE emits nothing).

## Five sections

1. **Claim.** After this packet, one census run of f1/monocoque answers, from
   emitted records alone: which arm every declared mono gate took (per
   context), which operand the admission refused, and the stitcher's own
   reason — no source reading. Failure attribution cost drops from
   cross-file archaeology to reading the run record.
2. **Causal chain.** L1 the helper + schema land and are unit-pinned -> L2
   the gates emit decision records on the real row -> L3 the refusal carries
   operand identity + inner reason through the marshal (extension slot) ->
   L4 the census record contains them (stderr trace, driver-archived) -> L5
   the pre-registered table reads.
3. **One observable per link.** L1: the unit tests. L2/L3/L4: `rdr_v1` lines
   in the census stderr — D1 chosen=grouped_fuse in facts context, D3 with
   `operand.index`, the refusal `detail` containing the stitcher's message.
   L5: the table below.
4. **Pre-registered outcome table.**
   - (a) D1 shows `chosen=grouped_fuse` (facts context) + D3 refused with a
     named operand index + the refusal detail carries the stitcher's inner
     reason -> attribution complete; the rational-flux packet authors
     against the named operand. SUCCESS (the mono verdict itself stays
     `refused` — this packet does not and must not flip it).
   - (b) D1 shows `chosen != grouped_fuse` in the facts context -> the
     FACTS-ROUTE-1 routing regressed or an unrecorded gate intercepts. That
     is a routing fact, not an emission fact: STOP, file the manifest.
   - (c) The refusal detail is still generic -> the inner error carries no
     Display, or the anchored site moved. File the site list; do NOT widen
     the refusal vocabulary.
   - (d) Zero `rdr_v1` lines in the census stderr -> the LOOK_TRACE arming
     or the helper broke; harness failure, not a result.
5. **Real-data run.** The orchestrator census (ceiling 120, 2 runs) at
   merged HEAD; the `rdr_v1` lines quoted in adjudication. The
   pre-registered determinism bar: the rdr manifest (folded, order-free) is
   part of the compared payload; timing fields are not.

## Done-when

- fmt green; `cargo check -p truck123d --locked --all-targets` green at
  `-j 2` (cargoq shim, pinned target dir).
- New unit tests green: the telemetry record format + LOOK_TRACE gating; the
  marshal round-trip tests (an unknown payload key survives
  `marshal_refused` into the exception attribute; `bc076_wiring` reaches the
  exception's payload via `extensions`).
- Battery suites green (quote counts): `bo070_ship_mono`, `bo060_consumers`,
  `bo061_probe_policy`, `bc076_wiring`, `bo071_tangency_probe`.
- `python loop/assembly/check.py --all` output identical (no level moves).
- The census re-run quotes the `rdr_v1` lines and the enriched refusal; the
  outcome table's row filled from real data.

## House rules and traps

Shim cargo; `CARGO_TARGET_DIR=loop/target-shared`; `-j 2`; H-3 same-line
opt-out in tests comparing floats; RESULT AT WORKTREE ROOT; **commit BEFORE
RESULT**. Write set: `truck123d/src/bd_bridge.rs` (mono path sites + the
refusal marshalling region + tests module),
`truck123d/src/bd_bridge/telemetry.rs` (the helper, next to the existing
record seam), `truck123d/src/python.rs` (the two payload structs + marshal
tests). Touch NOTHING else — no door.py, no driver, no vendor/**,
no other telemetry emitters. bd_bridge.rs is shared with the split queue:
your regions are the named sites only; re-anchor hunks by unique context, and
if an anchor moved, stop and report rather than guessing.

## Stop conditions

- Unifying the emission with an existing diag requires changing routing or
  refusal semantics -> STOP with the difference list.
- The stitcher's inner error type lacks a usable Display and adding one
  changes a public trait surface -> STOP, name the type.
- Any battery suite changes behavior beyond additive payload keys -> STOP.
