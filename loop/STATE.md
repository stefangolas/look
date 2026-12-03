# Autobuild loop — STATE

> **Live control file** (compacted 2026-11-30, handoff updated 2026-12-03). Historical logs through Session 2ai remain in git history.

## 0. Next-Session Handoff (START HERE — 2026-12-03)

- **Branch tips:** **`main`**, **`origin/main`**, **`integration/kernel-bg`**, **`origin/integration/kernel-bg`**, and **`session/cover-domain`** (`loop/slots/10/wt`) all aligned on clean scrubbed history (`a0734603` + this checkpoint; 52.59 MiB pack, 0 blobs >= 10 MB, 1,042 tracked files / 28.68 MB, quick compile 5.4× faster: 24m 27s → 4m 33s).
- **Ready-to-reuse artifacts on disk (no rebuild needed to probe):**
  - Release `look.exe` & `sweep_row` (post-cleanup at `a0734603`): `C:\Users\stefa\look\target\release\look.exe`, `C:\Users\stefa\look\target\release\deps\sweep_row-3c94eb53b3c96e52.exe`, `C:\Users\stefa\look\target\release\deps\gpu_smoke-2bfa6bdc6b0caa9a.exe` (**55/55 enrolled census PASS**, `0` invalid edges, `123.36 s` build + `6.98 s` tess = `130.34 s` total; **208/208 `known.py` PASS**, 0 regressions; **2/2 `gpu_smoke` PASS** in `1.59 s` on `NVIDIA GeForce RTX 5050 Laptop GPU` DX12).
  - Release `centrifugal_impeller.exe`: `C:\Users\stefa\look\target\release\examples\centrifugal_impeller.exe` (**`33.0 ms`** median fresh-process for 12-blade impeller + 24 variable fillets + 33k-tri GLB vs. OCCT `9,456.7 ms` `MakeFillet` / `114,180.9 ms` total on scaled radii, and OCCT `FAILED` on full radii)
  - Paired 1t-vs-1t `hypercar/body` release run: `look` **`8.10 s` build / `0.19 s` tess (`8.29 s` total)** vs. strictly 1t `force_serial_occt()` **`153.70 s` build / `0.61 s` tess (`154.31 s` total, `18.6×` faster)** (vs. multi-threaded default OCCT `27.8–38.6 s`: `3.4–4.8×` faster at 1t, `11–15×` at 4t).
  - Latest 55-row release CSV: `C:\Users\stefa\look\scratch\guard_2av_release_a0734603\comparison.csv` (and prior baseline `scratch\guard_2aq_rows_4ba61994\comparison.csv`)
  - Cached census trees & `known.py` grid assets (gitignored): `C:\Users\stefa\look\.cache\all_n7\`, `C:\Users\stefa\look\.cache\census_f1_fixtures\`, `C:\Users\stefa\look\.cache\known_assets\`
  - Quick `truck123d.dll`: `C:\Users\stefa\look\target\session_fast\quick\truck123d.dll` (copy to a temp dir as `truck123d.pyd` for live probes)
  - Phase A3 Visual Proof GLBs, interactive HTML viewer & 2×2 `look` PNG atlases (6/6 assemblies + centrifugal impeller rendered on RTX 5050): `C:\Users\stefa\look\scratch\phase_a3_renders\` (`f1`, `hypercar`, `falcon_heavy`, `motorbike`, `f14d`, `qdd_actuator`, `centrifugal_impeller.html`, `centrifugal_impeller_pbr_atlas.png`)
  - Upstream `earthtojake/text-to-cad` fetcher: `scripts/fetch_ttc.py` (clones pinned upstream SHA into ignored `.cache/ttc/`; existing shallow clone at `C:\Users\stefa\look\scratch\ttc_upstream`).
- **Constructive Closure & Cleanup Progress (`docs/CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md`):**
  1. ~~**Small `door.py` bugfix uncovered by Phase A3 visual proof**~~ — **DONE (`6661b089`, Session 2ar).**
  2. ~~**Stage 0 + C0–C4 Constructive Closure Primitives**~~ — **DONE (`b612957f`, Session 2as; 26/26 C0–C4 + 27/27 regression bar PASS).**
  3. ~~**C5 (In-Scope): Declarative Morphology, `door.py` Ergonomics & `fillet/` Retirement**~~ — **DONE (`e40e1951`, Session 2at; +273/-3,720 LOC, 0 code warnings).**
  4. ~~**C3 Turbomachinery Variable-Fillet Suite & Centrifugal Impeller Example + Merge**~~ — **DONE (`093326ef`, Session 2au).**
  5. ~~**Waves Q1–Q3: Quarantined Crate Retirement, Full Repo Slimdown, GitHub `GH001` Scrub/Push & Release Checkpoint → `main`**~~ — **DONE (`f4cbec1f`, `4117f02b`, `cac9c188`, `a0734603`, Session 2av):**
     - `truck-certified` slimmed to 4 live STEP/meshalgo/shapeops modules (`domain/`, `formal/`, `meshable.rs`, `source_evidence.rs`), `truck-evidence` & legacy binary Boolean funnel DELETED, `atlas/`/`oracle/`/`spline_ssi.rs` DELETED (−333k LOC dead Rust code).
     - Full repo slimdown: `5,205 → 1,042` tracked files, `~1,510 MB → 28.68 MB` tracked working tree (−98.1%), live scripts moved to `scripts/`, `scripts/fetch_ttc.py` added, 718 stale `packet/*` branches deleted, `git-filter-repo` scrubbed `loop/results` + `probe_out` (`52.59 MiB` pack, 0 blobs >= 10 MB), ~4.2 GB untracked `loop/` logs cleaned, `loop/IN_SESSION_EDITS` narrowed back to kernel/corpus/docs.
     - Post-cleanup `target/release` thin-LTO checkpoint verified (`55/55` census `0` invalid edges, `208/208` `known.py` `0` regressions, `2/2` `gpu_smoke` PASS, `cargo clippy --locked --all-targets -- -D warnings` + `cargo fmt --check` PASS) and pushed cleanly to `origin/integration/kernel-bg` & `origin/main`.
  6. **Next — Candidate Tracks:**
     - **A. Flagship Hero Showcase — Cutaway Axi-Centrifugal Gas Turbine (T700 / Solar Saturn class, strictly physically authentic, zero filler):**
       - One meridional gas-path `(r_hub(z), r_tip(z))` driving 6 authentic parametric subsystems:
         1. Bellmouth intake + double-ended filleted IGV stator ring (C3 smooth chord-tapered root & tip fillets).
         2. 3-stage axial compressor blisks + final centrifugal impeller (`RationalNet` twisted blades, C3 tapered/belly root fillets, `6×6` `CurvedTripleCorner` at exducer backplate).
         3. Can-annular flame cans (6–8 thin-walled `ShellRewrite` liners with planar openings + single flat N-ary subtraction of primary/secondary cooling-hole rings).
         4. Circular-to-annular transition ducts (M4 guided RMF lofts connecting circular can exits to annular HP NGV inlet).
         5. 2-stage axial turbine + double-ended filleted NGV stator rings + 180° cutaway horizontally-split bolted pressure casing (Boolean re-entry via `ResultTable::to_leaf_solid()`).
         6. Strutted exhaust diffuser / tailcone + output drive shaft flange.
       - *Deliberately omitted:* no shoehorned `morph_open`/`morph_close` on flow hardware where it isn't physically natural.
     - **B. Tier 2–3 Upstream `text-to-cad` Closure:**
       - `lyra` (`palm.py:151` R3 `ClassificationParity`), `juno` (`pelvis.py:131` R3 `ClassificationParity`), `qdd_actuator` `make_connector('signal')` (R6 `AssemblyNonManifold`), `w16`, `moonwatch`, `galatea`, plus `g6_mixed_loft_nets::the_track_rod_group_leaves_no_missing_net` (`R2-contact` higher-degree band net).
     - **C. Curved Open-Sheet `thicken` & Freeform Solid Shelling Glue + Stage 0 Retirements:**
       - Wire `TreeNode::ThickenSheet` over M6 `fit_spline_offset_net` + curved opening faces in `ShellRewrite`; retire `LOOK_NO_*` kill-switches from `docs/STAGE0_OBLIGATION_LEDGER.md` and make `LOOK_LOFT_APEX` default-on (24/24 exact to `<= 2.9e-13`).

---

## 1. Active Branch, Tip & Open Owner Decisions

- **Active branch / worktree:** `main` / `integration/kernel-bg` (`C:\Users\stefa\look`) and `session/cover-domain` (`loop/slots/10/wt`), all aligned with `origin/main` and `origin/integration/kernel-bg`
- **Branch tip:** **`a0734603`** (+ this post-checkpoint STATE commit; Waves Q1 `f4cbec1f` + Q2 `4117f02b` + Q3a–d `cac9c188` + `git-filter-repo` history scrub & push to `origin/integration/kernel-bg` and `origin/main`; rewritten ancestor SHAs: 2au `093326ef`, 2at `e40e1951`, 2as `b612957f`)
- **Active in-session scope (`loop/IN_SESSION_EDITS`):** `vendor/truck/**`, `truck123d/**`, `corpus/ttc/**`, `docs/**` (narrowed back from `**` after Waves Q1–Q3)
- **Release baselines:**
  - **Latest post-cleanup (`a0734603`, 2026-12-03):** `target/release/deps/sweep_row-3c94eb53b3c96e52.exe` — **55/55 three-corpora release census** (`0` invalid boundary edges, `123.36 s` build + `6.98 s` tess = `130.34 s` total / `137.25 s` process wall; `scratch/guard_2av_release_a0734603/comparison.csv`); **`known.py` 208 cases:** `167 exact / 17 close / 2 faceted / 18 refused / 4 wrong` (**0 regressions**, `scratch/known_2av_release_a0734603.json`); **`gpu_smoke`:** `2/2 PASS` in `1.59 s` on `NVIDIA GeForce RTX 5050 Laptop GPU` (DX12).
  - Prior merged (`4ba61994`, 2026-12-02): `target/session/sweep_row_4ba61994.exe` — **55/55 three-corpora release census** (`0` invalid boundary edges, **`111.4 s`** total vs. OCCT `472.85 s` = **~4.24× faster 1t-vs-1t**); `known.py` 208 cases: `167 exact / 17 close / 2 faceted / 18 refused / 4 wrong`.
  - Prior post-M8 (`f35f9f77`, 2026-12-01): `target/session/sweep_row_f35f9f77.exe` (55/55 in `115.81 s`).
  - Pre-Step-3 baseline: `loop/scripts/session/sweep_row_2ai_chord.exe`, guard tag `release_2ai_chord_1130e` (69/69 construct), members `memall_2ai_chord` (815/815 F1 members), 55/55 in `155.50 s`.

### Open Owner Decisions
1. ~~**Workspace cleanup scope + GitHub `GH001` push unblock:**~~ **RESOLVED (Session 2av):** Waves Q1–Q3 landed (`f4cbec1f`, `4117f02b`, `cac9c188`), `git-filter-repo` stripped `loop/results` + `probe_out`, and `origin/integration/kernel-bg` force-pushed cleanly (`52.59 MiB` pack, 0 blobs >= 10 MB).
2. **`LOOK_LOFT_APEX` default:** evidence from 2ai apex grid is 24/24 construct, exact to `<= 2.9e-13`; currently still opt-in (required for `f14d` empennage/wings).
3. **Airbox faceted pin (`airbox_m000_constructs_across_shared_rim_edges`):** only expected `sweep_row` failure; surface-volume pin `airbox_m000_surface_volume_matches_the_ruled_reference` passes.
4. **Pre-existing `known.py` delta (2026-11-22 -> `539870d1`):** 4 wrong + flush/contact refusals from 2ak, plus re-baselining volumes taken from `exact_volume_and_area`.
5. **Step 2 OCC reference guard** (requires OCC Booleans; ask owner before running).
6. **Next major track:** choose among (A) Flagship cutaway gas turbine showcase, (B) Release thin-LTO checkpoint + `integration/kernel-bg` → `main` merge/release prep, (C) Tier 2–3 `text-to-cad` closure (`lyra`, `juno`, `qdd_actuator` `make_connector('signal')`, `w16`, `moonwatch`), or (D) Stage 0 `LOOK_NO_*` retirements + `LOOK_LOFT_APEX` default-on.

---

## 2. Permanent Host & Build Rules

- **NEVER run multiple OCC Booleans in one Python process** (host crash hazard recorded in Session 2ah).
- **Build target dir & parallelism:** always use `$env:CARGO_TARGET_DIR = 'C:/Users/stefa/look/target/session_fast'` (quick) or `target/session` (release) with `-j 1` (memory-constrained host). Never pass `--target x86_64-pc-windows-gnullvm` (it is already the host target).
- **Never quote `target/quick/` or `target/session_fast/` for recorded performance numbers** — authoritative benchmarks must use `target/release/`.
- **Economical release-build cadence (owner directive, 2026-12-01):** Release thin-LTO builds + 55-row corpus sweeps are expensive on this host (~15–20 min); run them as coarse checkpoints (roughly every ~5k+ LOC of new production code or before a merge), and use `quick` profile for inner-loop feature and corpus iteration.
- **`truck123d --lib` tests require Python's directory on `PATH`** (for `python314.dll`).
- **Pre-existing test failures (do not treat as regressions):** `cover1` has 3 synthetic failures (`an_outside_whole_face...`, `an_inside_whole_face...`, `the_whole_face_record_is_deterministic`: the fixture never covers leaf 1); they fail identically without the 2ak changes. The old broken targets (`coincidence_diagnostic`, `engine_cover_census`) were deleted in M0, and `cargo check --workspace --all-targets` is clean again.
- **Mandatory quick verification bar before committing:**
  ```powershell
  Set-Location C:\Users\stefa\look\loop\slots\10\wt
  $env:CARGO_TARGET_DIR = 'C:/Users/stefa/look/target/session_fast'
  cargo fmt --all -- --check
  cargo check --profile quick --locked -j 1 -p truck-shapeops -p truck123d
  cargo test  --profile quick --locked -j 1 -p truck123d --test step3_selection_and_rewrite --test a1_contact_reductions
  cargo test  --profile quick --locked -j 1 -p truck123d --lib offset2d
  cargo test  --profile quick --locked -j 1 -p truck123d --test sweep_row -- `
    ruled_tangency_survives_a_second_boolean `
    grazing_cuts_trace_to_the_closed_form `
    loft_apex_cuts_match_the_closed_form `
    airbox_m000_surface_volume_matches_the_ruled_reference
  ```

---

## 3. Active Program Status

### Step 3 (`docs/STEP3_PLAN.md`) — **COMPLETE (Quick-Profile Verified at `b6590157`)**

| Phase | Deliverable | Status |
|---|---|---|
| **P0 contact/grazing** | Plane-on-ruling contact rules (default on, `LOOK_NO_RULED_TANGENCY=1` opts out) + grazing/near-edge/apex grids | **Done** (`sweep_row` 4/4 PASS) |
| **P0c `ResultTable`** | `vendor/truck/truck-shapeops/src/boolean/result_table.rs` (3,096 LOC): wired into R6 (`nassemble.rs`) & single-leaf realization; exact `FaceCarrier`, smooth patch grouping, coplanar planar-face merging, manifest-backed `EdgeHandle`, Dunavant + pole-departure quadrature, trimmed-UV `bbox()`, atomic `replace_faces`, `to_leaf_solid()` | **Done** (`b6590157`) |
| **P0d Facts & GLB** | `truck123d/src/realize/query.rs` (341 LOC), `python.rs`: `bd_realize_facts`, `bd_realize_glb` | **Done** (`b6590157`) |
| **P0e Boolean re-entry** | `TreeNode::BlendRewrite`, `Recipe::BlendRewrite`, `to_leaf_solid()` triangulating holed planar faces for R3 | **Done** (`b6590157`) |
| **P1 Selection** | `bd_realize_edges`/`faces`; unified `ResultTable` selection in `corpus/ttc/door.py` under `_REALIZE = True` (`filter_by` Axis/Plane/GeomType/callable/reverse/tolerance, `filter_by_position`, `sort_by`, `group_by`, `face.edges()`, `vertices()`) | **Done** (`b6590157`) |
| **P2–P5 & §7 Rewrite** | `vendor/truck/truck-shapeops/src/boolean/blend_rewrite.rs` (2,135 LOC): planar convex/concave arbitrary-dihedral fillets & chamfers, perpendicular/oblique trims, all 4 perpendicular plane–cylinder rim cases (convex boss, convex hole lip, concave boss root, concave blind-pocket floor) as exact torus/cone nets, deg-1/2/3 joint vertices, deg > 3 refusal, §7 admissibility + atomic rollback | **Done** (`b6590157`) |
| **P6 Verification** | `step3_selection_and_rewrite`: **11/11 PASS** (5.21 s); `sweep_row` pins: **4/4 PASS** (25.05 s); `csg::normalize`: **7/7 PASS** (0.00 s); `cargo fmt` & `cargo check`: PASS | **Done (quick)** |

*Deferred P0a cleanup:* 5 legacy weld/clamp passes in `trace_reconcile.rs` remain live (non-blocking).

### Next Program: Constructive Features Roadmap (`docs/CONSTRUCTIVE_FEATURES_BUILD_SPEC.md`, Rev 2 at `4f91787d`)

Dual-part specification incorporating the 2026-11-30 external CG audit (Part I generic CG theory with zero repo jargon; Part II codebase blueprint):

| Gate | Deliverable | Est. Prod LOC | Status |
|---|---|---:|---|
| **M0** | Live reuse audit, baseline runtime counters, small dead-code cleanup (`probe_tub.rs`, `transversal/`, broken diagnostic tests) | 200–400 | **Done** `bba2c344` (`docs/M0_REUSE_AUDIT.md`) |
| **M1** | **Track A (Phase 1):** Analytic planar offsets (`Line` + `Arc`, separate round Euclidean vs. miter/bevel selectors) | 1,100–1,600 | **Done** `202ca958`+`0a1fb130` (`realize/leaf/offset2d.rs`, `bd_offset2d`) |
| **M2** | **Track C (Tier 1–2) + Curved Fillet Migration:** Restricted `ContactWitness` (with sidedness), analytic quadric contacts, joint center+spring rolling-ball fillet, $n \ge 4$ setback, UV face consumption | 2,800–4,200 | **Mostly done** (`3da6f85c`..`7b6bc70f`; port record in `docs/M0_REUSE_AUDIT.md` "M2 port record"). **Remaining:** curved triple corner (port `contact3.rs`); spring crossing a seam mid-edge (general face-consumption arrangement); open curved edges ending on oblique/curved faces; Boolean slab through a blend band refuses R3. |
| **M3** | Shared lazy separable Bézier extraction ($B = E_u P E_v^T$) + parametric–implicit scalar SSI | 1,200–1,800 | **Done** `cdf450f0` (`nary.rs` `eval_jet2_uv`, `carrier_spline.rs` `SeparableExtractor`, `scalar_ssi.rs`, `float_trace.rs` wiring) |
| **M4** | **Track B:** Guide-rail & centerline lofts L1–L4 (explicit/margin correspondence, Double-Reflection RMF, exact affine crossing sync, factorized Gordon, rational log-cycle & denominator checks) | 1,600–2,300 | **Done** `3e192155` (`realize/leaf/guided_loft.rs`; port record in `docs/M0_REUSE_AUDIT.md`) |
| **M5** | Shared threshold-first 1-Lipschitz distance oracle + **Track D-A** (local analytic shelling, signed focal homotopy, planar zero-offset openings) | 2,400–3,400 | **Done** `bf45a2e1` (`boolean/distance_oracle.rs`, `boolean/shell_rewrite.rs`; port record in `docs/M0_REUSE_AUDIT.md`) |
| **M6** | Source-domain trimming for curved spline 2-D offsets (**Track A Phase 2**) + spline 3-D offsets (**Track D-C**) | 2,200–3,200 | **Done** `2027eb1d` (`offset2d.rs` Track A-2 `Spline2`/Prop 2.4/biarcs; `shell_rewrite.rs` Track D-C `SplineOffsetEvaluator`/cell trimming/constrained fit) |
| **M7** | Internal Candidate-Boundary Arrangement (factored from R2–R6) + **Track D-B** (global self-intersecting shelling) | 1,800–2,800 | **Done** `fded809f` (`boolean/candidate_arrange.rs` boundary-first $b^+\ne b^-$ arrangement, `SharpMiter` vs normal-cone-pruned `RoundedEuclidean`, ear-clipping in `distance_oracle.rs`) |
| **M8** | Hotspot-driven difficult-SSI optimizations (monotone continuation; relative-height filter only if profiled) | 800–1,400 | **Done** `bcb1aefe` (`float_march.rs` Theorem 4.6 `cofactor_tangent_4d` predictor + cached `ders` + conditioned 3×3 `monotone_3x3_corrector_and_deriv` / `ArcChart` / `march_intersection_monotone`; `LOOK_NO_MONOTONE_MARCH=1` opts out) |

### Post-M8 Audit Draft: Constructive Geometric Closure (`docs/CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md`, Rev 1 at `fded809f`)
Consolidates remaining constructive-geometry gaps (curved triple corners, mid-edge seam consumption, variable-radius canals, rolling tangencies, curved openings/general freeform shelling, degenerate poles) into 4 reusable primitives across milestones **C0–C5** (~7,000–11,200 prod LOC; retires quarantined `truck-certified`/`truck-evidence`/`fillet` at C5). Ready for external mathematical/architectural audit.

---

## 4. Live vs. Quarantined / Dead Code Inventory & Migration Action Item

**Owner directive (2026-11-30):** Do **not** delete the high-value quarantined math modules before migrating them onto live `ResultTable` + `RationalNet`. Retire dead code in waves as M0/M2/M4–M5 land:

| Area (`loop/slots/10/wt`) | Files | LOC | Status & Retirement Wave |
|---|---:|---:|---|
| `vendor/truck/truck-shapeops/src/boolean/` | 69 | 121,587 | **LIVE** (R2–R6 Boolean, `ResultTable`, `blend_rewrite.rs`; incl. unit tests) |
| `truck123d/src/realize/` | 15 | 16,104 | **LIVE** (R1 leaves, realize orchestration, `query.rs`) |
| `truck123d/src/csg/` | 5 | 1,674 | **LIVE** (R0 CSG IR, normalization, eval) |
| `truck123d/src/bd_bridge*` | 8 | 23,517 | **MIXED** (`TreeNode`/`SolidSpec` live; legacy stitch/facts/mesh retire post-M6) |
| `truck123d/src/probe_tub.rs` | 1 | 2,539 | **DELETED** in M0 (`bba2c344`) |
| `vendor/truck/truck-shapeops/src/transversal/` | 4 | ~627 | Legacy boolean **DELETED** in M0; `intersection_curve` + `polyline_construction` kept `#[cfg(test)]` (float_cover tests use them) |
| `vendor/truck/truck-shapeops/src/fillet/` | 0 | 0 | **DELETED** in **C5** (`369f19bd`, -3,720 LOC incl. `tests/fillet.rs`) |
| `vendor/truck/truck-certified/src/` | ~43k | ~43k | **SLIMMED in WAVE Q1 (`f4cbec1f`)** — 18 dead certified-Boolean modules + 62 dead tests + `truck-evidence` dep DELETED (−256.7k LOC total across Q1). Only 4 live STEP/meshalgo/shapeops modules remain (`domain/`, `formal/`, `meshable.rs`, `source_evidence.rs`). |
| `vendor/truck/truck-evidence/src/` | 0 | 0 | **DELETED in WAVE Q2 (`4117f02b`)** — replaced by 360-LOC `truck-shapeops/src/boolean/interval.rs` (direct `inari`) & direct `inari` in `truck-modeling`; legacy binary Boolean funnel (`assemble`/`split`/`classify`/`sweep_lift`/`bo020_shim`/`stitch`/`showcases` crate) retired (−76.7k LOC). |
| `vendor/truck/truck-{topology,geometry,modeling,polymesh,meshalgo}/src/` | 136 | 79,798 | **LEGACY** (`arrange.rs` used as M1 ref; sever remaining `bd_bridge` consumers in **C5**) |

---

## 5. Corpus Status

### Enrolled Corpora (55/55 Constructed in Release at `f35f9f77`, 2026-12-01)
- Falcon Heavy: **14/14**; Hypercar: **13/13**; F1: **28/28** (815/815 members) — **55/55 constructed, 0 invalid edges, `115.81 s` total** (`hypercar/chassis` `9.6 s -> 2.01 s`, `hypercar/brakes` `7.5 s -> 4.37 s`, `f1/drivetrain` `29.0 s -> 24.7 s`).

### Upstream `earthtojake/text-to-cad` Live Probe (session 2ao `2f0d2d0a`, realize path)
- Harness: `loop/scripts/session/ttc_probe/` on `session/cover-domain` (upstream shallow-cloned at `scratch/ttc_upstream`, release baseline JSONL at `scratch/ttc_probe_release_f35f9f77.jsonl`).
- **Construct (100% of Tier-1 models!):**
  - `branding` **3/3**, `dfm-process-comparison` **5/5**
  - `examples` **30/30** (all 30 scripts run cleanly with `examples/src` on `PYTHONPATH`, including all 28 3-D parts, all 4 joint scripts, and `clevis_bracket_lightening_cutouts`)
  - `qdd_actuator` **15/15 (100%)** (`housing` V=26,003.54, `stator` stack 26,276.0 / windings 7,998.4, `sun_gear` V=3,897.82)
  - `motorbike` **21/21 (100%)** (`exhaust` 1 solid, V=1,859,847.8 via exact 24-face Cobb sphere + curved R4 midpoint + post-drop `used` recompute)
  - `f14d` **10/10 (100%)** (`main_gear`, `empennage`, `wings`, `details`, `cockpit` 139 solids, `nose_gear` 432 solids, `aft` 385 solids 7.3 s, `airframe` 41.4 s, `nozzles` 366 solids V=582,623,993.2 via `Wire` edge chaining, `inlets` 208 solids V=949,506,727.0 via zero-length self-edge stripping + zero-area ear guard)
- **Next wave (`lyra`, `juno`, `w16`, `moonwatch`, `galatea`):**
  - `lyra` & `juno`: execute full Python/door cleanly and stop at single R3 `ClassificationParity` refusals (`palm.py:151`, `pelvis.py:131`).
  - `w16` & `moonwatch`: all tested parts (`cams`, `crank`, `exhaust`, `turbos`, `valvetrain`, `covers`, `ancillaries`, `block`, `bracelet`, `chrono_works`, `movement`, `movement_base`) now clear `door.py` vocabulary and enter kernel testing.
  - `galatea`: requires external RobStride STEP vendor files (`RS04.xbf`) + loft apex.

---

## 6. Recent Session Log

### SESSION 2av (2026-12-03) — Waves Q1–Q3 Quarantined Crate Retirement, Repo Slimdown & `git-filter-repo` Push Unblock (`f4cbec1f`, `4117f02b`, `cac9c188`)
- **Commits** (scrubbed SHAs on `session/cover-domain`, `--ff-only` merged into `integration/kernel-bg`, force-pushed to `origin/integration/kernel-bg`):
  - **Wave Q1 (`f4cbec1f`, 409 files, +307 / −256,718 LOC):** slimmed `vendor/truck/truck-certified/` to the 4 live STEP/meshalgo/shapeops modules (`domain/`, `formal/`, `meshable.rs`, `source_evidence.rs`) + `tests/sphere_conformance.rs`; deleted 18 dead certified-Boolean modules + 62 dead tests; dropped `truck-certified` from root `Cargo.toml` and `truck123d/Cargo.toml`; retired `truck123d/src/{atlas/*,oracle/*,spline_ssi.rs}`, legacy `binding.rs` impls, dead `bd_bridge` certified funnel calls, root `tests/{admission_v5_battery,certified_phase2_floor}.rs`, and ~155 dead certified-funnel tests.
  - **Wave Q2 (`4117f02b`, 148 files, +734 / −76,720 LOC):** added self-contained `vendor/truck/truck-shapeops/src/boolean/interval.rs` (~360 LOC over `inari`) and repointed live `truck-shapeops` modules; replaced `truck-evidence` in `truck-modeling/{cad,until}.rs` with direct `inari` enclosures; retired legacy binary Boolean funnel (`boolean/{assemble,split,classify,sweep_lift}`, `section.rs`, `facade.rs`, `rewrite.rs`, `bo020_shim.rs`, `stitch.rs`, `same_parameter.rs`, `showcases/{Cargo.toml,src/,tests/}` while keeping `gates/` and `showcases/tables/*.json`); deleted `vendor/truck/truck-evidence/` completely.
  - **Wave Q3a–d (`cac9c188`, 3,674 files, +2,276 / −2,505,850 LOC):** purged ~98% of legacy `loop/` history (retaining live `loop/STATE.md`), moved active scripts into `scripts/` (`diag.py`, `sweep_rows.py`, `corpus_compare.py`, `mem.py`, `known/`, `ttc_probe/`), added `scripts/fetch_ttc.py` (pinned upstream `earthtojake/text-to-cad` @ `bc9d27d8b271c797c9d3d3ede56ddbca1eb0cd24`), deleted tracked `probe_out/` (72.4 MB) and `scratch/`, trimmed `corpus/` to `door.py` + `f1/src/` + `hazard/` + `reference/` + ~3.1 MB curated offline pins, trimmed `docs/` (~221 → 19 living docs), relocated `loop/geomap/rows.json` → `truck123d/tests/fixtures/headrest_rows.json`, retired 15 obsolete diagnostic tests, updated `.gitignore`.
  - **Wave Q3e (git hygiene + `GH001` scrub):** removed stale worktree `loop/pf_rows/wt` + 2 prunable worktrees, deleted all **718** local `packet/*` branches, ran `git-filter-repo --invert-paths --path loop/results --path probe_out` across 4,832 commits (bit-identical tip tree `5cd13d17904d04d28d4b243ea16dd5a38c2923b1`, 0 blobs >= 10 MB, pack shrunk `273.7 MiB → 52.59 MiB`), and force-pushed `origin integration/kernel-bg` (`+ 1138aa15...cac9c188`).
- **Headline metrics:**
  - Tracked files: `5,205 → 1,042` (−80.0%); tracked working-tree size: `~1,510 MB → 28.68 MB` (−98.1%).
  - Full `quick` workspace compile time: `24m 27s → 4m 33s` (**5.4× faster**).
- **Evidence (quick profile, `CARGO_TARGET_DIR=target/session_fast`, `-j 1`, tip tree `5cd13d17`):**
  - `cargo fmt --all -- --check`: **PASS**
  - `cargo check --profile quick --all-targets -j 1 --workspace`: **PASS** (`49.75 s`)
  - `truck-certified --test sphere_conformance`: **8/8 PASS**; `truck-modeling --test cad_p1 --test until_p4`: **10/10 + 9/9 PASS**
  - `truck-shapeops --lib` C0–C5 + `select`: **32/32 PASS** (`0.01 s`)
  - `truck123d --test a1_contact_reductions`: **11/11 PASS** (`1.38 s`); `c3_variable_fillets`: **5/5 PASS** (`0.00 s`); `headrest1_caps`: **4/4 PASS** (3 ignored, `0.01 s`); `step3_selection_and_rewrite`: **13/13 PASS** (`2.80 s`); `--lib offset2d`: **12/12 PASS**
  - `truck123d --test sweep_row` 4 pins (`ruled_tangency`, `grazing`, `loft_apex`, `airbox_m000_surface_volume`): **4/4 PASS** (`19.35 s`)
  - **Post-cleanup release checkpoint (`a0734603`, `target/release` thin-LTO):**
    - `cargo clippy --locked --all-targets -- -D warnings` (`1m 12s`, 0 warnings) + `cargo fmt --all -- --check`: **PASS**
    - `cargo test --release --locked --test gpu_smoke -- --ignored --nocapture --test-threads=1`: **2/2 PASS** (`1.59 s`, `NVIDIA GeForce RTX 5050 Laptop GPU`, DX12)
    - `cargo test --profile quick --locked -j 1 -p look`: **231/231 PASS** (`187` lib + `5` `assembly` + `2` `geometry_fingerprint` + `4` `spline_carrier` + `8` `step` + `25` `torus_deck`)
    - 55-row three-corpora release census (`scratch/guard_2av_release_a0734603/comparison.csv`): **55/55 constructed**, **`0` invalid boundary edges**, `123.36 s` build + `6.98 s` tess = `130.34 s` total (`137.25 s` process wall)
    - 208-case `known.py` release guard (`scratch/known_2av_release_a0734603.json`): **`167 exact / 17 close / 2 faceted / 18 refused / 4 wrong`** (**0 regressions**)
    - Untracked `loop/` logs & legacy dirs cleaned (~4.2 GB reclaimed; `all_n7` + `known_assets` preserved in `.cache/`); `loop/IN_SESSION_EDITS` narrowed back to `vendor/truck/**`, `truck123d/**`, `corpus/ttc/**`, `docs/**`.
    - Owner-approved force-update of `origin/main` to `integration/kernel-bg` (`--force-with-lease`) so `main` shares the clean scrubbed 52.59 MiB history.
- **Next step:** Proceed with the flagship cutaway axi-centrifugal gas turbine showcase (Section 0 item 6A) or Tier 2–3 models / curved `thicken`.

### SESSION 2au (2026-12-02) — C3 Centrifugal Impeller Variable-Fillet Suite, GLB Example, Cone Offset Fix & Merge (`cae1c089`)
- **Commit** (committed on `session/cover-domain`, `--ff-only` merged `4ba61994..cae1c089` into `integration/kernel-bg`): **`cae1c089`** (8 files, +1,455/-23):
  - `truck123d/tests/c3_variable_fillets.rs`: 5-test turbomachinery variable-fillet & curved triple-corner integration suite over C0 `SurfaceDag` + C3 `blend_curved::procedural`:
    1. Twisted backswept bicubic `RationalNet` impeller blade on doubly-curved quarter-torus hub (`AnalyticSurface::Torus`) with tapered root fillet (`2.6 -> 1.15 mm`) on BOTH pressure & suction sides.
    2. Splitter blade on flared conical hub (`AnalyticSurface::Cone`) with non-monotone quadratic-belly radius law (`0.85 -> 1.75 -> 0.85 mm`, `λ` smoothly changing sign through 0).
    3. Periodic full-360° azimuthal modulation `r(θ) = 2.0 + 0.65 cos(2θ)` on toroidal shroud × cylindrical diffuser closing to `< 1e-10`.
    4. Coupled `6 × 6` `CurvedTripleCorner` (`contact3`) where curved blade + conical hub + planar exducer backplate meet, inheriting exact corner incidence into pairwise `ConstantRadiusOffsetBlend`.
    5. `EnvelopeSingularity` refusal on a steep radius ramp across a near-tangent `0.001 rad` diffuser lip.
  - `truck123d/examples/centrifugal_impeller.rs`: runnable 12-blade centrifugal compressor impeller (6 full twisted backswept blades + 6 mid-chord splitter blades on quarter-torus hub + nosecone + backplate + bore) solving all **24 variable-radius root fillets (576 stations)** live with C3 `build_variable_radius_canal` and exporting a 3-material PBR `.glb` (`33,336` triangles, max residual `8.14e-13`, max contact gap `6.64e-13 mm`, max rolling-sphere deviation `4.66e-15 mm`, max `|λ| = 0.1245`).
  - `vendor/truck/truck-shapeops/src/boolean/blend_curved.rs`: fixed analytic `Cone` offset parameterization bug caught by the triple-corner impeller test (`ConstantRadiusOffsetBlend::build` shifts base cone `v` by `+s·d/tan(α)` into the specialized offset cone chart, and `eval_station` projects structural springs via parameterization-invariant `c - d·n(O_i)`).
  - Legacy test exhaustiveness: added `TreeNode::ShellRewrite` match arms in `truck123d/tests/{g6_mixed_loft_nets,lpadm_loft_admission,m0_multispan_metamorphic,realize_oracle,row_census}.rs`.
- **Evidence:**
  - `cargo fmt --all -- --check`: **PASS**
  - `cargo check --profile quick --locked --all-targets -j 1 -p truck-shapeops -p truck123d`: **PASS**
  - `truck-shapeops --lib blend_curved::procedural`: **4/4 PASS** (`0.00 s`)
  - `truck123d --test c3_variable_fillets`: **5/5 PASS** (`0.00 s`)
  - `centrifugal_impeller` GLB rendered to `scratch/phase_a3_renders/centrifugal_impeller_pbr_atlas.png` via `target/release/look.exe --material-mode source` (RTX 5050 DX12) and visually verified.
- **Quarantined-code audit recorded:** exact 46-file code/manifest inventory split into **Wave Q1** (`truck-certified`, −122.4k LOC, zero `truck-shapeops` deps) and **Wave Q2** (`truck-evidence`, −40.6k LOC) in Section 0 above.

### SESSION 2at (2026-12-02) — C5 Declarative Morphology (`morph_open`/`morph_close`), `door.py` Ergonomics & Quarantined `fillet/` Retirement (`369f19bd`)
- **Commit** (on `session/cover-domain`, 3 commits ahead of `integration/kernel-bg` `4ba61994`): **`369f19bd`** (15 files, +273/-3,720):
  - `vendor/truck/truck-shapeops/src/boolean/shell_rewrite.rs`: added `MorphReport`, `morph_open` (`(M ⊖ B_r) ⊕ B_r`), and `morph_close` (`(M ⊕ B_r) ⊖ B_r`) over C4/M7 `global_shell_solid_with_join` + unit tests (`c5.morph_open_built`, `c5.morph_close_built`).
  - `truck123d/src/csg/{ir,normalize}.rs` & `truck123d/src/realize/mod.rs`: added `ShellRewriteMode::{MorphOpen, MorphClose}` (`"morph_open"`, `"morph_close"`), giving declarative morphology automatic `ResultTable` caching, facts, GLB export, and downstream R2–R6 Boolean re-entry; added `c5_morph_open_and_close_with_boolean_reentry` in `truck123d/tests/step3_selection_and_rewrite.rs`.
  - `corpus/ttc/door.py`: added and exported `morph_open`, `morph_close`, and `draft` ergonomics in `_TRUCK_NAMES`.
  - Deleted retired quarantined `vendor/truck/truck-shapeops/src/fillet/` (4 files) and `vendor/truck/truck-shapeops/tests/fillet.rs` (-3,720 LOC); removed `pub mod fillet` (`lib.rs`) and `[[test]] name = "fillet"` (`Cargo.toml`); recorded full C0–C5 port/retirement map + out-of-scope workspace consumers of `truck-certified`/`truck-evidence` in `docs/M0_REUSE_AUDIT.md`.
  - Warning hygiene: moved test-only `norm` import in `boolean/relative_contact.rs` inside `#[cfg(test)]` (0 code warnings across `truck-shapeops` and `truck123d`).
- **Evidence (quick profile, `CARGO_TARGET_DIR=target/session_fast`, `-j 1`, at `369f19bd`):**
  - `cargo fmt --all -- --check`: **PASS**
  - `cargo check --profile quick --locked -j 1 -p truck-shapeops -p truck123d`: **PASS** (**0** code warnings)
  - `truck-shapeops --lib c5_morph`: **1/1 PASS** (`0.00 s`)
  - `truck123d --test a1_contact_reductions`: **11/11 PASS** (`2.32 s`)
  - `truck123d --test step3_selection_and_rewrite`: **13/13 PASS** (`3.55 s`)
  - `cargo build --profile quick --locked -j 1 -p truck123d` (`1m 23s`) + live Python probe:
    - `door.py` `morph_open=216.000`, drilled Boolean re-entry `197.150`, `morph_close=216.000`: **PASS**
    - `qdd_actuator` `make_connector('signal')`: advanced past R4 `ClassificationParity` (`conflicts=0`, C2 Tier-2 clearance escalation) → R6 `AssemblyNonManifold`.
- **Next step:** Owner decision on (a) running the pre-merge 55-row release census + 208-case `known.py` guard and merging `session/cover-domain` (`369f19bd`) → `integration/kernel-bg`, and (b) approving out-of-scope workspace cleanup to delete `truck-certified` & `truck-evidence`.

### SESSION 2as (2026-12-02) — Stage 0 + C0–C4 Constructive Closure Primitives (`f555cd16`, within 2-cycle quick budget)
- **Commit** (on `session/cover-domain`, 2 commits ahead of `integration/kernel-bg` `4ba61994`): **`f555cd16`** (10 files, +8,045 lines incl. tests & docs):
  - **Stage 0 (`docs/STAGE0_OBLIGATION_LEDGER.md`):** pinned `4ba61994`/`6661b089` baseline, locked A1–A4 single-authority write boundaries, and inventoried all 78 unique `LOOK_NO_*` guards (88 file-guard pairs) mapped to target retirement gates.
  - **C0 (`vendor/truck/truck-shapeops/src/boolean/proc_geom.rs`):** interned `SurfaceDag` (`Analytic`, `Rational`, `Offset`, `Canal`, `Draft`, `Transformed`, `Restricted`), exact local rewrites (`O_0(S)=S`, focal-regular `O_b(O_a(S))=O_{a+b}(S)`, analytic offset specialization, rigid-transform folding, domain intersection), demand-driven 1/2/3-jets + `AuxNormalSystem`, `ChartRegularity` Bernstein pole deflation ported from `deflate.rs` (distinguishing removable poles from intrinsic cone apexes) + `seam_identified_nets`, versioned `ChartCache` (`c0.dag_rewrites`, `c0.pole_deflations`, `c0.chart_cache_hits`).
  - **C1 (`vendor/truck/truck-shapeops/src/boolean/implicit_arc.rs`):** 3-tier `ImplicitArc` (`ArcId`, `EndpointUses::{Open, ClosedLoop}`, `ImplicitChart`), free `y'`/`y''` from shared `Lu3x3`, `march_procedural_arc` with dynamic `MonotoneAxis` switching & exact boundary-axis clamping (`0.0` UV exit gap), `validate_containment`, `shadow_compare_arc_midpoints` (`c1.implicit_arc_evals`, `c1.axis_switches`).
  - **C2 (`constrained_solve.rs`, `relative_contact.rs`, `nclassify.rs`):** stack-allocated `solve_linear_n` + `krawczyk_certify_n` + CSI 3×3 / SSI critical 4×4 / variable-radius 5×4 / 3-support 6×6 solvers + `DomainCoverage`; `CommonGraphChart` Morse $A_1$ touch/4-branch saddle & regular stationary ridge $g_w = 0$ with explicit `ZeroRelationWitness` and honest `UnresolvedContact`; 4-category tolerance audit + opt-out Tier-2 exact-surface clearance escalation (`LOOK_NO_TIER2_CLEARANCE=1`) in `nclassify.rs`.
  - **C3 (`blend_curved.rs::procedural`):** `ConstantRadiusOffsetBlend` (`SSI(O_0, O_1)`), shared 6×6 `CurvedTripleCorner` (`contact3`) inheriting exact incidence into all 3 pairwise spines + exact characteristic arcs, `build_variable_radius_canal` (5×4 station law + direct contact-vector characteristic circles, no RMF/arc-length), ordered mixed-convexity procedural canal re-entry.
  - **C4 (`distance_oracle.rs`, `candidate_arrange.rs::curved`):** 6-stage generating-support witness query + `WitnessCellCache`, `classify_edge_normal_cone` (pruning smooth/knot-insertion seams to zero canals), Theorem 1.3 `LocalityFrontier` + adaptive overflow expansion, Theorem 1.2 `arrange_curved_sheet_uv` (`b^+ != b^-` handling partial mid-edge seam consumption, oblique canal end trims, disappearing faces, ruled `Draft` faces).
- **Evidence (quick profile, `CARGO_TARGET_DIR=target/session_fast`, `-j 1`, at `f555cd16` — completed in 2 build/test cycles total):**
  - `cargo fmt --all -- --check`: **PASS**
  - `cargo check --profile quick --locked -j 1 -p truck-shapeops -p truck123d`: **PASS** (1 minor unused-import warning `norm` in `relative_contact.rs:35` in non-test builds)
  - `truck-shapeops --lib` C0–C4 suite: **26/26 PASS** (`0.02 s`: `proc_geom` 7/7, `implicit_arc` 3/3, `constrained_solve` 4/4, `relative_contact` 3/3, `blend_curved::procedural` 4/4, `distance_oracle::tests::c4` 2/2, `candidate_arrange::curved` 3/3)
  - `truck123d --test a1_contact_reductions`: **11/11 PASS** (`1.38 s`)
  - `truck123d --test step3_selection_and_rewrite`: **12/12 PASS** (`3.46 s`)
  - `truck123d --test sweep_row` 4 pins (`ruled_tangency`, `grazing`, `loft_apex`, `airbox_m000_surface_volume`): **4/4 PASS** (`107.04 s`)
- **Next step:** Proceed to **C5** (declarative `morph_open`/`morph_close`, `door.py` ergonomics, quarantine retirement of `truck-certified`/`truck-evidence`/`fillet/`, Tier-2/3 live probes including `qdd_actuator` `make_connector('signal')`, and release 55-row census + 208-case `known.py` before merging into `integration/kernel-bg`).

### SESSION 2ar (2026-12-02) — `door.py` pure `.moved` copy semantics, 0-arg `Location()`, and `_Shape.children`/`.shape` (`6661b089`)
- **Commit** (on `session/cover-domain`, 1 commit ahead of `integration/kernel-bg` `4ba61994`): **`6661b089`** (1 file, +54/-15):
  - `corpus/ttc/door.py`:
    - `_Part.moved(loc)` now returns `self._copy().locate(loc)` instead of mutating `self` in place via `self.locate(loc)` (eliminates ~150× accumulated fastener drift in `f14d` `wings`/`inlets`/`details`, while preserving pure-z `_rz` recording).
    - `Compound._copy()` and `Compound.locate()`/`moved()` now copy and place mixed child carriers (`_Part`, `Compound`, `_BooleanResult`, `_BlendRewriteResult`, `_ShellRewriteResult`) purely while preserving `label`/`color` (also preserved in `_Frame.__mul__` and `_BlendRewriteResult`/`_ShellRewriteResult._placed`; `_BooleanResult` added to `_Shape.Located` and `_compound_from_instances`).
    - `Location.__init__` now accepts 0 arguments as the identity frame (used by `qdd_actuator` and `RigidJoint`/`RevoluteJoint`).
    - `_Shape` now provides `@property children -> ()` and `@property shape -> self` for non-compound results (`Compound.children` still overrides with its child list).
- **Evidence (quick staged `truck123d.dll` at `4ba61994`):**
  - Unit checks PASS: 150× `_Part.moved` without prototype mutation, mixed `_Part`+`_BooleanResult` `Compound.moved` purity + `label`/`color` preservation, pure-z 90° `_rz` preservation, 0-arg `Location()` identity, `_Shape.children`/`.shape`.
  - `f14d` (`LOOK_LOFT_APEX=1`, `.children` tree walk): `wings` 384 leaves (`max 12,047.7 mm`), `inlets` 208 leaves (`max 7,893.4 mm`), `details` 531 leaves (`max 18,858.6 mm`) — zero 1.8 km fastener drift.
  - `falcon_heavy`: **14/14** manifest rows build cleanly via `door.run_entry`.
  - `motorbike`: `frame().shape` + `handlebar().shape` PASS; `qdd_actuator`: `RigidJoint` + 0-arg `Location()` PASS.
  - `cargo fmt --all -- --check`: PASS.
- **Next step:** Hold Stage 0 / C0–C2 reconciliation until owner provides external-agent plan and go-ahead.

### SESSION 2aq (2026-12-02) — Exact sphere-in-cylinder set absorption (`4ba61994`), 55/55 release census GREEN, fast-forward merge into `integration/kernel-bg`, and Phase A3 6/6 visual proof
- **Commit** (fast-forward merged into `integration/kernel-bg`, `41bfd22e..4ba61994`): **`4ba61994`** (5 files, +485/-9):
  - `vendor/truck/truck-shapeops/src/boolean/carrier.rs`: added exact analytic `face_sphere`, `inscribed_sphere_cylinder_pairs` (strictly-bracketing coaxial equal-radius sphere-cylinder pairs; capsule end caps where the cylinder ends at the sphere center are excluded), and `contained_sphere_in_cylinder_leaves` (complete exact sphere strictly contained inside a solid right circular cylinder, handling O-grid planar caps while ruling out hollow/notched shapes).
  - `vendor/truck/truck-shapeops/src/boolean/boolfn.rs` & `roi.rs`: added `BoolFn::is_absorbed_by(sub, sup)` (exact set-theoretic absorption under `sub ⊆ sup`) and pruned absorbed inscribed sphere leaves in `roi::prune_leaves` before R2–R6 (eliminates both the Cobb-sphere one-sided tangency AND unmatched tangent T-junctions on third leaves in `f1/corner_{fl,fr,rl,rr}` `group[2]` and `f1/drivetrain` `group[31]`).
  - `vendor/truck/truck-shapeops/src/boolean/float_trace.rs`: skipped `inscribed_sphere_cylinder_pairs` alongside `co_surface`; updated `face_on_one_side_near` to count zero-side crossings on 1-D tangent curves and handled singular interior touches.
  - `truck123d/tests/a1_contact_reductions.rs`: added `tilted_cylinder_plus_concentric_equal_radius_sphere` (`f1/corner_fl` `leaf 9 + leaf 12` real-geometry pin).
- **Pre-merge verification & release gate (`4ba61994`):**
  - Quick bar (`CARGO_TARGET_DIR=target/session_fast`, `-j 1`): `cargo fmt --all -- --check` PASS; `cargo check --profile quick --locked --all-targets -j 1` PASS (9.03 s); `a1_contact_reductions` **11/11 PASS** (1.34 s); `step3_selection_and_rewrite` **12/12 PASS** (3.07 s); `truck123d --lib offset2d` **12/12 PASS**; `sweep_row` 4 pins **4/4 PASS** (19.27 s).
  - Release thin-LTO `sweep_row_4ba61994.exe` (`CARGO_TARGET_DIR=target/session`, `-j 1`, 7m 03s):
    - **55/55 three-corpora release census PASS** (`C:\Users\stefa\look\scratch\guard_2aq_rows_4ba61994\comparison.csv`): `f1` **28/28**, `falcon_heavy` **14/14**, `hypercar` **13/13**, **`0` invalid boundary edges**, **`111.4 s` total** (down from `115.8 s` at `f35f9f77`, **~4.24× faster** than OCCT `472.85 s`).
    - **208-case `known.py`:** `167 exact / 17 close / 2 faceted / 18 refused / 4 wrong` — **0 regressions**.
  - **Merge:** Clean `--ff-only` merge `session/cover-domain` → `integration/kernel-bg` (`41bfd22e..4ba61994`) in `C:\Users\stefa\look` with live `loop/STATE.md` preserved.
- **Phase A3 Visual Proof — 6/6 Full Assemblies Exported & Rendered (`C:\Users\stefa\look\scratch\phase_a3_renders\`, RTX 5050 DX12 via `target/release/look.exe`, 2×2 `front,right,top,iso` 512×512/tile technical atlases, visually inspected):**
  - `f1`: **815 parts**, **1,672,270 tris** (`29.29 MB`), `look` 444.7 ms → `f1_atlas.png` (crisp full F1 car)
  - `hypercar`: **1,449 parts**, **1,546,972 tris** (`27.57 MB`) → `hypercar_atlas.png` (crisp full hypercar)
  - `falcon_heavy`: **2,142 parts**, **707,724 tris** (`13.63 MB`), `look` 879.6 ms → `falcon_heavy_atlas.png` (crisp 3-core FH + 27 Merlin bells + fairing)
  - `f14d`: **3,034 parts**, **1,328,650 tris** (`25.01 MB`, exact `19.24 m × 19.54 m × 4.87 m` Tomcat bounds), `look` 689.9 ms → `f14d_atlas.png` (crisp full F-14D; visual inspection caught real `door.py:5053` `_Part.moved` in-place mutation bug that had shifted 929 fasteners by 1.8 km)
  - `motorbike`: **46 parts**, **99,415 tris** (`1.74 MB`), `look` 445.9 ms → `motorbike_atlas.png` (crisp full scooter/motorbike from its 23 world-posed sub-parts; note `motorbike.py` `_revolute_mate` assembly path hit a 6-edge R3 unpaired_cells refusal to inspect later)
  - `qdd_actuator`: **153 parts**, **132,596 tris** (`2.38 MB`) → `qdd_actuator_atlas.png` (crisp full actuator with cooling fins, retainer bolts, planetary gears, output flange, connectors; excludes only pre-existing `make_connector('signal')` 0.5 mm O-ring groove cut)
- **Next step:** Hold Stage 0 / C0–C2 reconciliation until owner provides external-agent plan; first small follow-on is fixing `_Part.moved` / `Compound.moved` copy semantics in `corpus/ttc/door.py`.

### SESSION 2ap (2026-12-02) — Retired `edge_split_spike` / `border_split_spike` via direct `ring_splits` in DCEL
- **Commit** (on `session/cover-domain`, NOT merged): **`d659bb62`** (7 files, +362/-299):
  - `vendor/truck/truck-shapeops/src/boolean/float_cover/trim_domain.rs`: added `FaceArc::border_split(uv, id, model)` and `FaceArc::is_border_split()` for 1-point direct boundary-segment split records (no synthetic interior segment or `1e-6` tip).
  - `vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs`: plumbed `ring_splits: &[Point2]` into `assemble_float_for_cover` / `assemble_rows` / `build_dcel_with_splits` / `build_dcel_with`'s `ring_ends`; propagated `ring_end` splits across `Hit::Overlap` collinear segments; added 2 unit tests (`ring_splits_subdivide_outer_boundary_without_interior_spikes`, `ring_splits_coexist_with_interior_hole_cuts_without_slit_tips`).
  - `vendor/truck/truck-shapeops/src/boolean/float_cover/arrangement_snap.rs`: partitioned `FaceArc::border_split` into `ring_splits` + `split_records` (snapping points within `1e-9` onto the ring foot), allowed ring-split-only faces (`arcs.is_empty() && !ring_splits.is_empty()`) to assemble cleanly without synthetic spike arcs, and registered `split_records` in `canonical_vertices_vec`.
  - `vendor/truck/truck-shapeops/src/boolean/float_cover/trace_reconcile.rs` & `incidence.rs`: retired all four `1e-6` inward spike producers (`border_split_spike` `0x5000e0...`, `edge_split_spike` `0x5000f0...`, point-contact spikes `0x5000d0...`, and `split_own_faces` spikes `0x5000eb...`) plus the redundant `LOOK_KEEP_ARC_END_SPIKES` (`edge_split_spike_arc_end`) pruning pass; allowed 1-point border splits in `table_point_rules` (Rule B), `join_arc_ends_to_lists_only`, and `check_end_attachment`.
  - `vendor/truck/truck-shapeops/src/boolean/float_cover/arc_postpass.rs` & `tests.rs`: skipped `FaceArc::border_split` in `unify_face_placements`; updated `drop_duplicate_arcs` to deduplicate 1-point border splits by `(id, uv within 1e-9)` rather than `id` alone (caught on `f14d/inlets` sliver face `1:849` where one seed splits two edges) + added unit test `drop_duplicate_arcs_keeps_same_id_border_splits_at_distinct_uvs`.
- **Evidence (quick profile, `CARGO_TARGET_DIR=target/session_fast`, `-j 1`, at `d659bb62`):**
  - `cargo fmt --all -- --check`: **PASS**
  - `cargo check --profile quick --locked -j 1 -p truck-shapeops -p truck123d`: **PASS**
  - `truck-shapeops --lib`: `face_arrangement` **13/13**, `incidence` **26/26**, `drop_duplicate_arcs` **1/1**: **PASS**
  - `truck123d --lib offset2d`: **12/12 PASS**
  - `a1_contact_reductions`: **10/10 PASS** (1.47 s); `step3_selection_and_rewrite`: **12/12 PASS** (4.21 s)
  - `sweep_row` 4 pins (`ruled_tangency`, `grazing`, `loft_apex`, `airbox_m000_surface_volume`): **4/4 PASS** (19.44 s, down from 27.40 s at `2f0d2d0a`)
  - Live Tier-1 quick-pyd probes: `f14d` (`inlets` 949,506,727.0, `nozzles` 582,383,958.0, `empennage`, `wings`, `aft`, `cockpit` — with `LOOK_LOFT_APEX=1`), `motorbike/exhaust` (1,859,847.8), `qdd_actuator` builders (`housing` 26,003.54, `stator` 26,276.0, `sun_gear` 3,897.82, `planet_gear` 7,621.1, `rear_cover` 23,176.14, `carrier` 13,620.51, `output_flange` 15,769.73, `driver_pcb` 8,886.94/150.0, `make_connector('power')`), `examples` (`clevis_bracket_lightening_cutouts`, `l_bracket`): **PASS** (note: `qdd_actuator.make_connector('signal')` R4 `ClassificationParity` confirmed pre-existing on `f35f9f77`).
- **Next step:** Owner decision on merging `session/cover-domain` (`d659bb62`) → `integration/kernel-bg`, or continuing with Phase A2 Tier-2 follow-ons (`lyra/palm.py:151`, `juno/pelvis.py:131`, `qdd_actuator` `make_connector('signal')`) / Phase A3 visual proof renders.

### SESSION 2ao (2026-12-02) — Phase A2 batch 2 complete: 100% Tier-1 upstream closure (`qdd_actuator` 15/15, `motorbike` 21/21, `f14d` 10/10)
- **Commit** (on `session/cover-domain`, NOT merged): **`2f0d2d0a`** (7 files, +467/-14):
  - `truck123d/src/realize/leaf/analytic.rs`: replaced faceted 192-face `revolve_profile` sphere (`0.34 mm` chord dip against exact rational cylinders) with **Cobb's exact 24-face pole-free `(4, 4)` biquartic rational cube-sphere**, subdivided `2 × 2` per cube face so `x=0, y=0, z=0` lie on exact patch seams, with exact `11.25°` angular boundary stops matching `Cylinder`'s `RING_SEGMENTS = 32` (`min_w = 1.0`, radial error `< 1e-12`). Also eliminates spheres from C0 pole deflation.
  - `vendor/truck/truck-shapeops/src/boolean/nclassify.rs`: `authored_cells_on_other_leaves` now evaluates curved `RationalNet` edge midpoints at `0.5 * (uv_a + uv_b)` instead of the straight-line chord midpoint `0.5 * (a + b)` (which sagged `0.19 mm > band` off `R = 40` circular rims on tangent spheres).
  - `vendor/truck/truck-shapeops/src/boolean/incidence.rs`: `split_own_faces` now recomputes `used` after `drop_border_arcs` when `dropped > 0`, preventing orphaned table samples (`0x5000cc...`) whose sole carrier was a dropped border arc from one-sidedly spiking their own leaf (`0x5000eb...`).
  - `vendor/truck/truck-shapeops/src/boolean/float_cover/arrangement_snap.rs` & `seed_float.rs`: `remap_float_cell_resolved` now strips zero-length collapsed self-edges (`ids[from] == ids[to]`) alongside `X -> Y -> X` backtracks, eliminating duplicate consecutive loop vertices `[0, 0, ...]` (`f14d/inlets` stance `aft` face `0:869 #2`); `fragment_sample_from_ear` skips zero-area/collinear ear triples so ear sampling cannot land on a boundary edge and trigger false coincidence drops.
  - `corpus/ttc/door.py`: added head-to-tail edge chaining/reversal in `Wire.__init__` (`_chain_wire_edges`, fixing `f14d/nozzles` bowtie meridional loop R1 `WindingAuditFailed`); tightened staggered tool extrusion padding in `_PrismBoolean._node` (from `3×–9×` / `36–108 mm` over-extrusion down to `0.5%` staggered padding, fixing `qdd_actuator/sun_gear` R6 `AssemblyNonManifold`). Note: also recorded a latent 3-leaf kernel edge case uncovered during `sun_gear` triage (cylinder passing through two coplanar annuli sharing its bore radius at `z = 6.8`).
  - `truck123d/tests/a1_contact_reductions.rs`: added `x_axis_muffler_double_tangent_capsule` real-geometry regression test.
- **Evidence (quick profile, `CARGO_TARGET_DIR=target/session_fast`, `-j 1`, at `2f0d2d0a`):**
  - `cargo fmt --all -- --check`: **PASS**
  - `cargo check --profile quick --locked -j 1 -p truck-shapeops -p truck123d`: **PASS**
  - `a1_contact_reductions`: **10/10 PASS** (1.40 s)
  - `step3_selection_and_rewrite`: **12/12 PASS** (3.28 s)
  - `truck123d --lib analytic`: **8/8 PASS** (0.02 s); `--lib offset2d`: **12/12 PASS** (0.01 s)
  - `sweep_row` 4 pins (`ruled_tangency`, `grazing`, `loft_apex`, `airbox_m000_surface_volume`): **4/4 PASS** (27.40 s)
  - Live Tier-1 quick-pyd checks: `qdd_actuator` **15/15** (`housing` 26,003.54, `stator` stack 26,276.0 / windings 7,998.4, `sun_gear` 3,897.82), `motorbike` **21/21** (`exhaust` 1,859,847.8), `f14d` **10/10** (`nozzles` 366 solids 582,623,993.2, `inlets` 208 solids 949,506,727.0), `examples` **30/30**.
- **Next step (owner-approved):** retire `edge_split_spike` (`0x5000f0...`) and `border_split_spike` (`0x5000e0...`, plus `0x5000eb...`/`0x5000d0...`) by passing boundary split points directly into `face_arrangement::build_dcel_with`'s `ring_ends`, eliminating synthetic `1e-6` degree-1 interior geometry.

### SESSION 2an (2026-12-01) — Phase A1 complete + Phase A2 batch 1 (examples 28/30, qdd_actuator 14/15, f14d lofts)
- **Commits** (on `session/cover-domain`, NOT merged):
  - `12757ce1` **Phase A1 (thin `door.py` vocabulary + M4–M7 Rust/Python wiring):**
    - `corpus/ttc/door.py`: added `RigidJoint`/`RevoluteJoint` (+ `_Frame._inverse`, `Axis.location`, `_Shape.joints`, `_move_shape_in_place`), `make_face` list flattening, `Edge.edges`, `Wire +/-/& Face/list`, nested `_PrismBoolean`, `revolve(Wire)` & curved closed profiles; fixed `_Builder.__enter__` `BuildPart` scoping (`same_scope = active._python_frame is sys._getframe(1)`, fixing `examples/clevis_bracket_lightening_cutouts` phantom unmoved lug); replaced `import build123d` inside `_spline_rational_net`/`_certified_bbox_carrier` with direct `OCP.GeomAPI.GeomAPI_Interpolate`/`OCP.BRepPrimAPI.BRepPrimAPI_MakeBox` (fixed `f14d` D9 and `w16` `Matrix` collision, cut per-process startup `5.29 s -> 0.49 s`); wired `_ShellRewriteResult`, `bd_compute_rmf`, and spline 2-D offset.
    - `truck123d`: added `TreeNode::ShellRewrite` / `Recipe::ShellRewrite` (`ShellRewriteMode::{Auto, Local, GlobalMiter, GlobalRound}`) exposing M5 `shell_result_table` + M7 `global_shell_solid_with_join` with Boolean re-entry (`place_result_table_as_leaf`); added `bd_compute_rmf` (M4); wired `ProfileEdge::Spline` biarc offset into `bd_offset2d` (M6); added `shell_rewrite_open_closed_and_boolean_reentry` in `tests/step3_selection_and_rewrite.rs`.
  - `b2bcd5ba` **Phase A2 batch 1 (surgical Tier 1–2 kernel fixes):**
    - `vendor/truck/truck-shapeops/src/boolean/face_arrangement.rs`: (1) `build_dcel_with` now splits collinear overlapping segments on `Hit::Overlap` and inserts all boundary-riding arc vertices (within `POINT_TOL` of the outer ring) into `ring_ends` (fixes tangent equator arc `no_faces=4` on `Cylinder(30,100) + Sphere(30)` capsule); (2) `cut_face_holes` computes DCEL vertex degrees and excludes degree-1 dangling slit tips (e.g. `edge_split_spike` inward tips at `1e-6` off the boundary) from hole-cut endpoints so hole cuts never convert removable boundary spikes into surviving partnerless trace edges (fixes `qdd_actuator/housing` R4 `SeedUncertified: partnerless_edges`).
    - `vendor/truck/truck-shapeops/src/boolean/cover_term.rs`: `on_boundary_vote` now decides a planar convex same-facing coplanar face strictly enclosed in another leaf's boundary (outward probe outside, inward probe inside, all corners on boundary, all non-coplanar faces zero-measure contact) whole so R4's coincident-face rule keeps the single lowest-index copy (fixes `qdd_actuator/stator`).
    - `truck123d/tests/a1_contact_reductions.rs`: added 3 real-geometry regression tests (`cylinder_plus_tangent_cap_sphere_capsule`, `stator_tooth_shoe_coplanar_enclosed_face`, `housing_annular_wall_with_two_flush_standoffs`).
- **Evidence (quick profile, `CARGO_TARGET_DIR=target/session_fast`, `-j 1`, at `b2bcd5ba`):**
  - `cargo fmt --all -- --check`: **PASS**
  - `cargo check --profile quick --locked -j 1 -p truck-shapeops -p truck123d`: **PASS**
  - `a1_contact_reductions`: **9/9 PASS** (0.96 s)
  - `step3_selection_and_rewrite`: **12/12 PASS** (3.17 s)
  - `truck123d --lib offset2d`: **12/12 PASS** (0.00 s)
  - `sweep_row` 4 pins (`ruled_tangency`, `grazing`, `loft_apex`, `airbox_m000_surface_volume`): **4/4 PASS** (112.05 s)
  - Live quick-pyd checks: M4 RMF (3 frames), M6 spline offset (104 edges), M5/M7 open box shell (424.0) + Boolean re-entry (411.43); `examples` **28/30** (all 28 3-D scripts); `qdd_actuator` **14/15** (`housing` OK V=26,003.5, `stator` OK V=34,274.4); `f14d` `empennage`/`wings`/`details` OK; `motorbike/exhaust` cleared R3 `no_faces=4` -> R6.
- **Diagnosed next (ready for Phase A2 batch 2 without rediscovery):**
  - `qdd_actuator/sun_gear`: `gear + [neck, flange]` R6 `AssemblyNonManifold` on shared bore circle `r = 7.5, z = 8.3` (leaf 26 cylinder has 88 vertices vs leaf 27 planar annulus 32 authored vertices).
  - `motorbike/exhaust`: later union R6 `AssemblyNonManifold` after capsule clears R3.
  - `f14d/nozzles` (R1 `WindingAuditFailed`: `edge 3 (0-1) is not oriented once each way (uses 1, forward 0)`) & `f14d/inlets` (R6 `AssemblyNonManifold`).
  - `lyra` (`palm.py:151`) & `juno` (`pelvis.py:131`) single R3 refusals.

### SESSION 2am (2026-12-01) — M3–M8 complete + C0–C5 closure spec draft
- **Commits** (on `session/cover-domain`, NOT merged):
  - `cdf450f0` **M3:** `RationalNet::eval_jet2_uv` (`nary.rs`), Proposition 1.4 cached univariate separable Bézier extraction `B = E_u P E_v^T` (`carrier_spline.rs`, witnesses `m3.extraction_ops_computed` / `m3.extraction_cache_hits`), and Theorem 4.3 exact homogenized Bernstein parametric–implicit scalar SSI (`scalar_ssi.rs`: all 5 analytic types, extraneous cone-nappe hull exclusion, 2-D subdivision for interior closed loops & Morse critical zeros, 2-D UV continuation with `ride_edge` + chart-linearity sag check wired into `float_trace.rs`, opt-out `LOOK_NO_SCALAR_SSI=1`).
  - `3e192155` **M4:** `truck123d/src/realize/leaf/guided_loft.rs` (L1 correspondence with explicit anchors + separation margin, no forced `r=2` bypass; Theorem 3.1 exact piecewise-affine crossing reparameterization; L2 Double-Reflection RMF with `HolonomyPolicy`; L3/L4 `BandedFactor` + factorized Gordon with explicit `CrossingPolicy`, rational log-weight bipartite cycle check, and M3 `SeparableExtractor` denominator audit). Port record added to `docs/M0_REUSE_AUDIT.md`.
  - `bf45a2e1` **M5:** `boolean/distance_oracle.rs` (shared BVH with Theorem 6.4 threshold-first early exit & ball-vs-level-set pruning, Theorem 6.3 non-adjacent collision screening retaining folded same-face pairs) and `boolean/shell_rewrite.rs` (Theorem 6.1 signed focal-homotopy check across `[0, t]` catching double-inverted post-focal regions, exact offsets for all 5 analytic carriers, `stars.rs`/`graphdisk.rs` star projection, closed & planar zero-offset open-rim `shell_result_table` + R2–R6 Boolean re-entry). Port record added to `docs/M0_REUSE_AUDIT.md`.
  - `2027eb1d` **M6:** Track A-2 in `offset2d.rs` (`Spline2` 0/1/2-jet, even-multiplicity curvature root isolation via `f'=0`, Theorem 2.1 surviving intervals, Prop 2.4 source-domain trimming, adaptive bounded-error $G^1$ biarc fit) + Track D-C in `shell_rewrite.rs` (lazy borrowed `SplineOffsetEvaluator` with fused Weingarten jet via `eval_jet2_uv`, Theorem 6.4 source-domain cell rejection with `m6.fit_spans_*` witnesses, deferred constrained bicubic `RationalNet` fit + post-fit error & boundary-attachment audit).
  - `fded809f` **M7 + C0–C5 spec:** `boolean/candidate_arrange.rs` (boundary-first two-sided classification $b^+(f)\ne b^-(f)$ with zero explicit 3-D cells, pluggable `RegionSelector`, 2-D planar DCEL + T-junction splitting, pinch-edge/pinch-vertex `CriticalNonManifold` refusal, `global_shell_solid` with `SharpMiter` vs normal-cone-pruned `RoundedEuclidean` modes; exact 2-D ear-clipping added to `distance_oracle.rs`), plus audit-ready `docs/CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md` (Part I zero-jargon theory + Part II C0–C5 4-primitive implementation blueprint).
  - `bcb1aefe` **M8:** `boolean/float_march.rs` (Theorem 4.6 `cofactor_tangent_4d` with scale-invariant `MonotoneAxis` selection, column-equilibrated `Factor3x3`, parameter-convergent `monotone_3x3_corrector_and_deriv` returning exact implicit derivative `y' = -F_y^{-1} F_t`, `ArcChart` with $O(h^4)$ cubic Hermite + 3×3 `eval_at`, `build_arc_charts`, `march_intersection_monotone`; default `march_intersection_with` upgraded to `CofactorPredictor4x4` with cached 1st derivatives + conditioned 3×3 monotone rescue before step halving; `LOOK_NO_MONOTONE_MARCH=1` opts out).
  - `f35f9f77` **R6 perf:** Lazy `ResultTable` via `OnceLock` + `SourceFaceHint` in `nary.rs`/`nassemble.rs` (zero cost for intermediate Booleans and non-table consumers) + fast `face_area_and_centroid` (1-pass Dunavant7 / Newell instead of 40k-eval `integrate_net_boundary` during `from_assembly`; `exact_volume_and_area` stays exact) + warm-started UV inversion & cached per-face 9×9 grid in `recover_face_net` + direct `loop_uv` lookup in `rational_faces_tangent_at`. Dropped `f1/corner_fl` `R6-assemble` from `61.0 s` (release) to `0.35 s` (quick) and total 55-row release census to `115.81 s`.
  - `787413b3` **`door.py` perf + planar profile booleans:** `_Part._boolean` list operands now use `_grouped_boolean_node` (single realization instead of $O(N^2)$ sequential per-element realizations: `qdd_actuator` `housing` dropped `>60 s -> 0.29 s`), `_kernel_facts` under `_REALIZE=1` calls cached `bd_realize_facts` directly (1 realize instead of 2–3), and `Face._profile_boolean`/`_PrismBoolean._extend` accept list operands, multi-contour `Face` bases, and closed `Wire` operands (unlocking `qdd_actuator` 30T `planet_gear` 0.49 s and 84T `ring_gear` 2.73 s).
- **Key traps resolved:**
  - `scalar_ssi` needed `ride_edge`, chart-linearity sag check, and `out.length > tau_in` guard so `torus_t_then_half` passes R6 cleanly.
  - Replacing orthogonal-plane stationing wholesale with fixed-coordinate stationing in `march_intersection_with` shifted sample phase slightly on `airbox_m000` `pair=((0, 35), (1, 4))` and landed inside a 0.024 mm faceted-rim chordal trim sliver; keeping orthogonal-plane stationing fed by the Theorem 4.6 4-D cofactor predictor (`CofactorPredictor4x4`) + conditioned 3×3 rescue preserves exact stationing while still reducing `ders` evaluations, and exposes `march_intersection_monotone` + `ArcChart` cleanly for C1.
  - Eager `ResultTable::from_assembly` inside `R6-assemble` calling `integrate_net_boundary` on every curved face caused a 50–200× `R6-assemble` regression on `f1/corner_fl` and `f1/drivetrain`, fixed in `f35f9f77`.
- **Evidence:**
  - **Release (`f35f9f77`):** 55/55 enrolled corpus guard **PASS** (`0` invalid edges, `115.81 s` total vs. `155.50 s` pre-Step-3); 208-case `known.py` **0 regressions** vs. 2al (`167 exact / 17 close / 2 faceted / 18 refused / 4 wrong`); upstream `ttc_probe` (`branding` 3/3, `dfm` 5/5, `motorbike` 20/21, `examples` 23/30, `qdd_actuator` 12/15 sub-parts at `787413b3`).
  - **Quick (`bcb1aefe`..`787413b3`):** `cargo fmt --all -- --check` PASS; `cargo check` PASS; `truck-shapeops` M3–M8 lib 40/40 PASS + `result_table`/blend/shell/arrange 24/24 PASS; `truck123d` lib (`offset2d` 12/12, `guided_loft` 4/4) 16/16 PASS; `a1_contact_reductions` 6/6 PASS; `step3_selection_and_rewrite` 11/11 PASS (3.08 s); `sweep_row` 4/4 pins PASS.
- **Next session start:** (1) Close the remaining 3 `qdd_actuator` sub-parts (`housing` R4 `SeedUncertified`, `stator` R3 `carrier-refused`, `sun_gear` R6 `AssemblyNonManifold`) + `motorbike/exhaust` + `examples/clevis_bracket` + `RigidJoint`/`RevoluteJoint` (~4 examples) in quick profile; (2) add the small `door.py` vocabulary items unlocking `w16` (`make_face`, `Matrix`, `revolve(Wire)`) and inspect `lyra`/`juno` single R3 refusals; (3) incorporate external audit feedback on `docs/CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md` before starting C0–C5.

### SESSION 2al, continued (2026-12-01) — M2 nearly done; handoff
- **Commits** (on `session/cover-domain`, not merged): `29ec030e`, `f5fc692c`, `18926d1c`, `88169410`, `05e4cf04` (five fixes, above), then:
  - `bdd9d699` incidence alignment + volume:
    - Fillet re-entry had 192 edges whose two faces disagreed (`incidence.edge_nets_disagree_kept` 576): planar faces given a degree-(1,1) polygon net by `to_leaf_solid` counted their chord sides as exact. Now `incidence::is_chord_net` (item W10, `LOOK_NO_W10=1` = old).
    - `exact_volume_and_area` integrates rational faces by Green's theorem over the chart polygon (`integrate_net_boundary`; inner integral split at knots, sides split at knot lines, GL8, x4 pieces on rational nets; `LOOK_NET_FLUX_TRIANGLES=1` = old triangles). Loft fillet vs Pappus 1.3e-4 -> 2.1e-7.
    - `one_sided_touch` uses exact coincidence (`incidence::exact_at`, approved near-band policy; `LOOK_NO_EXACT_TOUCH=1`); the whole-face offset sample only moves when `membership::classify_point` says Boundary.
    - The ruled-tangent boundary snap uses the trace's `ROOT_UV_SNAP`. **Trap (tried, dropped):** a model-space root-on-side rule (`exact_at`) admits 3.6e-6 mm at |x| ~ 3600, far above root precision; it moved m017's run end 1e-6 mm and m022's volume (both tests caught it).
  - `7b6bc70f` M2 features:
    - **Edge agreement:** canal-support edges are subdivided (`agree_shared_edge`) until both faces' straight chart sides trace one curve within the identity band; zero E1 disagreements on re-entry (asserted in tests).
    - **Setback corners n >= 4** (planar network, port of `setback.rs` construction): cut 1.5x past the spring crossings, 2n rim, Hermite ribbons with exact rational arc rows, hub quads; corner advance = largest of 0.5, 0.25, ... of each cut keeping hub rails >= half their chord (0.5 folded the pyramid). Float-checked (regular + outward), interval counts not ported.
    - **Curved chamfer** (`BlendSection::Flat`): springs at chord distance from the TRUE edge point in the section plane (a chord point is off the edge by the sag: ~5% too much material on the rim before the fix).
    - **Strip consumption** (closed-chord case of `face_consumption.rs`): springs past a support seam -> the strip patches vanish, the patch beyond takes the rail.
    - Port record and departures (`experiment.rs` superseded; `deflate.rs` no M2 consumer; `contact3.rs` not built) in `docs/M0_REUSE_AUDIT.md`.
- **Evidence (quick):** m2_curved_blend 18/18 (pyramid apex: quarter turn 1e-10, slab IE 1e-8; rim chamfer vs Pappus 1e-7; seam-crossing fillet vs prism 1.3e-13; tee chamfer slab IE 1e-8); Step 3 11/11, a1 6/6, offset2d 11/11, sweep_row 15/16 (known airbox), lib `boolean::` 390/395 = HEAD (5 pre-existing: checks r3_to_r6, grade_census, 3 float_trace tests; verified on a HEAD worktree build). Guard A=`05e4cf04` vs B: known-answer set no bin changed; gridshell totals identical (15 ok / 79 wrong / 17 refused on both: check the gridshell exe mode before reading those absolute numbers).
- **Open, in order:**
  1. Release build + 55-row guard (`corpus_compare.py --engine look`, `loop/scripts/session/guard_ab.ps1` with `GUARD_ROWS=1`, row diff `compare_rows.py`; scripts live in the MAIN checkout `loop/scripts/session`, not the worktree's copy).
  2. Bisect the known-answer regression since 2026-11-22 (first suspects `70155059`/`1b3b83aa`).
  3. M2 rest: curved triple corner (`contact3.rs`), seam crossed mid-edge, oblique/curved end faces, slab through a blend band (R3 r3_incidence, fillet and chamfer alike), trace along an authored patch boundary (`LOOK_CANAL_ON_SEAMS=1`).
  4. M3 (lazy separable extraction + scalar SSI).
- **Host traps this session:** `python -` heredocs hang (PyManager shim) - twice more; a guard script with a wrong script path fails fast and silently inside a background job (read its log first); two concurrent quick builds starve memory (2 GB free) - run one at a time; the M2 suite now takes ~5 min quick.

### SESSION 2al (2026-11-30/12-01) — M2 in progress
- **`3da6f85c` M2 step 1** on `session/cover-domain`: `boolean/contact_witness.rs` (restricted `ContactWitness` + affine transport/restriction; `ResultTable::witnesses()`, dropped when a support group is replaced; exact analytic contact catalogue incl. equal-R crossing cylinders) and `boolean/blend_curved.rs` (rolling-ball fillet on any closed edge between plane/cylinder/sphere/cone/torus faces: joint centre+spring Newton per station on exact signed-distance offsets, supports re-charted on their own nets, canal = homogeneous cubic through exact station arcs + solved interior sections refined to 1e-7 x scale, sector regularity 1 - r k (N.e) ported from `construct/canal.rs`). `rewrite_blend` routes these edges, so tree/door/Boolean re-entry get it.
- **Evidence (quick):** `m2_curved_blend` 8/8 (boss-root torus closed form rel 7.2e-7; convex boss rim rel 1.3e-5; pipe tee canal dev 1.0e-7; tee rotation invariance; tee half-cut through the tree = v/2 at 1e-4), lib `contact_witness` 9/9, `blend_curved` 5/5; Step 3 11/11, a1 6/6, offset2d 11/11, sweep_row pins 4/4.
- **Traps found:** `edge.face_left` is not always the left entry of `segment_faces` (use the segment sets); chord-normal section planes cut the spine behind the end station near segment ends (rotate the plane between end tangents); one patch with ~190 knot spans under-integrates in `integrate_net_tri` (depth cap 4), so patches are capped at 36 sections. Convex boss-rim volume is 1.3e-5 rel off while canal dev is 3.6e-7: the planar support is a chord polygon closed by strip flux; not yet traced.
- **`truck123d --lib` tests:** PATH needs `C:/Users/stefa/AppData/Local/Python/pythoncore-3.14-64` (the `python` on PATH is the PyManager shim).
- **`ec14ba65`** door end-to-end: build123d `fillet(tee.edges().filter_by(BSPLINE), 0.4)` constructs.
- **`fadceea4` M2 step 2:** open curved edges ending on planar faces normal to the edge (exact end section in the end face) + end face consumption (boundary vertices inside the consumed band leave both loops); dispatcher re-finds later batch edges by face pair + midpoint (a rewrite renumbers restriction ordinals). Known answer: half-cylinder boss on a plate (axis 0.5 above), r 0.4: dv 0.263656 vs prism 0.263629; batch of both edges 2x. Note: boss axis exactly in the plate plane refuses at R3 (base Boolean, not investigated).
- **`539870d1` M2 step 3:** rational supports (`Field::Nets`: closest-point signed distance over a support group's patch nets; unit test matches the analytic cylinder to 1e-12); cone arm added to `same_smooth_surface` (cone patches were separate logical faces, rims split in quarters); cone frustum root fillet vs Pappus: dv 0.451977 vs 0.451953.
- **Findings:** (1) a spline-section loft refuses at R1 "loft cap triangle has no admitted exact planar chart", so no realize fixture yields rational supports yet; (2) cutting the filleted tee at its symmetry plane (which holds canal patch boundaries) gives run-to-run volumes 0..4e-4 off: Boolean nondeterminism on a coincident configuration, not investigated; the re-entry test now trims the pipe ends (exact, 3/3 at 1e-5).
- **Departure (recorded):** `kernel/canal.rs` R7 is ported as the float joint station system (signed-distance offsets, closest-point inversion for nets); its interval tube certificate is not ported, so blends grade `FloatDecided` with measured residual and canal deviation.
- **Follow-up fixes (owner: "fix these"), all on `session/cover-domain`:**
  - `29ec030e` determinism + chart recovery: `extract_logical_edges` / `assign_smooth_face_groups` / `merge_coplanar_planar_faces` walked half-edge HashMaps (per-process seed), so a closed chain started anywhere and a fillet's patch layout drifted run to run; now BTreeMaps, bit-identical. Boolean results kept a trimmed B-spline face's stale chart unless the net looked quadric or the loop had <= 16 points -> vertex-fan volume; now always `recover_face_net`. Symmetric cuts of the filleted tee keep whole/2 to 1e-10 (were 0..4e-4 off). Canal patch boundaries offset half a patch from primitive seams; `LOOK_CANAL_ON_SEAMS=1` reproduces the remaining gap: **a trace running exactly along an authored B-spline patch boundary is not identified with it (R6 unpaired authored vs traced points)**.
  - `f5fc692c` `strip_flux` closed chord-vs-curve slivers with 16 straight pieces (O(1/N^2)); now exact across the ruling + 8x8 Gauss-Legendre. Plain R4x6 cylinder volume error -2.5e-3 -> 3.5e-11; torus rim fillets ~1e-10; curved fillets <= 2.4e-8. **Every `exact_volume_and_area` volume moves (toward exact): re-baseline volumes taken from it in the release guard.**
  - `18926d1c` the "spline loft fails at the cap" was my fixture (a closed spline must repeat its start point exactly). Rational patches of one source leaf that are G1 across a shared edge now group into one logical face; `outward_normal_at` answers for rational faces (closest point, oriented by the chart loop). Loft-supported root fillet vs Pappus: 1.3e-4 (cone 1.5e-7); the loft residual is in integrating its trimmed B-spline faces (depth-8 quadrature: 1.0e-4 at 18x time, not kept). `SplineNet` re-exported.
  - `88169410` Krawczyk certification of every analytic station (private outward-rounded interval type; plane/cylinder/sphere/cone/torus fields): all stations of tee/cone/rims/boss certify, enclosures ~1e-14; rational supports stay float-decided; surface between stations stays measured.
  - `05e4cf04` "boss axis in the plate plane" was an internal tangency (cylinder resting on the plate bottom along a seam ruling): boundary double roots snap to [0,1] in `ruled_tangent_sample`; `one_sided_touch` accepts curved faces by control-point hull; `decide_one` moves the sample off a touch line on planar convex faces (`cover.whole_face_offset_sample`). Thin and thick plates exact (4e-14).
  - Evidence each step: m2 15/15, Step 3 11/11, a1 6/6, offset2d 11/11, sweep_row 15/16 (known airbox only).
- **Known-answer set A/B (`loop/scripts/session/known/known.py`, 208 cases):** today's five fixes change no bin (base = kernel files at `539870d1`). **But both builds differ from `known/run_hc20.json` (2026-11-22): 4 wrong (gridcurved shift/small union 2.2e-3/1.1e-3, cone_bolt_union_ie 1.4e-4, m022_cone_cylinder_minus_touching_bolt 1.7e-3) and exact->refused on ff_flush/ff_side union d=0 and +-1e-7, vv/ve -1e-7.** These entered between 2026-11-22 and `539870d1`; first suspects `70155059`/`1b3b83aa` (2ak flush faces, arc-end spike prune). Bisect before merging.
- Tools: scratch exes `sweep_row_base.exe` / `sweep_row_2al.exe` and `known_base.json` in the session scratchpad (not durable).
- **M2 remaining:** spring crossing a support patch seam at an edge end (refuses today), oblique/curved end faces, n>=4 setback corners (`setback.rs`), curved chamfer.

### SESSION 2ak (2026-11-30)
- **Commits on `session/cover-domain`:** `237d15bc` probe harness; `820a039e` door builder mode (`BuildPart`/`BuildSketch`/`Mode`/`add`/`Locations`/`PolarLocations`/`GridLocations`), `Frame * BooleanResult`, `Wire.make_polygon`, `Face.make_surface`, `arc_center`, edge `bounding_box`, realize query cache (16 trees; `LOOK_NO_REALIZE_CACHE=1`), unbounded tree depth on a 512 MB stack; `70155059`+`1b3b83aa` flush faces (back-to-back whole faces decided by the on-boundary rule; an edge-split spike lying along an imprinted arc that leaves its point is pruned, `LOOK_KEEP_ARC_END_SPIKES=1` keeps it); `bba2c344` M0; `202ca958`+`0a1fb130` M1.
- **Upstream text-to-cad probe (quick, realize path, scratchpad harness `ttc_probe.py`/`ttc_drive.py`, upstream re-cloned):** examples 20/30 at `820a039e` (+`l_bracket` after the flush fix), branding 3/3, dfm 5/5, motorbike 17/17 originals still build + `engine`. Remaining: `clevis_bracket` (R6 non-manifold, not investigated), `retainer_plate` (R3 unpaired cells), `exhaust` (swept faces), joints (`RigidJoint`/`RevoluteJoint`, vocabulary), 4 non-part scripts, and quick-profile timeouts (`rear_shock`, `frame`, `qdd_actuator`, `juno`, `radial_engine`, `phone_holder`).
- **Known answers added:** `a1_contact_reductions` (flush wall both orders, resting cut, corner block in an L); `offset2d` 11 unit tests (Steiner area, miter/bevel incl. curved corners, shrink/vanish, disk, hole fill, neck split vs exact lens, concave L, stadium, rigid/scale invariance).
- **Host trap:** wall times varied ~3x between identical runs of one build on 2026-11-30 (AC power, idle CPU); an apparent 3.7x regression was this noise. Do not record timings from this host without repeated runs. rustc crashed twice with STATUS_STACK_BUFFER_OVERRUN under low free memory (~2 GB); a retry built.
- **door.py fixes:** `_contour_contains` built its plane normal from the first three samples, which coincide on line rings, so nesting tests on line rings always failed; it now uses the ring's Newell normal (nested line-ring cuts can now take the multi-contour face path). `offset(face)` goes through `bd_offset2d`; a neck split returns a list of faces whose extrude is a group of separate solids (fusing disjoint prisms is refused by R6).
- **Owner directive (2026-11-30):** port the quarantined modules the spec names; "unused" is not a reason to skip; any departure needs a stated reason (recorded in `docs/M0_REUSE_AUDIT.md`).
- **Next session start:** M2 (curved fillets) per the reuse audit; optionally the R6 non-manifold on `clevis_bracket`; release guard before merge.

### SESSION 2aj (2026-11-30)
- **Commits on `session/cover-domain`:** `b6590157` (Step 3 full implementation + 11-test acceptance suite, 22 files, +8,224/-84) and `4f91787d` (`docs/CONSTRUCTIVE_FEATURES_BUILD_SPEC.md` Rev 2 incorporating all 11 mathematical corrections from the external CG audit + M0–M8 roadmap & LOC plan).
- **Key bugfixes during Step 3 verification:** coplanar planar-face quotient merging (`merge_coplanar_planar_faces`), pole-departure UV edge strip in `exact_volume_and_area()` (fixed 0.076 volume error on all-12 rounded box spherical corners), active-`loop_uv`-restricted `ResultTable::bbox()`, unified 4-case circular rim `radial_sign`, and holed-planar-face triangulation in `ResultTable::to_leaf_solid()` for R3 Boolean re-entry.
- **Upstream corpus probe:** Verified **17/21 `motorbike`** parts constructing live and pinpointed the 4 tiny `door.py`/caching gaps blocking `juno`, `lyra`, `branding`, `qdd_actuator`, `dfm/sheet`, and `f14d/{aft,inlets,nozzles}`.
- **State hygiene:** Archived 6,545 lines of historical logs verbatim to `loop/STATE_ARCHIVE_2026_11.md` and compacted `loop/STATE.md` to this ~150-line live control sheet.
- **Next session start:** Pick one of: (a) land the 4 tiny `door.py` + `query.rs` memoization wins above to unlock `motorbike` (20+/21), `branding` (3/3), `qdd_actuator`, `juno`, `lyra`, and `dfm`; (b) run release guard to prep `session/cover-domain` for merge into `integration/kernel-bg`; or (c) start **M0 + M1** (dead-code cleanup + analytic curved 2-D offsets) from `docs/CONSTRUCTIVE_FEATURES_BUILD_SPEC.md` Rev 2.
