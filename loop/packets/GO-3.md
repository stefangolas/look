# WORK PACKET GO-3 — the contraction-form survey across the Krawczyk sites (TQ15 applied)

Status: **READY** (authored 2026-10-23; GO-3 gates TT-5). Base: current
integration/kernel-bg.

```yaml
id: GO-3
class: survey
crates: []
write_allow: []
links: [R2-contact]
target_level: 1
```

## Question (gates table, verbatim)

"Contraction-form survey across all 11 Krawczyk sites (matrix, not
Hadamard) before any site's output feeds a new certificate." TQ15 is
externally resolved (parsimony §13): the matrix contraction form is the
sound acceptance; this survey verifies every site complies or is
classified.

## Task

The candidate sites are the parsimony spec §4.2 table (24 functions, 15
files; the 11 operator sites). For EACH operator site, survey and record
in SURVEY.json (one row per site):

- file:line + symbol;
- the contraction form actually computed (matrix norm
  ‖I − Y·J(X)‖ / Hadamard bound / other / none — one-shot vs
  bisection-stack);
- the arithmetic (inari / CertifiedInterval / atlas RN+ulp);
- whether the site's output feeds a PRODUCTION certificate today
  (consumers: the boolean carriers' verify_root/upgrade_cell, the
  census; oracle-only sites are recorded as such);
- disposition: `compliant` (matrix form, sound) / `needs-matrix-form`
  (Hadamard or weaker where the output feeds production — a fix site) /
  `oracle-only` (no production consumer; recorded, not gated) /
  `client` (builds systems, calls an operator — inherits the operator's
  form).

Deliverable: SURVEY.json at the worktree root + a summary in RESULT.
NO source files change (write_allow empty; no Rust).

## Outcome table

| Observation | Meaning | Next move |
|---|---|---|
| All production-feeding sites compliant | GO-3 clears on evidence | TT-5 gates open |
| A production-feeding site uses Hadamard/weaker | under-certification risk at a certificate source | the site is fixed under its E-class (small fix packet) BEFORE TT-5 |
| A site cannot be classified from source | ambiguous anchor | record; the orchestrator re-anchors |

## Done-when

- SURVEY.json with one row per §4.2 operator site (all 11), each with
  file:line evidence and a disposition; every confidence:low row marked.
- No source file modified; RESULT.json at the worktree root.
