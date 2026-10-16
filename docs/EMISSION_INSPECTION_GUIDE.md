# The emission inspection guide — census data, the pipeline maps, and the theory spec

Written 2026-10-14 after the FACTS-ROUTE-1 census (the mono verdict run). Three
parts: **I** today's findings (the evidence that motivated this document), **II**
the inspection guide — everything an auditor (human or external agent) needs to
read an emitted run against the theory without archaeology, **III** the
restructuring plan for the emission wiring itself.

The audience is someone with the repo but no session memory. Every claim below
names the file or command that re-derives it.

---

## Part I — Findings of 2026-10-14 (the FACTS-ROUTE-1 census)

### What landed

- **FACTS-ROUTE-1** (merge `bd1f30d0`, bookkeeping `276458de`): the facts
  walk's boolean materialization routes through the shared realization chain
  (`memo -> realize -> record`) instead of the private coarse arithmetic. The
  "second divergent walk" (`facts_boolean_bracket` short-circuiting folds to
  `fold_budget_bracket`) is unified.
- **WIRE-EMIT-1** (merge `3840cd14`, bookkeeping `3b20812b`): the tree-walk
  routing counters (`bc076_wiring`) emit unconditionally — zeros are evidence —
  and ride both the facts payload and the typed refusal payload. Note: the
  packet forked from a pre-SPLIT-M3 base; the orchestrator re-anchored its five
  hunks onto the telemetry-facade `bd_bridge.rs` by scripted patch.

### The census verdict (outcome (c) of the pre-registered table)

`loop/results/FACTS-ROUTE-1-RUN1.json` — the real f1/monocoque row through the
door at HEAD `3840cd14`, pyd rebuilt and sha-pinned (HEAD stamped in the run
record), 2 runs, ceiling 120s:

- **verdict: refused, DETERMINISTIC.** Both runs: `E_UNSUPPORTED_ENVELOPE`,
  `envelope: non_canonical_carrier`, `verb: fuse`, `carrier: grouped_fuse`,
  `phase: admission`, `typed: true`. Wall 16.6s / 4.5s — no ceiling.
- **What this proves:** the facts walk now routes through the shared grouped
  fuse (`carrier: grouped_fuse` in the refusal is the routing evidence — in
  census-3, archived in `loop/results/BO-070-RUN1.json`, the grouped fuse never
  appeared at all and the private walk invented brackets that reached the
  client guard). The kernel now refuses honestly at admission where the old
  facts walk silently "succeeded" with unearned numbers. That is outcome (c):
  *the shared chain refuses where the private walk succeeded — the refusal IS
  the honest verdict; the fix is the named stage's packet.*
- **`fuse_obs_diag` is absent, with an in-table explanation** — the fuse
  refuses at admission, before its diag emission point. This is NOT outcome
  (d); no stop, no new site to file.
- **The named stage:** the grouped fuse's admission demands envelope/flux
  certification for the mono chain's swept carriers
  (`envelope_diag ... sites=[truck123d\src\bd_bridge\mesh.rs:387]`). This is
  the rational-flux/envelope certification family — the same capability class
  BC-090 adjudicated as unauthored (see `loop/results/BC-090.json`,
  `spec_gap`). The next packet on this line is that family's authoring.
- **C6-FIX confirmed working:** `typed: true` reaches the door (census-3's
  `typed: false` harness gap is closed).

### The seam defect found (the reason Part III exists)

`bc076_wiring` never reached the door's refusal payload despite
`refusal_payload_value` inserting it (unit-proven). The chain:

1. `bd_bridge.rs` `refusal_to_pyerr` -> `refusal_payload_value(&marshaled)`
   builds the payload `serde_json::Value` and inserts `bc076_wiring`
   unconditionally. Correct (unit tests `bc076_wiring_block_*` pass).
2. `python.rs` `marshal_refused` then does:
   `let payload: RefusedPayload = serde_json::from_str(payload_json)?` —
   deserializing into the **frozen `RefusedPayload` struct**, which has no
   `bc076_wiring` field — and re-serializes **that struct**. The additive key
   is silently dropped at the typed round-trip.
3. `door.py` `_error_record` copies `exc.payload` verbatim, `_augment_refusal`
   does not touch it — so the drop is exactly at step 2.

The worker tested the helper (step 1), not the production path through step 2.
This is the recurring "tested the helper, not the seam" class (ORCHESTRATOR
"Observable integrity" rule 6). Fix in Part III, item 1.

### Bridge refactor status (asked and answered 2026-10-14)

`docs/BD_BRIDGE_SPLIT_PLAN.md` plans 9 modules. **Landed: 4** — `mesh.rs`
(2,399 lines), `boundary.rs` (1,072), `spline_math.rs` (5,116),
`telemetry.rs` (1,437); `bd_bridge.rs` is 42.6k -> **31,787 lines**. Remaining:
`tree.rs`, `vocab.rs` (M4-VOCAB registered READY), `membership/` (the big
move, ~22k lines, 321 `super::` sites), `pyo3.rs`, `tests.rs`.

---

## Part II — The inspection guide

### 0. Orientation (two minutes)

- The program: a native constructive-geometry kernel (GLB/STL/STEP -> rendered,
  verified mesh) built under an autobuild loop. Kernel code lives in
  `vendor/truck/**` + `truck123d/`; the Python "door" (`corpus/ttc/door.py`)
  is the client boundary rows run through.
- Authoritative state: `loop/STATE.md` (program status — read first),
  `loop/LEDGER.jsonl` (per-packet record, one JSON row each),
  `loop/PACKETS.jsonl` (registry), `loop/results/` (banked run records).
- The owner's non-negotiables: a row's volume is **never** a gate; `unverified`
  is never reported as `constructed`; the 120s row ceiling is a measured
  verdict, never a reason to raise the cap; every landed packet has a merge SHA
  that is an ancestor of `integration/kernel-bg`.

### 1. The theory-spec stack (read in this order)

| Doc | What it is | When to read |
|---|---|---|
| `docs/CONSTRUCTIVE_GEOMETRY_KERNEL_SPEC_V2.md` | the kernel theory (denotation, realization, refusal semantics, margins) | for the mathematics |
| `docs/BOOLEAN_BUILDOUT_BUILD_SPEC.md` + `docs/BOOLEAN_BUILDOUT_ASSEMBLY_MAP.md` | the boolean program: stage graph, §4 outcome test, IB/IC adjudication tables | for what "constructed" means |
| `docs/SEMANTIC_PIPELINE_MAP_SPEC.md` | the map/checker design: seams, verification levels 0-5, typed carriers, execution certificates | for how wiring claims are graded |
| `docs/ROUTE_DECISION_RECORD_SPEC.md` | the emission design: decision records, stage-entry records (§5.1), per-context manifests, expectation checking | for how runs should report themselves |
| `loop/assembly/*.yaml` | the four live pipeline maps (mono, row-census, spline-bool-core, membership-funnel) — machine-readable stage/link graphs | always; they are the denominator |

### 2. The checker (the only source of wiring claims)

```console
python loop/assembly/check.py --all
```

Prints the link x level table per pipeline. Levels: 0 declared, 1 exists,
2 statically called, 3 executes on the fixture, 4 does its job on real data,
5 outcome. **A pipeline's level is its weakest link.** No prose (STATE, ledger,
packet, or this guide) may claim a level the checker did not print. The map
YAML is the denominator: every link's `caller`/`callee` are fully qualified
symbols; `post` is the observable a seam probe must satisfy.

### 3. Reading a census run record

Census records live in `loop/results/<ID>.json`. **Schema v3**
(`"schema": "census-run.v3"`): any field addition bumps the version and appends
here, so this table is the field index (emission guide Part III items 3-4). Top
level: `schema`, `id`, `verdict` (one of `constructed | constructed_with_notes |
not_built | unverified | refused | ceiling | nondeterministic | facts_mismatch |
oracle_mismatch`), `realize`, `runs[]`. Per run:

| Field | Meaning |
|---|---|
| `wall_s`, `hit_ceiling`, `ceiling_s` | timing; the 120s cap is the owner's measured-verdict line |
| `returncode`, `door_ok` | the door process result |
| `door_refusal_code`, `door_refusal_payload` | the typed refusal: `kind`, `refusal_code`, `typed`, `verb`, `carrier`, `phase`, `client_site`, `message`, `payload` (additive v2 fields; v1 consumers parse `kind`/`message`/`payload`). Under `--realize` the `payload` is the E-R5 two-namespace shape `{kernel, client, extensions}`; `kernel` is the serialized realize `Refusal` (`stage`, `node`, `leaves`, `backing`, `kind`, `property`, `evidence`, `partial`) |
| `facts` | the kernel facts block returned on success (volume/bracket are REPORTED, never gates) |
| `trace_projection`, `counters` | the folded `[trace] ..._diag` lines from stderr (grep-class today; Part III item 2 replaces this) |
| `op_trace` | the door-side operation inventory (recorded at call sites, so pre-refusal ops are never blind) |
| `oracle` | (v3, G10) the V1 sample counts `{samples, certified, mismatches}` the native runner reports on a constructed row; absent means not run |
| `stderr_full` | the complete trace; search for `_diag` lines and `stage_*` boundaries |
| `result_stl_sha256` | the emitted mesh hash (determinism + changed-output checks) |
| `stackdump_tail` | the call stack on a ceiling run |

The **`realize` block** (v3, RZ-32) is the R9-marshal view of the row:

| Field | Meaning |
|---|---|
| `first_unpassed_stage` | the realize stage a refused run stopped at (the `kernel.stage` of the refusal); `null` when none was reported. The G12 progress readout a realize-program packet quotes before/after in its ledger row |
| `refusal.kernel`, `refusal.client` | the E-R5 two-namespace payload of the typed refusal (`null` on the legacy path) |
| `stage_records[]` | one terminal stage record per run: `{run, passed, stage, node, backing, kind, property}`. The RDR §5.1 stage-entry record stream is not landed, so the driver records the one stage fact the door emits and never invents stages |
| `oracle` | (G10) `{samples, certified, mismatches}`; a mismatch on a `constructed` row sets the verdict `oracle_mismatch` |
| `determinism` | (G11) `{compared, equal, differing_runs}` |

**Determinism bar (G11, the E9 fix):** two runs must agree on their FULL
records minus timing-shaped fields, **refused runs included** — the typed
refusal payload is compared in full. The exclusion list is named field-by-field
(never a whole block) in `loop/scripts/census_row_driver.py` (`TIMING_KEYS`,
`RUN_LOCATED_KEYS`, `DIAGNOSTIC_TEXT_KEYS`, `NON_CONTENT_KEYS`); any difference
sets the verdict `nondeterministic`.

Re-derive any census yourself:

```console
python loop/scripts/census_row_driver.py --row f1/monocoque `
    --out loop\results\MY-RUN.json --id MY-RUN --ceiling 120 --runs 2 --realize
```

The driver builds the release pyd from the current tree (HEAD is stamped and
sha256-recorded in the record — always check the run's HEAD matches the commit
you think you are auditing), stages it, and runs the door row twice. `--realize`
arms the door's `LOOK_REALIZE=1` route (the realize pipeline, R9-marshal), so
the record's `realize` block is populated; without it the record still carries
the block, with the legacy path's `null` namespaces.

### 4. The inductive method (emitted data vs theory)

The loop's core epistemic move: **the map declares; the run emits; the diff is
the finding.** Concretely:

1. Read the pipeline's map YAML (`loop/assembly/mono.yaml`) — the declared
   stage list and each link's `post`.
2. Run the checker (`check.py`) — the static half.
3. Run or open a census record — the dynamic half: `door_refusal_payload`
   names the verb/carrier/phase where execution stopped; `trace_projection`
   counts which `_diag`/`stage_*` emitters fired; `op_trace` shows what the
   authoring layer attempted.
4. The anomaly classes (RDR spec §5.1): a declared stage whose entry record
   never appears in the context the map says must traverse it; a decision
   record's arm counts contradicting the map's expectation; a refusal whose
   `phase`/`carrier` disagrees with the link the map names as next.
5. Quote field paths, not prose summaries, in any adjudication.

Worked example (2026-10-14): map says L8-fuse-on-trimmed is the mono fuse's
path; census emits `carrier: grouped_fuse, phase: admission` refusal ->
execution REACHED the grouped fuse but stopped INSIDE it (admission), before
the diag point. That single field path decided the pre-registered outcome (c)
without reading any code.

### 5. For an external audit agent

The two design docs flagged ready for external audit are
`docs/SEMANTIC_PIPELINE_MAP_SPEC.md` and `docs/ROUTE_DECISION_RECORD_SPEC.md`
(their §9 / "stated for the auditor" sections carry the authors' own known
limits). Audit inputs: the specs + `loop/assembly/*.yaml` + the checker + any
census record in `loop/results/`. The audit question that matters most: **do
the maps' declared stages and the emitted records compose into a closed
accounting** — can any execution path exist that neither a stage-entry record
nor a refusal explains? (RDR §6's expectation checking is the designed
instrument; it is designed but NOT yet landed — see Part III.)

---

## Part III — Restructuring the emission wiring (the archaeology tax)

Today's session paid a real archaeology bill: a correctly-landed emission
(WIRE-EMIT-1) was silently eaten two layers below its test, and diagnosing that
required reading four files across the seam. The tax has four sources. Each
fix is small; together they make "emitted data vs theory spec" a direct
comparison instead of an investigation.

### 1. Round-trip-safe payloads (kills the silent-drop class)

**Rule: a payload that crosses a seam may never be re-serialized through a
frozen struct it was not produced from.** `marshal_refused` deserializes the
enriched JSON into `RefusedPayload` and re-serializes the struct — additive
keys die there. Fix: give every frozen payload struct an additive extension
slot:

```rust
#[serde(default)]
pub extensions: BTreeMap<String, serde_json::Value>,
```

(or, where the Value is already in hand, pass the raw Value through instead of
the typed round-trip). **Enforcement:** one unit test per marshaling site that
round-trips a payload carrying one unknown key and asserts it survives the
exception attribute. This is the test the worker should have been asked to
write; packet templates should require it for any emission-touching packet.
Sites to cover: `marshal_refused`, `marshal_unresolved`, any other
`from_str::<Frozen>` -> `to_value` round-trip (grep for the pattern).

### 2. Records, not grep-text (kills the stderr regex tax)

Diagnostics today are `[trace] name_diag k=v k=v` lines re-parsed per consumer
by fragile regexes (`census_row_driver.py`'s `parse_trace`). The RDR spec
(already authored) replaces this: one JSON record stream — decision records at
decision sites, **stage-entry records** `{stage_id, item, context, order}` at
every declared stage boundary (§5.1) — written to the run file and folded at
run end into **per-context manifests** (never merged across contexts; a
grouped execution in one walk must not mask sixteen binary chains in another).
The driver-side aggregation into `stage_execution` is already booked as
WIRE-EMIT-1's driver-side half (harness, no packet). Land that, then migrate
the `_diag` emitters the census actually consumes to record emissions; retire
the regexes as each migrates.

### 3. The denominator check (makes the inductive step mechanical)

`check.py` knows the declared stages; the run record knows what executed. The
missing instrument is the join: after folding, emit one `map_audit` block into
the run record — per context, declared stages vs entered stages, plus
expectation outcomes (RDR §6) — so every census record carries its own
declared-vs-executed diff. An auditor then reads one field instead of running
archaeology, and the loop's own verdicts can quote it. This needs no kernel
change; it is collector + driver work against the RDR record stream.

### 4. A schema version on every run record

Census records accrete fields; consumers re-learn the layout each session. Add
`"schema": "census-run.v3"` and keep the field index in one place (Part II §3
is the current index). Any field addition bumps the version and appends to the
index; the determinism exclusion list stays in the driver.

### Sequencing

1. (now) The marshal seam fix — one field + two round-trip tests; unblocks
   every future refusal diagnosis. Pairs naturally with the next
   bd_bridge-adjacent packet to avoid a second conflict on the same regions.
2. (next) The driver-side `stage_execution` aggregation (already booked).
3. (then) The RDR record stream + collector + `map_audit` block, behind the
   LOOK_TRACE-class arming so the unset path stays byte-identical.
4. (ongoing) Migrate `_diag` emitters to records as each is next consumed;
   never bulk-migrate unconsumed emitters.

### What this buys

The next mono question — "did the grouped fuse execute, what did it consume,
why did it stop?" — becomes: open the run record, read `stage_execution` and
`map_audit`, compare against `mono.yaml`. No grep, no cross-file tracing, no
frozen-struct surprises. That is the inductive loop the theory spec wants:
each run either confirms the map's expectation or names the exact stage,
context, and arm that broke it.
