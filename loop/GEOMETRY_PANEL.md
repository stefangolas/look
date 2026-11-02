# Geometry health panel: the measurements collected for every row at every landing

Status: spec, 2026-11-02. Packets: GM-2 (kernel-side raw fields), CI-1 (class E, Python over the build scripts under OCC), PANEL-1 (panel.py + risk sites; then the orchestrator wires V11). It is produced by a Python script
(`loop/geomap/panel.py`) over GM-2's layered dump, and run by verify's V11 for
packets touching the boolean pipeline. The compact panel (histograms + the
worst-k lists, KB per row) is kept in git; full dumps live in an untracked
cache. Every quantity is binned in atlas log2-τ bins with AMBIG and OUT
(`loop/POSSIBILITY_ATLAS.md` §10e).

Derived from the failure census: almost every documented geometric failure
sits at face boundaries (edges, seams, chart sides). The mono R3/R4 failure is
a CONJUNCTION of A + B + C at one construction feature: the cockpit
opening's rear end, cavity edge 182–183.

| class | per-entity quantities | catches (history) |
|---|---|---|
| A edge representation | per shared edge: stored-edge vs each face's boundary image (sagitta); surface-to-surface gap along the edge | 356 over-τ cap edges; the 0.335 sagitta (G-8, GM-3) |
| B contact transversality | per seed: angle(SSI tangent, edge), \|n_A×n_B\|, T-bin (GM-2); per overlapping face pair: min distance, crosses or not | grazing touches; near-coincident faces; GM-4 M2-lite's 34 pairs; probably engine_cover R2 |
| C intersection-curve events | turning points; closed loops with no boundary seed; DCEL vertices with degree ≠ 2; arc ends within k·τ of a vertex | slits; missed loops |
| D chart health | min \|S_u×S_v\| per face; seam proximity; model/uv length ratio | sphere poles; collapsed row #54588; seam lifting |
| E construction intent (build trees, no kernel) | collinear defining points inside interpolating splines, with the realized deviation; sliver sections; station spacing vs section change rate; cutter–surface clearances near tangency | the root of the mono slit site, before any boolean runs |
| F reference agreement | fragment-area share where leaves disagree with the OCC reference; per-face Hausdorff to the OCC tessellation | R1 construction error (GM-4 M3 bin C: 24 fragments, 0.57%) |
| G identity/incidence invariants (must be 0) | identity drops, fallback hits, collisions, relabels, slit drops, rebuild fallbacks | regressions of the G-3B/G-3C/G-3C2 class |
| H classification | parity-witness status; labels vs the PIP oracle; unlabelled area | silent misclassification (M3 bin B) |
| I symmetry | broken mirror orbits | numerical asymmetry |
| J scale | min edge length, face width, thin fragments, all in τ | features near tolerance |

**Risk sites (the conjunction alarm).** Locations where A (an edge over τ),
B (T-GRAZE or T-DEG) and C (a turning point or dangling end) occur within
k·τ of each other. They are computable before the boolean fails, including
on rows stuck at R2.

**Alerts (informational first):**
- a new OUT entry;
- a bin shift past a threshold;
- a new risk site;
- any non-zero G.

A packet that claims a geometric outcome is gated on the panel diff.
