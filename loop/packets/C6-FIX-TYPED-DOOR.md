# WORK PACKET C6-FIX-TYPED-DOOR — client guard refusals marshal typed:true at the door boundary

Status: **READY** (authored 2026-10-13; owner-directed fix of the
SURVEY-SEAM-EVIDENCE event `typed-refusal-swallowed-at-client`). The
map's C6-typed-door post now REQUIRES this: "a refusal crossing the
door boundary marshals with kind and payload preserved (typed:true) -
no catch-all collapse."

## The defect, measured

`loop/results/BO-070-RUN1.json`: mono's client-side guard failure
arrived as `{"kind": "ValueError", "typed": false, "message": "a
survival-cell body is buried inside the tub..."}` — the refusal KIND
is `ValueError` (generic) and the structured payload (which fuse,
which bodies, the face arithmetic) is flattened into a message string.
Every kernel-side refusal marshals typed via `refusal_to_pyerr`
(bd_bridge.rs ~37315 / python.rs ~101, called from
`kernel_evidence_compose` python.rs:82 and the pyo3 entries); the
CLIENT-side guards (mono_tub.py's `_fuse_proud` et al) raise bare
Python `ValueError`s that cross the door untyped. The asymmetry costs
an instrument packet every time a client guard fires.

```yaml
id: C6-FIX-TYPED-DOOR
class: mechanical
crates: [truck123d]
write_allow:
  - truck123d/src/python.rs
  - corpus/ttc/door.py
links: [C6-typed-door]
target_level: 2
```

## Task

1. **The client guard exception type.** `corpus/ttc/door.py` defines a
   typed guard exception — e.g. `class ClientGuardError(Exception)`
   carrying `verb`, `phase="client_guard"`, `guard=<name>`, and the
   guard's structured payload (a dict) — and the client guard sites
   (`_fuse_proud`'s two raises at mono_tub.py:717/719, and any sibling
   guards the door's rows define) raise it instead of bare ValueError.
   Grep the row trees for `raise ValueError` inside guard functions
   and convert the GUARD sites only (row-authoring errors elsewhere
   keep their semantics).
2. **The door boundary mapping.** Wherever the door catches client
   exceptions to build the census refusal payload (the path that
   produced `{"kind": "ValueError", "typed": false, ...}`), map
   `ClientGuardError` to `{"kind": "ClientGuard", "typed": true,
   "guard": ..., "payload": {...}}` — preserving the structured fields.
   Other exception types keep today's behavior (no widening).
3. **The kernel side needs nothing** — `refusal_to_pyerr` already
   marshals kernel refusals typed; this packet is the client-side
   complement so BOTH refusal origins arrive typed.
4. **No behavior change beyond typing:** the guard still fires on the
   same condition, the row still refuses, the message text survives
   (as a field, plus the structured payload).

## Callers

- Assembly-map link: C6-typed-door (row-census). This packet IS the
  post's fix; target_level 2 (the door boundary marshalling exists and
  preserves kinds).
- Production callers: the census driver's refusal-payload path and
  every row run's client guards.

## Five sections

1. **Claim.** A client guard failure marshals `typed:true` with its
   structured payload; the census's `door_refusal_payload` for a guard
   failure carries `kind=ClientGuard`, the guard name, and the
   arithmetic fields — diagnosable without an instrument packet. Zero
   behavior change otherwise.
2. **Causal chain.** L1 the guard sites raise the typed exception ->
   L2 the door boundary maps it preserving fields -> L3 the census
   payload carries them -> L4 the map post's `typed:true` holds.
3. **One observable per link.** L1: the converted raise sites (grep
   count). L2: the mapping code. L3: a unit test (or the orchestrator's
   census rerun) showing the typed payload. L4: the map post text.
4. **Pre-registered outcome table.**
   - (a) A guard site cannot be converted without changing row
     semantics -> leave it bare, list it in RESULT (partial conversion
     is acceptable; the mono guard is the required one).
   - (b) The census payload shape changes such that the census driver's
     parser breaks -> fix the parser alongside (same packet; it is
     harness).
   - (c) A kernel refusal loses typing after the change -> the kernel
     path was touched; revert that part.
5. **Real-data run.** The orchestrator's §4 census rerun at this
   packet's merged HEAD quotes the guard payload (if the guard fires
   again) with `typed:true`; if the row constructs first (BO-072's
   fix), the payload evidence comes from the unit test instead.

## Done-when

- `cargo fmt --all -- --check` green; `cargo check -p truck123d
  --locked --all-targets` green at `-j 2` or lower.
- The census driver's row parse is green on the archived census JSONs
  (no parser regression).
- `python loop/assembly/check.py row-census` levels unchanged (quote
  both tables; C6 stays 2).
- The converted mono guard site(s) + the door mapping + the typed
  payload field, with a unit test or a quoted real run.

## House rules and traps

- `corpus/ttc/door.py` is HARNESS (the orchestrator's jurisdiction) but
  this packet owns it — the write set covers it; do not touch other
  corpus files.
- RESULT.json AT THE WORKTREE ROOT; commit BEFORE writing it.
- All cargo through the shim; `CARGO_TARGET_DIR` pinned; `-j 2` or
  lower.

## Stop conditions

- The typed payload would change a row's PASS/FAIL semantics -> STOP
  (typing is metadata, never a behavior change).
