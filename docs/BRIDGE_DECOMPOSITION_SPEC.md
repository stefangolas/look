# BRIDGE DECOMPOSITION SPEC — bd_bridge.rs shrinkage by edge-cutting and kernel delegation

> **Historical — superseded (2026-10-14 markdown audit).** This program was superseded by `docs/CSG_REALIZATION_BUILD_SPEC.md`, the one-path realization build. Keep it as the record of what was planned, measured or proved. It is not a spec to implement, and any status line below is as of its writing. Citations here to files absent from this repo are resolved in `docs/MARKDOWN_AUDIT.md` §2.4.

Status: AUTHORED, NOT DISPATCHED. Sequencing gate in section 8. Written 2026-09-21
from a measured census (section 3); all numbers are from HEAD `ecbb5eca` and the
scripts in `loop/scripts/bridge_census/`.

## 1. Problem

`truck123d/src/bd_bridge.rs` is 25,815 lines (grown from the 19k recorded in
loop/STATE.md session 58). Twelve test suites compile it by source inclusion
(`#[path = "../src/bd_bridge.rs"]`), which makes every one of those binaries
recompile the whole file, and makes the file accrete: each wave appends rather
than decomposes. A measured use census shows the coupling is SEMANTIC, not
lexical: every compile-coupled harness closes over ~87% of the file regardless
of how many items it names. Therefore neither "delete unused code" nor
"extract the referenced items" shrinks anything; the file decomposes only by
cutting real dependency edges and delegating re-derived kernel math.

## 2. Goal / non-goals

GOAL: reduce the compile coupling of the 12 harnesses from ~310k source lines
(12 x 25,815) to ~60-90k (~70-80% cut), and leave bd_bridge.rs as a thin
executor-binding shell over decomposed subsystem leaves.

NON-GOALS: no behavior change of any kind (bit-identical verdict batteries are
the done-when of every packet here); no vendor/truck/** edits (kernel-side gaps
go through the kernel packet loop, section 7); no pyo3 binding redesign (the
deferred pyo3 translation is pre-staged by this work, not performed).

## 3. Measured facts (the census, 2026-09-21, HEAD ecbb5eca)

- 31 files mention bd_bridge; only **12 compile-couple** via `#[path]`
  (gate_lemma, lpadm_2b_candidate_ssi, lpadm_2p_seed_diagnosis,
  lpadm_boundary_extractor, lpadm_loft_admission, lp_diag_1_stage_counters,
  lp_diag_3_newton_probe, lp_diag_4_membership_counters, lp_e5_pair_census_par,
  lp_l3_sign_test, mono5_premise_probe, ssi_regime_census). **15** only
  `include_str!` it (source-pinning, zero compile cost). The rest: comments.
- Qualified references across ALL harnesses: **20 distinct items**.
  Heavy users: lpadm_boundary_extractor (12), lpadm_loft_admission (10),
  mono5_premise_probe (3). Seven harnesses reference 1 item.
- `mod membership` (inline) spans **bd_bridge.rs:10545-21779 = 11,235 lines,
  45% of the file**. `mod tests` = 3,221 lines inline at :22595.
- Per-harness transitive closure: **~22,492 lines (87%) for EVERY compile-
  coupled harness** - the file is one strongly-connected blob around
  membership. Name-level extraction alone cuts ~13%.
- Kernel duplication: 5 exact-name fn collisions with LOW body similarity
  (`bernstein_basis` jac 0.25-0.29, `loft_sections` 0.16, `extract_patches`
  0.04, `funnel_pair`, `ring_point`) - same names, NOT drop-in equivalents.
  Zero renamed duplicates at token-Jaccard >= 0.55 (196 bridge fns vs 3,552
  kernel fns scanned). Subsystem shadowing (bridge hits vs kernel files):
  Bernstein machinery 214 hits, convex hull 156, Box3/AABB arithmetic 162,
  determinants/minors 43, volume-certify 36. Conclusion: SUBSYSTEM-LEVEL
  parallel evolution, not copy-paste; delegation candidates are selected by a
  bit-identity audit, never by name.

## 4. Wave BD-1 — membership decomposition + tests eviction (behavior-neutral)

One packet. Pure edge-cutting, no kernel dependency.

- Convert `mod membership` (11.2k lines) into decomposed leaves following the
  established `atlas_*` #[path] leaf pattern (std-only or bridge-local, narrow
  interfaces): subdivision engine / counter+census vocabulary / typed refusal
  vocabulary / tree facts / volume rings. The leaf split must make the
  vocabulary leaves NOT depend on the engine leaves.
- Evict `mod tests` (3.2k lines) into `tests/` files.
- bd_bridge.rs becomes a shell: `mod` declarations + re-exports preserving the
  existing namespace (`bd_bridge::membership::X` etc. MUST keep resolving for
  all consumers - same convention the delegation shims will use).
- The 12 harness headers change at most one line each (#[path] may point at a
  directory module).
- Done-when: the 12 suites green UNMODIFIED except the one-line header change;
  the byte-identical verdict battery green; no recorded constant changes; H-1
  rules hold in every new leaf; clippy clean on the diff.
- Adjudication: base-revert experiment + cdylib byte-size discipline (the
  session-58 machinery).
- Expected effect: light harnesses (1-3 refs) close over ~2-4k lines; the
  membership-cluster harnesses still close over the engine (~10-12k).

## 5. Wave BD-2 — delegation audit (read-only + fixtures)

One packet, no production edits.

- For each candidate (the 5 collision fns + the subsystem shadowing clusters:
  Bernstein evaluation, hull enclosures, AABB arithmetic, minors), produce an
  equivalence table: bridge fn, kernel counterpart, signature/contract
  comparison (typed refusals, panic behavior, determinism), bit-identity
  fixture battery result, verdict (DELEGATE / KEEP-LOCAL + why), and whether
  the kernel side is pub and sufficient (if not: a kernel-loop prerequisite,
  section 7).
- The fixture batteries from this wave are the PERMANENT functional regression
  tests for wave BD-3's shims: they assert shim->kernel == old bridge-local
  behavior bit for bit on the fixture corpus.
- Kernel-side fixtures land with their own packets first (sequencing gate,
  section 8) so this wave reuses landed, certified fixtures.

## 6. Wave BD-3 — delegation shims (per subsystem, one packet each)

- The shim convention: the bridge fn KEEPS its name and namespace and forwards
  to the kernel implementation (`pub fn bernstein_basis(...) { truck_certified::...::bernstein_basis(...) }`),
  so call sites and harness aliases stay stable.
- HARD GATES per shim: (1) bit-identity on the BD-2 fixture battery - any ULP
  divergence is a STOP with keep-local recorded (never a silent sanctioned
  shift; recorded-constant drift is LP-W4-BASELINE-REANCHOR's problem, not
  this program's); (2) contract parity - the shim preserves the bridge's
  typed refusals and H-1 no-panic rules, wrapping kernel errors into bridge
  refusal types where the vocabularies differ; (3) determinism - the kernel
  fn must satisfy the bridge's identical-STL-bytes determinism promise.
- Dependency direction is legal (bd_bridge already imports truck_certified and
  every compile-coupled harness already links the kernel rlibs), but each shim
  re-checks the dependency law recorded in the loop docs for its exact call
  context.
- Done-when: 12 suites green UNMODIFIED; byte-identical verdict battery;
  per-harness closure re-measured and recorded (the census scripts).

## 7. Program law and constraints

- `vendor/truck/**` is off-limits to direct editing (AGENTS.md). Where BD-2
  finds the kernel fn private/insufficient, the prerequisite is a KERNEL-side
  packet through the kernel packet/worker/verify.py loop, sequenced BEFORE the
  BD-3 shim that needs it.
- All packets here respect the write-set clash machinery: BD-1 owns
  bd_bridge.rs; nothing else in the registry may hold it. The deferred pyo3
  binding translation (booked, AGENTS.md) is coordinated: BD-1's shell shape
  is the surface the pyo3 work will land on - flag this in the pyo3 booking
  when BD-1 lands.
- Every landing follows the kernel program law: packet / worker / verify.py
  loop; no direct edits outside write_allow; done-when 3-style
  "existing suites green UNMODIFIED" everywhere.
- Machine realities: 2-3 worker cap; the 15 GB verify goal; cargoq is the
  serialization point.

## 8. Sequencing gate

NOT dispatched until: (a) the live exclusion-first chain (A3-ABSENCE ->
CONTRACTION -> FACE-MEMO -> Wave IV) has landed; (b) the TTC corpus
row-unblocking work (TTC-EXECUTOR-BINDING lineage) is complete; (c) the
bd_bridge write set is free (dispatch_ready enforces). BD-1 cites this spec;
this spec lands COMMITTED before any BD packet is authored (the untracked-spec
trap, session 56).

## 9. Census artifacts and regeneration

Scripts and JSON live in `loop/scripts/bridge_census/` (committed with this
spec): `bd_use_census.py` (qualified-reference census ->
`bd_use_census.json`), `bd_closure.py` (pooled transitive closure),
`bd_perharness.py` (per-harness closure + total coupling),
`bd_semantic_dupes.py` (exact-name + token-Jaccard kernel-duplication scan ->
`bd_semantic_dupes.json`). Re-run all four at BD-1 authoring time to
re-anchor the numbers; section 3's figures are evidence, not anchors.
