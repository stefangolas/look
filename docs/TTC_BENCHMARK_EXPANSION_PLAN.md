# TTC benchmark expansion plan — w16, moonwatch, motorbike (+ qdd_actuator rider)

**Status:** BOOKED 2026-09-22, owner-directed. Row-unregistered until the
trigger fires; rows `TTC-*-VENDOR` in `loop/PACKETS.jsonl` carry the booking.

## Goal

Extend the corpus (`corpus/ttc/trees`) with the three upstream models that hit
the empirically-unstressed geometry classes of the current rows, after the
current staged rows unlock. The unstressed classes (the "gap cases", numbered
as in the session-59 discussion):

| # | class | today's coverage |
|---|---|---|
| 1 | helical/screw sweeps (threads, springs) | **zero** |
| 2 | gear teeth / high-root periodic booleans | zero (root counts so far are car-body scale) |
| 3 | text / engraving / finishing profiles (tiny-edge extrudes) | zero |
| 4 | variable-section sweep (not loft) | **zero** — every tapered corpus body is a loft |
| 5 | fine-precision regime (<1 mm radii, micron mesh tolerances) | unproven below car-scale mm |
| 6 | thin-wall shells / sectioned castings | untested at wall thickness |
| 7 | alpha/transparency render path | zero (hypercar glazing staged at the kernel boundary) |
| 8 | STEP-import door rows | zero (thang010146 upstream only) |
| 9 | tri-count ceiling (500k+) | max enrolled row ~100k |

Per-model coverage: **w16** hits 1/2/3/5/6/9; **moonwatch** hits 1(mainspring
barrel, verify)/2/3(heaviest — perlage, Geneva stripes, printed tracks)/5/6/9;
**motorbike** hits 1(coil springs)/4(curved-path spline-swept tubes)/9;
**qdd_actuator** (rider, tiny) pushes 2 to 153-occurrence scale — the hardest
known stress for the newly landed TOPO-3 union-find ledger.

## Trigger (hard prerequisite)

**The G1 unlock: the swept-carrier boolean cells of
`docs/OP_CAPABILITY_MATRIX.md` (cells 1-3, 5-6) flipped `certified`**, which is
what unlocks the currently staged f1/hypercar rows ("full row unlock on current
rows", owner directive). Until then this plan is dormant: rows stay BLOCKED,
nothing is vendored. Rationale (program law): enrolling rows whose first
refusing op is a known typed refusal buys no new information and muddies the
SKIPS record.

## Phases

### Phase A — vendor (one corpus commit, one pinned upstream commit)

- Re-pin upstream `earthtojake/text-to-cad` to current HEAD; vendor
  `models/w16`, `models/moonwatch`, `models/motorbike`, `models/qdd_actuator`
  into `corpus/ttc/trees/` verbatim (license headers byte-preserved,
  PROVENANCE.md updated with the new commit + file table). The existing trees
  stay at `c222e5da`-derived content; if upstream rebased them, diff first and
  record any drift in PROVENANCE.
- Post-vendor grep audit: confirm w16 `lib/fasteners.py` models genuine helical
  threads (case 1 claim) vs simplified shanks; confirm moonwatch
  mainspring/barrel is a real coil; both are booking claims, not yet measured
  facts.
- No kernel or harness code changes in this phase.

### Phase B — OCC reference recording (before any row enrolls)

- `corpus/ttc/record_references.py` / `batch_references.py` fan-out, 4-8 wide,
  quiet machine (OCC nondeterminism under load — paid trap), every candidate
  `lib/` entry per tree. w16 declares `mesh_tolerance=0.0006` — record facts
  at the tree's declared tolerance, note deviations.
- Output: `corpus/ttc/reference/<id>.json` for every entry that builds under
  OCC, and a census of which entries refuse/hang under OCC itself (w16
  `lib/collide.py` exists — its collision gate is upstream's own, not ours).

### Phase C — admission census on our kernel (author packets on measured substrate)

- Run each recorded entry through the door under the truck engine; classify
  first-refusing op per row (the `admission_surface_audit` pattern). Every gap
  case gets an empirical row count BEFORE any capability packet is booked —
  anchors verify landed code only (H-8).
- Register MANIFEST rows staged, SKIPS reasons = the gap case each row fronts
  (e.g. `helical-sweep`, `periodic-boolean-scale`, `finishing-profile-scale`).
  The manifest is an output of progress, never tuned to green.

### Phase D — capability packets, in measured-value order

Expected classes (subject to Phase C's census; order by enrolled-row mass
unlocked per LOC):

1. **Helical sweep carrier** (cases 1; w16 springs/fasteners, moonwatch
   mainspring, motorbike coil springs) — new sweep semantics: section rotates
   along the spine. Likely the largest single LOC; a design-class packet.
2. **Periodic-boolean scale** (case 2; qdd 153 occurrences, moonwatch train) —
   may be NO new kernel packet: this is the TOPO-3/TOPO-5 program's payoff
   measured at the new scale. Book only if the census shows a semantic gap,
   not just slowness.
3. **Variable-section sweep** (case 4; motorbike) — second new carrier class.
4. **Fine-precision tolerance re-baseline** (case 5; moonwatch/w16) — possibly
   harness-side: the recorded reference tolerances and the kernel's resolution
   floor interact; expect a measurement packet before a kernel packet.
5. **Thin-wall/sectioned-cut mesh robustness** (case 6; w16 SECTIONED) —
   likely mesh/door-side, not certified-geometry.
6. **Alpha render path** (case 7) — no new tree (hypercar glazing is already
   vendored and staged); a `look` render-side capability, booked separately
   from this corpus program.

Cases 8 (STEP-import rows) and the 2D `@dxf` door class are explicitly OUT OF
SCOPE for this plan.

## Discipline carried forward

- Door runs are python fan-outs, 4-8 wide, never cargo; cargoq does not gate
  them; quiet machine for OCC determinism.
- Rows enroll as the compat surface reaches them (spec 8 staged skips);
  acceptance runs go AFTER landing, never before (owner directive).
- Every capability packet's anchors are measured on the tree that exists at
  authoring time; re-run `gen_packet --check` at dispatch.
- The vendor commit, reference recordings, and census JSONs are committed
  before any packet that cites them (untracked-spec rule).
