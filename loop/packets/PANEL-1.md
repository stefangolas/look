# WORK PACKET PANEL-1 — the geometry health panel: classes A–J binned per row, plus the risk-site margin ranking

Status: **BLOCKED until GM-2B and CI-1 land** (Python only; reads their
outputs). Authored 2026-11-02. Spec: `loop/GEOMETRY_PANEL.md`.

```yaml
id: PANEL-1
class: measurement
crates: [truck123d]
needs: [GM-2B, CI-1]
links: [R1-leaf, R2-contact, R3-split, R4-classify, R6-assemble]
target_level: 2
write_allow:
  - loop/geomap/panel.py
  - loop/geomap/panel_selftest/**
  - loop/geomap/*/panel.json
  - loop/geomap/PANEL_SUMMARY.json
budget: {turns: 60, ctx_tokens: 220000}
```

House rules:
- Python only; no Rust, no kernel build.
- Read only GM-2's dumps (`schema gm4/2`, untracked cache), CI-1's
  `loop/geomap/intent/*.json`, and `loop/POSSIBILITY_ATLAS.md` §10e for the
  bins.
- RESULT.json at the worktree root, **not committed**. Commit your work.

## What `panel.py` does

`python loop/geomap/panel.py <row|--all> [--diff BASE_PANEL]` writes
`loop/geomap/<row>/panel.json` (schema `panel/1`, a few KB, deterministic).

For each class:
- the histogram in the atlas's log2-tau bins, with AMBIG [tau/2, 2·tau] and
  OUT;
- the worst 20 entities, with their identity columns.

| class | input fields | quantity binned |
|---|---|---|
| A | per shared edge: δ_F, δ_G, δ_FG, proxy sagitta | max(δ)/tau |
| B | per seed: θ (SSI tangent vs edge), sin φ = \|n_A × n_B\|; per overlapping pair: min distance, crosses | 1/sin θ, sin φ, min distance/tau; T-bins from GM-2 |
| C | turning points (distance to edge), dangling DCEL vertices, loops with no seed, ends within k·tau of a vertex | the event's distance d/tau |
| D | σ_max/σ_min, min \|S_u × S_v\|, seam distance | distortion; induced tau_uv |
| E | CI-1 findings (E1–E5) | deviation/tau; flags |
| F | point-membership disagreements with the reference; per-face Hausdorff | area share; Hausdorff/tau |
| G | identity-audit counts | count (any non-zero is an alert) |
| H | parity holonomy over a cycle basis, minimal inconsistent cycle, oracle agreement | inconsistent cycles; disagreeing area |
| I | mirror residual per face | broken orbits (the pair in different bins) |
| J | min edge, min face width, min fragment inradius, min separation | value/tau |

**Risk sites.** For every boundary event and turning point, gather within
k·tau (k = 5):
- δ, the max A value of the edge;
- κ = 1/sin θ, from B;
- d, from C: the distance to the nearest topological event (a turning point,
  a vertex, another boundary event).

Compute the margin m = d − κ·δ and rank by m (ascending). Also attach any CI-1
E-finding within 50 model units. For rows whose kernel stops before R2, rank
by A·D·E·J only and mark the row "pre-contact".

**Diff mode** (for verify V11): compare against a previous panel. Report:
- a new OUT entry;
- per-class bin shifts with total-variation distance > 0.1;
- new or removed risk sites with m < tau;
- any non-zero G.

## Known-answer controls (`--selftest`, must pass before the real data)

- a hand-made row with one edge δ = 3·tau, a grazing seed (θ = 3°), and a
  turning point at d = 0.5·tau on that edge must rank first, with m < 0;
- the same row with θ = 80° must rank below m > tau;
- a symmetric pair whose two faces land in different A bins must count as
  one broken orbit.

## Formal model

- **The failure model.** A discrete decision fails when its margin
  m = d − κ·δ < tau. Each factor alone is common: 356 mono edges have δ > tau
  and 355 are harmless. The conjunction predicts.
- **Hypotheses, bound to measurements:**
  - H1 (measured at L1) on f1/monocoque the top-ranked risk site is cavity
    edge 182–183 (faces 140/153, the slit ends), with m < tau;
  - H2 (measured at L1) no other mono site has m < tau, i.e. the ranking
    separates the one failing site from the 355 harmless over-tau edges;
  - H3 (measured at L1) on every row that refuses at R3 or later, its
    refusal site is among its top 3 risk sites.

## Observables

- **L0:** the selftests.
- **L1:** each row's panel.json; PANEL_SUMMARY.json (per row: the counts
  per class, the top 5 risk sites, the pre-contact flag); the H1–H3 table.
- **L2:** wall time per row.

## Pre-registered outcome table

| Observation | Meaning | Next |
|---|---|---|
| H1 and H2 hold | the margin model predicts the mono failure | wire `panel.py --diff` into verify as V11 (orchestrator); risk sites with m < tau become the edge-curve design's test list |
| H1 holds, H2 fails (other sites with m < tau that do not fail) | the model over-predicts | report them; they are candidates for latent failures, or κ/d are estimated too crudely |
| H1 fails | the margin model does not explain the mono site | report the site's δ, κ, d; GM-2's T-bin says which factor is missing |
| H3 fails for a row | that row's refusal is not a boundary-margin failure | report; candidate interior or contact-certification class |
| all hypotheses hold, conclusion fails (the top site is the slit site but fixing its δ does not remove the slits, measured later) | the margin model is not causal | report at that later packet |
| a value outside every enumerated class | the map is incomplete | STOP; report |

## Done-when

Selftests pass; L1 recorded for every row with a GM-2 dump; panels
deterministic; RESULT.json with H1–H3 and the outcome row; work committed.
