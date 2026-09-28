# WORK PACKET LP-ORIGIN-EMIT-1 — emission-only restriction-origin line on the corpus cover path

Status: **READY** (authored 2026-09-27 at HEAD 26ac5eb3). Class: diagnosis
instrument, EMISSION ONLY. Deliberately excludes the from_parent bit wiring:
that changes what the program computes (turns on incremental de Casteljau)
and would make the census measure a different pipeline than the one being
diagnosed. The parent-bit wiring is booked as its own runtime packet AFTER
the census (owner sequencing 2026-09-27).

## Background (substrate, this session's forensics)

- The origin counters exist and increment: `Phase0`-adjacent
  `restriction_from_parent` / `restriction_from_root` (bd_bridge.rs:12022/
  12025, defaults 12067/12068, increments at 16915/16917 inside
  `ranges_separate_ranged_origin`).
- The production cover path reaches them only through
  `ranges_separate_ranged` (16892) whose sole body delegates with the
  hardcoded bit `false` (16893) — so every corpus call is counted
  `from_root` and the `from_parent` counter is structurally 0.
- The counters have NO LOOK_TRACE emission: the census stderr shows
  filter_diag/fanout_diag/region_diag lines but no origin line, so the
  LP-MONO-BUDGET-1-CENSUS artifact cannot answer the incremental-restriction
  question. This packet adds the emission line ONLY.

## Design (pre-made)

1. Emit one `origin_diag` LOOK_TRACE line per kept patch at the existing
   gate-diag emission seam (the `filter_diag` emission site,
   bd_bridge.rs:17222 / format helper at 12130 — same loop, adjacent line):

   ```
   origin_diag from_parent=<p> from_root=<r> from_root_rate=<rate:.6>
   ```

   reading the same GateDiagCensus accumulators the counters already fill.
   Emission armed only under LOOK_TRACE / the same test hook as the other
   gate-diag lines; an unarmed run is byte-identical (the landed
   diag-guard pattern).
2. No counter semantics change, no call-site change, no from_parent bit
   change: `ranges_separate_ranged` keeps delegating with `false`. The
   emitted `from_parent=0` is itself the finding (incremental de Casteljau
   is not in place) and the baseline the later parent-bit packet measures
   against.
3. Fixture in `tests/lp_origin_emit1.rs`: the armed emission renders the
   line with from_parent=0 and from_root equal to the driven call count;
   the unarmed path records nothing.

## Done-when

1. fmt green; `cargo check -p truck123d --locked --lib` green; qtest green.
2. The line lands at the cited seam; suite green; RESULT.json at the
   worktree root, committed before writing it (house rule).

```yaml
id:          LP-ORIGIN-EMIT-1
contract:    [LP-ORIGIN-EMIT-1]
class:       diagnosis
crates:      [truck123d]
needs:       []
depends_on:  [LP-GATE-DIAG-1]
write_allow:
  - truck123d/src/bd_bridge.rs
  - truck123d/tests/lp_origin_emit1.rs
  - probe_out/
  - loop/results/LP-ORIGIN-EMIT-1.json
read_allow:
  - loop/results/LP-MONO-BUDGET-1-CENSUS.json
tests_required: [truck123d/tests/lp_origin_emit1.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE 'fn ranges_separate_ranged_origin' truck123d/src/bd_bridge.rs"}
  - {id: A2, min: 3, cmd: "grep -cE 'restriction_from_parent' truck123d/src/bd_bridge.rs"}
  - {id: A3, min: 1, cmd: "grep -cE '\"filter_diag calls=' truck123d/src/bd_bridge.rs"}
  - {id: A4, min: 1, cmd: "grep -cE 'format_filter_diag' truck123d/src/bd_bridge.rs"}
budget:      {turns: 12, ctx_tokens: 60000}
```
