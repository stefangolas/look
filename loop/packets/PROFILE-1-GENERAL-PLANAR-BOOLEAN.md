# WORK PACKET PROFILE-1-GENERAL-PLANAR-BOOLEAN — closed-form planar cap flux for the degenerate fan cap (register 4b)

Measured 2026-09-16 (fresh release pyd at HEAD, MEM-3 door protocol, serial,
installed pyd untouched):

- `f1/suspension_front` refuses `E_UNSUPPORTED_ENVELOPE` / `non_canonical_carrier`
  at **phase: admission**, carrier `trim_prism*trim_prism`, verb `cut`, via the
  boolean pair consult (0.8 s — the MEM-3 ordering hoist works; the refusal is
  typed and fast).
- `f1/suspension_rear` (same `_rocker` lightening cut) burns >300 s before the
  same refusal — the register's known "~200 s slow refusal" class.
- `docs/F1_HYPERCAR_GAP_REGISTER.md` section 4b names the gap precisely: the
  FHC-TRIM trim-extrude envelope extracts the coaxial through-cut EXACTLY, but
  the exact planar cap is a fan whose **normal cone degenerates at the loop
  centroid**, so the landed RDEF-M2 tangential-sandwich admission refuses
  `SingularParametrization` (marshaled as `unsupported_envelope` /
  `non_canonical_carrier`). No numeric shortcut was taken — correct.
- `hypercar/lighting` (previously recorded as a HANG) now answers typed in
  bounded wall (`E_NESTING_INVALID`, face_boolean, non-nested contours) — the
  hang record is stale; this packet does NOT target it.

The register's verdict: **mechanical+ within landed theory — 2 rows** (both
suspension rows). The planar cap is FLAT; its exact flux has a closed planar
form already landed for other carriers' caps.

```yaml
id:          PROFILE-1-GENERAL-PLANAR-BOOLEAN
contract:    [PROFILE-1-GENERAL-PLANAR-BOOLEAN]
class:       design
crates:      [truck123d]
depends_on:  []
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/planar_cap_flux.rs
read_allow:
  - docs/F1_HYPERCAR_GAP_REGISTER.md
  - docs/HANG_DIAGNOSIS_MEMBERSHIP_PROFILING.md
  - loop/results/MEM-3-FUNNEL-ORDERING.json
tests_required: [truck123d/tests/planar_cap_flux.rs]
anchors:
  - {id: A1, min: 20, cmd: "grep -cE 'SingularParametrization' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 1, cmd: "grep -cE '\\bfn spline_loop_area_vector\\b' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 10, cmd: "grep -cE '\\bspline_loop_area_vector\\b' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 10, cmd: "grep -cE 'trim_prism' truck123d/src/bd_bridge.rs"}
budget:      {turns: 45, ctx_tokens: 140000}
```

Anchors measured 2026-09-16 at HEAD `3589056f` (A1=28, A2=1, A3=11, A4=15).
Re-measure EVERY anchor at dispatch (the LP-ADM/LOFT-1 chain is landing into
`bd_bridge.rs` ahead of this packet; anchors were chosen away from its rename
targets but the counts WILL move).

## Pre-made judgements (do not relitigate; deviations go in RESULT notes)

1. **Planar-cap fast path, exact form.** When the tangential-sandwich
   admission refuses `SingularParametrization` on a cap whose carrier region
   is the recorded trim profile's plane, the cap's flux contribution is
   computed through the closed planar form — the landed
   `(1/3) * |area| * dot(normal, point)` cap machinery over the profile loop
   (the same form the line-loft and spline-loft arms use for their exact
   planar end caps, `spline_loop_area_vector` lineage) — and that cap leaves
   the fan/sandwich path entirely. The cap is exactly planar BY CONSTRUCTION
   (it is the recorded profile face of the trim prism); no planarity
   tolerance is introduced.
2. **No verdict changes for non-degenerate caps.** A cap the sandwich
   machinery certifies today must take the identical path with bit-identical
   facts. The fast path engages ONLY on the `SingularParametrization` +
   certified-planar-carrier combination, which today ends in refusal.
3. **The composition must still certify.** With the cap's flux supplied in
   closed form, the pair composition (body minus tool, the `_rocker`
   through-cut) reaches the certified solver like any other admitted pair;
   the row's expected verdict is CONSTRUCT with a certified bracket — or a
   typed refusal from a LATER stage, recorded honestly. A new refusal at the
   same stage is NOT acceptable (that is the packet's target).
4. **The slow refusal dies with the target.** After the fast path, the
   suspension rows' first boolean verb must answer in bounded wall (record
   the measured wall; the register's ~200-300 s slow-refusal class on this
   cell is the old path burning before `SingularParametrization` fires —
   if any burn remains on the NEW path, that is a RESULT finding, not an
   accepted outcome).
5. **No new theory.** The planar cap's flux is elementary (a flat region's
   `(1/3) x·n` integral is the landed cap form); the re-parametrization
   alternative (move the fan origin off the degenerate centroid) is the
   documented FALLBACK only if the closed form cannot be wired into the
   sandwich composition without touching soundness-critical code — pick it
   only with the deviation recorded.
6. **No public-signature changes.** `bd_facts` JSON-in/JSON-out stays.

## Done-when

1. `cargo check -p truck123d --tests --locked` green; `cargo fmt --all --
   --check` clean.
2. New suite `truck123d/tests/planar_cap_flux.rs` green (NEW FILE: no
   `unwrap`/`expect` in helpers without a same-line justification). Required
   tests:
   (a) a synthetic coaxial trim-prism through-cut whose cap fan degenerates
   at the loop centroid (the recorded `_rocker` shape, simplified) — the
   pair ADMITS and its facts match an independent prism-moment derivation
   (the landed moment-derivation test pattern);
   (b) a non-degenerate cap takes the existing path — facts bit-identical
   to the pre-packet arm (regression pin);
   (c) the degenerate cap's closed-form flux equals the analytic
   `(1/3) d A` value for a known planar profile exactly (H-3 only on the
   float-equality form).
3. Existing suites green unmodified: `rdef_m2_sandwich`, `trim_prism_
   extrude_admission`, `trim_extrude_envelope`, `facts_cache`.
4. Door probe re-run (fresh python per row, serial, 120 s outer cap, staged
   release pyd), recorded in RESULT: `f1/suspension_front` and
   `f1/suspension_rear` — the `phase: admission` refusal must be GONE: each
   row either CONSTRUCTS or refuses typed from a LATER stage with the wall
   recorded. Neither row may burn >120 s.
5. `RESULT.json` at the worktree root. **COMMIT the work BEFORE writing
   RESULT.json.**

## House rules

All cargo invocations go through the queue (the `cargo` on PATH IS the queue
shim). Do not invoke cargo by absolute path. H-3: float comparisons in tests
take a same-line `// H-3` opt-out. Do not edit `vendor/truck/**` or
`corpus/ttc/**`. Door runs are serial, never concurrent.
