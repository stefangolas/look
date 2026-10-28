TT-6B (TT-6.1: multi-pair covers + RegularLeaf lift) - 2026-10-27, attempt 1, merge 0e4949e0.

```
C-90  ⊢ the recorded tree's certified pair set carries a merged global
      IntersectionCover with 2 regular leaves lifted from certified DCEL
      faces (trim loops tracing to accepted half-edges); the merged
      five-stage verdict accepts (the meet + cross-pair invariants);
      the ladder resolves at 8192 (rho_f 1.913e-12, no near-tangency or
      undecomposed residue)
       Proven  M[loop/results/TT-6B.json; the ladder+merge+checker run; 20a240ed]
C-91  ⊢ R3 on the real pair refuses with the itemized residual:
      trace-crossed=0 singular=0 coincident=0 disconnected=0
      carrier-refused=968 (cover tier incomplete) - the residual is the
      thin band's TypedU population at measure ~1.9e-12
       Proven  M[loop/results/TT-6B.json r3_verdict; bit-identical 2x; 20a240ed]
H-90  ? R3's carrier-refused cells are consumable under the A3.3 excised
      accounting (explicit-unresolved regions) rather than refusing the
      cover - the measure-vs-count question
       Inconclusive(nary_split's excised semantics unimplemented);
       falsifier: the excised-semantics packet - if Fragments emerge with
       explicit-unresolved regions, Proven; if the fragments are wrong,
       the budget escalation route instead
H-91  ? the 968-cell count collapses under higher budgets (4096->8192
      halved nothing at the top of the ladder - the band is budget-stable
      so far)
       Inconclusive(ladder maxed at 8192); falsifier: the 65536 leg
```
