# WORK PACKET CT-403D-TUBE-K3-UPGRADE — the k=1 → k=3 exponent change (parameter change once k=1 is proven)

Build-spec Wave 4, tube tranche, LAST: flip the enclosure order
constant from k=1 to k=3 across the landed tube chain (CT-403a/b/c)
and re-run the full fixture set. This is deliberately a PARAMETER
change, not new mathematics: the k=3 machinery's validity rests on the
k=1 chain's structure. The exponent claim of the program lives or dies
here — the measured tube radii at k=3 must shrink as O(h^4) vs the
k=1 O(h^2) on the curved fixtures.

```yaml
id:          CT-403D-TUBE-K3-UPGRADE
contract:    [CT-403D-TUBE-K3-UPGRADE]
class:       design
crates:      [truck123d]
depends_on:  [CT-000-ATLAS-CONTRACT-SHIM]
needs:       [CT-403A-DERIVATIVE-ENCLOSURES, CT-403B-APPROXIMANT-REMAINDER, CT-403C-TUBE-FLUX-BOUND]
write_allow:
  - truck123d/src/atlas/trace_approx.rs
  - truck123d/tests/atlas_trace_approx.rs
  - truck123d/src/atlas/trace_tube.rs
  - truck123d/tests/atlas_trace_tube.rs
read_allow:
  - docs/CONTACT_ATLAS_SPEC.md
  - docs/THEORY_GAPS_ADMISSION_CONTACT.md
tests_required: [truck123d/tests/atlas_trace_approx.rs, truck123d/tests/atlas_trace_tube.rs]
anchors:
  - {id: A1, min: 1, cmd: "grep -cE '\\bmod atlas\\b' truck123d/src/lib.rs"}
  - {id: A2, min: 2, cmd: "grep -cE 'TubeRadius|radius' truck123d/src/atlas/trace_approx.rs"}
budget:      {turns: 40, ctx_tokens: 120000}
```

needs are REAL dependencies here: 403d is a parameter change on the
landed k=1 chain, so it cannot dispatch before a/b/c land. Anchor A2
presumes the landed 403b. Re-measure at dispatch.

## Pre-made judgements

1. The constant flip is the ONLY semantic change; any code that had to
   change shape to accommodate k=3 is a SPEC_GAP (the k=1 chain's
   const-generic design was the contract — a shape change means the
   chain was secretly k-hardcoded).
2. Convergence is asserted, not assumed: the curved fixtures measure
   radius at h and h/2; the k=3 ratio must be >= 8x tighter (O(h^4));
   k=1's ratio must have been ~4x (O(h^2)). A failing ratio is a
   SPEC_GAP naming which enclosure is loose — not a tolerance tweak.
3. The budget fixtures from CT-403c must PASS at k=3 where they passed
   at k=1 (tighter tubes cannot exceed budgets that thinner tubes
   met).

## Done-when

1. `cargo test -p truck123d --test atlas_trace_approx --test
   atlas_trace_tube --locked` green with k=3: all k=1 fixtures green,
   the convergence ratios measured and recorded, the exact-case
   remainder still [0,0].
2. fmt clean; clippy clean on the diff. `RESULT.json` AT THE WORKTREE
   ROOT with the measured convergence table (h, h/2 per fixture, both
   k values) — this is the exponent-change evidence.
