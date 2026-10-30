G-2B (exact-intersection marcher) - 2026-10-30, attempt 1, merge 39c55e3c. Outcome row 2 (partial).

```
C-90  ⊢ on the real cut, marching the exact intersection (Newton on both
      NURBS surfaces + a plane constraint, adaptive step) from all 1021
      dangling arc ends stops LeftDomain 427, MetArc 379, PartnerDomain 215,
      and Singular/StepFloor/MaxSteps/OffIntersection 0; max Newton
      residual 8.79e-11 model units
       Proven  M[loop/results/G-2B.json L2_march_outcomes_real_cut; cargo test -p truck123d --test g2_mono_cut_graded_cover; c5666440]
C-91  ⊢ after marching and re-chaining, dangling ends fall 1021 -> 179
      (interior 827 -> 63, own-trim-far 194 -> 116); crossed faces split
      2 -> 67; the cover is regular=12082 excluded=91 tier=Incomplete,
      grades certified=3832 snapped=0 float_decided=8250; R3 refuses on the
      91; determinism 2x
       Proven  M[loop/results/G-2B.json L4_cover_census_and_grades; cargo test -p truck123d --test g2_mono_cut_graded_cover; c5666440]
H-90  ? the remaining 179 dangling ends are cross-pair continuations: the
      true curve leaves partner face B and continues against B's neighbour
      B' on the same face A, where no arc exists; marching across B's edge
      onto B' closes them
       Inconclusive(no cross-pair march run); falsifier: a march that
       continues across the partner's trim edge onto the adjacent face
```
