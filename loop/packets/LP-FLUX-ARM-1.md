# WORK PACKET LP-FLUX-ARM-1 — arm the dead A4W arc direction: certified contact-arc tangents drive the flux scheduler's transverse split

Status: **READY** (authored 2026-09-29 at HEAD 6971f413). Class: design
(perf, SCHEDULE-ONLY). Audit basis: session 64's line-level audit — the
boolean-volume flux scheduler (`integrate_patches_global`,
bd_bridge.rs ~18823) is the measured hot path past the ROUTE-3 frontier
(26k+ refinements, ~3.8ms each, wall past 600s in refine), and its
refinement COUNT is inflated because the contact band refines
ISOTROPICALLY: `arm_certified_arc_direction` (bd_bridge.rs ~17807) has
ZERO callers — the landed A4W transverse split
(`ParamCell::transverse_split`, Corollary 18.1, ~13945) is dead-armed.

## The mechanism being activated (already in the tree, verified)

`ParamCell::refine(direction)` (bd_bridge.rs ~13989): with a certified
`Some([du, dv])` the split follows the arc (children shrink NORMAL to it,
~13982-13988); with `None` the landed isotropic `split()` runs. The
docstring states the soundness contract verbatim: "The schedule selects
refinement geometry only: it never decides a bracket, a verdict or an
acceptance, so every certified result is schedule-independent."
Isotropic refinement of a thin contact band multiplies the cell count by
band AREA; transverse refinement grows it by arc LENGTH × depth — the
audit's ~5-50x count lever.

## Design (all decisions pre-made; the worker churns)

**Producer — certified arc samples per task.** After the cover build and
BEFORE the refine loop, for each `GlobalPatchTask` whose contact cover is
nonempty: consult the LANDED pair machinery on
`(task.patch, candidate q)` through the existing `PatchCharPair` adapter
(bd_bridge.rs ~21435, impl ~22495) — `characteristic::seed_pair` on the
4D box (the task's contact-cover bbox in (u,v) × q's full unit (s,t)
domain). Every certified seed of that consult is a point OF the contact
arc; its tangent is the landed `characteristic::cofactor_tangent_point`
(characteristic.rs ~10740, pub). The parameter-plane direction for p's
split is the (u,v) components of τ* (the contact curve's tangent
projected to p's plane). Collect per task a deterministic bounded list
`arc_samples: Vec<([f64;2], [f64;2])>` — (center, direction), cap 32
samples per task, first-certified-first order, NO re-sorting.

- Consult budget: one `seed_pair` consult per (task, contact candidate),
  capped at the 4 nearest-cover candidates (deterministic order:
  candidate index ascending). The consult inherits the landed
  `CharacteristicConfig` defaults. A refused consult contributes NO
  samples — never a fallback direction.
- A sample is CARRIED only with its certified seed; a float proposal
  never yields a direction (house rule).
- Counters: `arm_tasks_consulted`, `arm_samples`, `arm_consults_refused`,
  `arm_producer_us` on a new `flux_arm_diag` trace line at integrate end
  (rendered — trap 4).

**Consumer — the pop site.** At the refine loop's split
(bd_bridge.rs ~18951): look up the NEAREST sample by cell-center
distance in (u,v) (deterministic: strict `<` with first-index tie-break).
Pass `Some(direction)` to `item.cell.refine(direction)` when a sample
exists and its (u,v) tangent norm ≥ 1e-12; otherwise `None` (the landed
isotropic path). Staleness guard, pre-made: add `transverse_count: u32`
to `GlobalCell`; after 4 consecutive transverse splits force ONE
isotropic split (resets the counter) — the arc bends, the direction goes
stale, the isotropic split re-localizes it. The per-patch loop at ~25049
keeps its landed behavior (do not touch it — one site this packet).

**The bookkeeping the arming must NOT disturb:** `arm_certified_arc_direction`/
`clear_certified_arc_direction`/`certified_arc_direction` (the thread-local)
stay LANDED and UNCALLED — the consumer passes the direction directly as an
argument at the one refine site; no thread-local traffic. (If the worker
finds a blocker, the thread-local arm/clear around the integrate call is
the documented fallback — say which in RESULT.json.)

**Soundness posture.** This packet changes the SCHEDULE ONLY: split
geometry per A4W. The acceptance test (`width <= target_width`), every
bracket, every refusal kind, every tolerance are untouched. The
certificates remain valid regardless of split geometry. Consequences,
stated honestly: `SchedulerStats.refinements` and the certified bracket
ENDPOINTS are expected to CHANGE (different partitions) — the MEMO-1-era
bit-identity bar does NOT apply here and must not be asserted. The bars
that DO apply: (i) every fixture's certified bracket CONTAINS the true
analytic value within the requested tolerance; (ii) the ARM and pre-ARM
certificates of the same fixture OVERLAP (|value difference| ≤ width_ARM
+ width_pre); (iii) determinism: two runs at the same HEAD are
counter-identical (excluding wall keys); (iv) the unarmed paths (pairs
with no samples) are byte-identical to the landed behavior.

## Cost model (the cost-model law)

Producer: ≤ 4 consults/task × tasks × seed-consult cost, bounded and
amortized — predicted ≤ 10% of the refine phase's wall. Consumer: the
refinement count drops by the band aspect ratio (measured queue widths
put the band's tangential extent orders of magnitude above its normal
width): predicted 26k+ → 1-5k refinements to the same `target_width`,
i.e. ~5-25x on the refine phase even after the producer cost. FALSIFYING
COUNTERS: `refinements` in `SchedulerStats` (the decisive one), 
`flux_arm_diag` sample/consult counts, wall per run. If `refinements`
does not DROP materially, the packet failed — do not tune the tolerance
or the caps to force the number.

## Pass criterion

Fixtures green + the booked post-landing census (the 2B recipe, stripped
release, recorded numbers): the row's wall falls materially below the
600s ceiling and `refinements` drops vs the MEMO-1-era run at the same
options; the determinism bar (2 runs) enforced by the driver.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --all-targets` green;
   qtest green; clippy clean on the diff. Known pre-existing failure:
   `atlas_integrate_fold::two_cluster_union_decomposes_and_sums` (union
   volume 17 vs 16) — REPRODUCED at pre-merge HEAD 4de481c4 and recorded
   in the LEDGER; outside this write set; does not block.
2. Fixtures in `tests/lp_flux_arm1.rs`: (i) a synthetic pair with a
   straight contact arc completes with `refinements` MATERIALLY below
   the pre-ARM count on the same fixture (record both numbers in
   RESULT.json) and the certified bracket contains the analytic value;
   (ii) ARM vs pre-ARM certificates overlap (the stated bar); (iii) a
   pair with NO certifiable arc (all consults refused) runs the landed
   isotropic path byte-identically (equal-or-grown); (iv) the staleness
   guard fires on a curved-arc fixture (a `transverse_count` reset is
   observable in the counters or the trace); (v) determinism: repeated
   runs identical; (vi) the float-proposal guard: a consult whose seeds
   are all uncertified contributes no samples.
3. RESULT.json at the worktree root. COMMIT BEFORE writing RESULT.json.
   The RESULT.json `"status"` field MUST be exactly `"done"` (lowercase)
   — the operator's landable-status list is closed; a custom token
   stalls the overnight loop. All cargo invocations go through the
   queue (the `cargo` on PATH IS the queue shim). Do not invoke cargo
   by absolute path; do not unset the shim. Write RESULT.json at the
   WORKTREE ROOT, not loop/results/.

```yaml
id:          LP-FLUX-ARM-1
contract:    [LP-FLUX-ARM-1]
class:       design
crates:      [truck123d]
needs:       []
depends_on:  [LP-FLUX-MEMO-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_flux_arm1.rs
  - probe_out/
  - loop/results/LP-FLUX-ARM-1.json
read_allow:
  - loop/results/LP-TANGENT-ROUTE-3-CENSUS.json
  - loop/results/LP-FLUX-MEMO-1.json
  - docs/SEED_BOTTLENECK_THEORY.md
tests_required: [truck123d/tests/lp_flux_arm1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn arm_certified_arc_direction' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 5, cmd: "grep -cE 'certified_arc_direction' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE 'fn integrate_patches_global' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 4, cmd: "grep -cE 'PatchCharPair' truck123d/src/bd_bridge.rs"}
  - {id: A5, min: 1, cmd: "grep -cE 'fn contact_bracket' truck123d/src/bd_bridge.rs"}
  - {id: A6, min: 3, cmd: "grep -cE 'transverse_split' truck123d/src/bd_bridge.rs"}
  - {id: A7, min: 3, cmd: "grep -cE 'characteristic::seed_pair' truck123d/src/bd_bridge.rs"}
  - {id: A8, min: 1, cmd: "grep -cE 'struct GlobalCell' truck123d/src/bd_bridge.rs"}
  - {id: A9, min: 1, cmd: "grep -cE 'fn cover_jobs' truck123d/src/bd_bridge.rs"}
  - {id: A10, min: 1, cmd: "grep -cE 'fn cofactor_tangent_point' truck123d/src/atlas/characteristic.rs"}
budget:      {turns: 30, ctx_tokens: 130000}
```
