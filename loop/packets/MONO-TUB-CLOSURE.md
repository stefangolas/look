# MONO-TUB-CLOSURE — floor-chord closure of the monocoque tub sections (D5)

**Class:** mechanical (authoring + fixture + recorded re-run)
**Crates:** truck123d (tests only; no src under vendor/ or truck123d/src)
**write_allow:**
- corpus/ttc/trees/f1/src/lib/mono_tub.py
- loop/fixtures/realize/leaf/leaf/Loft_001f4e0d8657375f.json
- loop/fixtures/realize/leaf/leaf/Loft_mono_tub_closed.json
- truck123d/tests/fixtures/mono_skin.json
- truck123d/tests/fixtures/mono_skin_closed.json
- truck123d/tests/mono_tub_closure.rs
**links:** [R1-leaf]
**target_level:** 4
**needs:** [] (RZ-00 landed; RZ-22a landed — the checker exists)

## Claim (in gap units)

The mono row's leaf stage currently cannot pass for the tub because the
authored loft is an open sheet: 42 planar section arcs with `closed: false`,
endpoint gaps 33.5–57.9 mm along the floor centerline (RZ-00's diagnosis;
fixture `Loft_001f4e0d8657375f.json`). This packet closes each section ring
with the straight floor chord (owner decision D5, 2026-10-15: the tub is a
CLOSED SOLID with a ruled flat floor), re-dumps the leaf fixture, and moves
the mono row's first-unpassed-stage residual from `R1-leaf: Loft (RZ-22d)`
to a leaf that PASSES closedness — advancing the row's frontier to
`R2-contact` once RZ-30 lands.

## Causal chain

- L1: mono_tub.py's 42 sections each gain a closing chord segment (arc
  endpoint → arc endpoint, straight line across the floor); the loft sections
  become closed rings. Observable: every section's `closed` flag is true and
  the ring's endpoint set is pairwise-joined.
- L2: the row re-dumped via `LOOK_FIXTURE_DUMP` produces a new leaf SolidSpec
  (`Loft_mono_tub_closed.json`) whose sections are closed rings.
  Observable: the fixture's 42 sections all `closed: true`; old fixture kept
  for provenance (the open sheet is a recorded finding, not garbage).
- L3: `check_leaf` (RZ-22a's checker) on the closed loft passes closedness,
  orientation incidence, Euler characteristic, and the signed-volume bracket.
  Observable: the generated test asserts `check_leaf` green on the closed
  fixture and REFUSAL-typed on the old open fixture (both directions pinned).
- L4: the skeleton's mono-skin real-row test, re-pointed at the closed
  fixture, advances past leaf construction (its residual leaves `R1-leaf`).
  Observable: the test's refusal stage/residual moves to `R2-contact`.

## Pre-registered outcome table

| Link breaks | Meaning | Next move |
|---|---|---|
| L1: sections don't close cleanly (chord degenerate, endpoints coincide) | the gaps vary 33.5–57.9 mm; a section may be authored with coincident endpoints already | per-section record; the degenerate ones are authoring findings, handled section-wise |
| L2: the dump carries extra structure (the cavity tool's scars) | the scars are real authored geometry, not artifacts | dump stands; scarred sections are named in the RESULT; do not silently delete |
| L3: check_leaf fails on the CLOSED loft | the closure is insufficient — some other open boundary exists (e.g. section-to-section correspondence gaps) | STOP; the loft leaf's authored-edge model needs RZ-22d input; file under the RZ-22d fixture work, do not amend around |
| L4: the row still refuses at R1-leaf on the closed fixture | another leaf of the row is open (skin has other lofts?) | the RESULT enumerates ALL open-section lofts in the row, not just the tub |

## Real-data run

L2–L4 ARE the real-data run: the fixture is dumped from the row, the checker
runs on it, the skeleton test replays it. No batched later census.

## Notes for the worker

Write RESULT.json AT THE WORKTREE ROOT (loop/slots/<N>/wt/RESULT.json); the
supervisor archives it per the transactional flow.

## Done-when

- mono_tub.py sections closed by floor chords; the row script still imports
  and builds its tree (the authoring change is load-bearing, not cosmetic)
- both fixtures banked (open = provenance, closed = acceptance)
- `mono_tub_closure.rs`: check_leaf green on closed, typed refusal on open
- the skeleton test's residual re-pinned to the new frontier (R2-contact)
  with the amendment recorded
- RESULT.json at `loop/slots/<N>/wt/RESULT.json` per the transactional flow
