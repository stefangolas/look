//! LP-ADM-2D-CUT-GRAPH-REGIONS required suite — surface cut graph and
//! flood-fill connected regions (addendum stages D+E).
//!
//! `arrangement.rs` is a Wave-4 atlas leaf that the frozen CT-000 spine
//! (`truck123d/src/atlas/mod.rs`) does not declare, and the packet's
//! `write_allow` covers only the module and this suite, so no module
//! registration edit is made (the CT-404 / LP-ADM-1A / 2A / 2B / 2C precedent).
//! The suite compiles `contract.rs`, `margin.rs`, and `arrangement.rs` directly
//! with `#[path]` and re-exports them under an `atlas` module so the module's
//! `crate::atlas::...` paths resolve exactly as they will once a later
//! integration packet registers it.
//!
//! The stage-D input is a synthetic boundary complex: whole patches with cyclic
//! certified seam-arc boundaries plus the certified `Gamma` chords the stitched
//! intersection graph (LP-ADM-2C) embeds. The suite consumes the LANDED 2C
//! stitcher (`stitch` over the LANDED 2B `run_candidate_ssi` fragments) for the
//! embedding test; it never self-produces the certified fragment geometry.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `sphere_cut_by_one_transversal_loop_floods_into_two_regions` — one
//!     transversal loop cuts the boundary complex into exactly two regions,
//!     and the decomposition matches the brute-force per-cell classification
//!     (the TPC-1/TPC-2 shape).
//! (b) `two_disjoint_loops_flood_into_four_regions` — two disjoint loops give
//!     four regions.
//! (c) `ambiguous_cut_refuses_typed_and_falls_back` — a crossing local cut
//!     refuses typed and the cellwise fallback is reachable.
//! (d) `cut_regions_are_deterministic_across_repeated_runs` — the
//!     decomposition is deterministic across repeated runs.

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/margin.rs"]
pub mod atlas_margin;

#[path = "../src/atlas/arrangement.rs"]
pub mod atlas_arrangement;

mod atlas {
    pub use crate::atlas_arrangement as arrangement;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_margin as margin;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the arrangement, contract, and margin leaves pull in.
    /// The names mirror the frozen spec §26 slugs.
    pub mod refusal {
        #[allow(clippy::enum_variant_names)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
            UnsupportedPatchRepresentation,
            SeparationCertificateUnavailable,
            TraceTopologyBudgetExceeded,
            TraceChartUncertified,
            TraceAdjacencyUncertified,
            TraceRegularityInsufficient,
            ArrangementUncertified,
            ResolvedFluxUncertified,
            RefinementBudgetExceeded,
            DepthLimitExceeded,
        }
    }
}

use atlas::arrangement::{
    ArrEdge, CutComplex, CutPatch, CutRefusal, Enclosure, FragmentEndpoint, PairFragment,
    PatchAdjacency, Point2, StitchFragment, cut_region_decomposition, cut_regions,
    embed_intersection_graph, stitch,
};

// ---------------------------------------------------------------------------
// Fixture helpers.
// ---------------------------------------------------------------------------

/// A certified endpoint enclosure of half-width `half` about `point`.
fn enclosure(point: Point2, half: f64) -> Enclosure {
    [
        [point[0] - half, point[0] + half],
        [point[1] - half, point[1] + half],
    ]
}

/// One certified arrangement edge (the 2B fragment vocabulary).
fn edge(from: usize, to: usize, trace: u64, segment: usize) -> ArrEdge {
    ArrEdge {
        from,
        to,
        trace,
        segment,
    }
}

/// A certified single-segment 2B fragment `a -> b`.
fn segment_fragment(a: Point2, b: Point2) -> PairFragment {
    PairFragment {
        crossings: Vec::new(),
        edges: vec![edge(0, 1, 0, 0)],
        vertices: vec![a, b],
        fingerprint: 0,
    }
}

/// A latitude sphere with `m` band patches around the equator plus two caps.
///
/// Each band patch is a hexagon whose certified `Gamma` chord is the latitude
/// segment connecting the split right seam to the split left seam; the two
/// caps are whole. Flood-filling `dA \ Gamma` yields the north and south
/// regions (`R = 2`) with `2m + 2` whole patches, so `R/C ~ 1/m`.
fn latitude_sphere(m: usize) -> CutComplex {
    let mut patches = Vec::with_capacity(2 * m + 2);
    for index in 0..m {
        let previous = (index + m - 1) % m;
        let boundary = vec![
            1 + index as u64,
            1_000_000 + (2 * index) as u64,
            1_000_000 + (2 * index + 1) as u64,
            2_000_000 + index as u64,
            1_000_000 + (2 * previous + 1) as u64,
            1_000_000 + (2 * previous) as u64,
        ];
        patches.push(CutPatch {
            boundary,
            chords: vec![(2, 5)],
        });
    }
    let top: Vec<u64> = (0..m).map(|index| 1 + index as u64).collect();
    patches.push(CutPatch::whole(top));
    let bottom: Vec<u64> = (0..m).map(|index| 2_000_000 + index as u64).collect();
    patches.push(CutPatch::whole(bottom));
    CutComplex { patches }
}

// ---------------------------------------------------------------------------
// (a) One transversal loop floods into exactly two regions.
// ---------------------------------------------------------------------------

#[test]
fn sphere_cut_by_one_transversal_loop_floods_into_two_regions() {
    let m = 4usize;
    let complex = latitude_sphere(m);
    let regions = cut_regions(&complex).expect("the latitude loop cuts cleanly");

    assert_eq!(
        regions.region_count(),
        2,
        "one separating loop gives exactly two regions"
    );
    assert_eq!(regions.cut_edges, m, "one chord per band patch");
    assert_eq!(regions.patches, m + 2, "m band patches plus two caps");
    assert_eq!(regions.cells, 2 * m + 2, "each band patch splits into two");

    // The decomposition matches the brute-force per-cell classification: the
    // north cells (band subdomain 0 plus the top cap) and the south cells (band
    // subdomain 1 plus the bottom cap) are each connected and monochromatic.
    let north: Vec<(usize, usize)> = (0..m).map(|i| (i, 0)).chain([(m, 0)]).collect();
    let south: Vec<(usize, usize)> = (0..m).map(|i| (i, 1)).chain([(m + 1, 0)]).collect();
    let mut expected = vec![north, south];
    expected.sort_by(|left, right| left[0].cmp(&right[0]));
    let actual: Vec<Vec<(usize, usize)>> = regions
        .regions
        .iter()
        .map(|region| region.cells.clone())
        .collect();
    assert_eq!(
        actual, expected,
        "regions match the per-cell classification"
    );

    // TPC-1: every region is monochromatic under the per-cell class (the band's
    // local subdomain, and the cap's side).
    assert!(regions.is_monochromatic(|patch, cell| {
        if patch < m {
            cell as u64
        } else if patch == m {
            0
        } else {
            1
        }
    }));
}

// ---------------------------------------------------------------------------
// (b) Two disjoint loops flood into four regions.
// ---------------------------------------------------------------------------

#[test]
fn two_disjoint_loops_flood_into_four_regions() {
    let mut patches = latitude_sphere(4).patches;
    for patch in latitude_sphere(4).patches {
        let boundary = patch
            .boundary
            .iter()
            .map(|seam| seam + 10_000_000)
            .collect();
        patches.push(CutPatch {
            boundary,
            chords: patch.chords,
        });
    }
    let complex = CutComplex { patches };
    let regions = cut_regions(&complex).expect("two disjoint loops cut cleanly");
    assert_eq!(
        regions.region_count(),
        4,
        "two disjoint loops give four regions"
    );
}

// ---------------------------------------------------------------------------
// (c) An ambiguous cut refuses typed and the hybrid fallback is reachable.
// ---------------------------------------------------------------------------

#[test]
fn ambiguous_cut_refuses_typed_and_falls_back() {
    // Two crossing chords in the first patch: the local cut is not a certified
    // non-crossing subdivision.
    let complex = CutComplex {
        patches: vec![
            CutPatch {
                boundary: vec![10, 11, 12, 13],
                chords: vec![(0, 2), (1, 3)],
            },
            CutPatch::whole(vec![10, 11, 12, 13]),
        ],
    };
    assert_eq!(cut_regions(&complex), Err(CutRefusal::AmbiguousCut));
    assert_eq!(CutRefusal::AmbiguousCut.code(), "ambiguous_cut");
    assert!(
        CutRefusal::AmbiguousCut.falls_back_to_cellwise(),
        "an ambiguous region hands back to the cellwise funnel (section 25)"
    );
    assert!(!CutRefusal::MalformedComplex.falls_back_to_cellwise());

    // A seam arc shared by only one patch is malformed, not ambiguous.
    let malformed = CutComplex {
        patches: vec![CutPatch::whole(vec![1, 2, 3])],
    };
    assert_eq!(cut_regions(&malformed), Err(CutRefusal::MalformedComplex));
}

// ---------------------------------------------------------------------------
// (d) Determinism across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn cut_regions_are_deterministic_across_repeated_runs() {
    let complex = latitude_sphere(8);
    let first = cut_regions(&complex).expect("first fill");
    let second = cut_regions(&complex).expect("second fill");
    assert_eq!(first, second, "identical input must give an identical fill");
    assert_eq!(first.fingerprint(), second.fingerprint());

    let pair_first = cut_region_decomposition(&complex, &complex).expect("first pair");
    let pair_second = cut_region_decomposition(&complex, &complex).expect("second pair");
    assert_eq!(pair_first, pair_second);
    assert_eq!(pair_first.r, 2);
    assert_eq!(pair_first.s, 2);
    assert_eq!(pair_first.r_plus_s, 4);
    assert_eq!(pair_first.cellwise_cells, 2 * (8 + 2));
}

// ---------------------------------------------------------------------------
// Stage-C consumption: the stitched `G_Gamma` embeds into the patch complex.
// ---------------------------------------------------------------------------

#[test]
fn embed_intersection_graph_consumes_the_stitched_gamma() {
    // A tetrahedron adjacency: every seam is shared by exactly two faces, and
    // two seams of one face are co-adjacent only on that face.
    let adjacency = PatchAdjacency {
        patches: vec![vec![1, 2, 3], vec![1, 4, 5], vec![2, 4, 6], vec![3, 5, 6]],
    };

    // One stitched fragment whose certified seam incidence lands on seams 2 and
    // 3: the unique common patch is face 0, at boundary positions 1 and 2.
    let fragments = vec![StitchFragment {
        fragment: segment_fragment([0.0, 0.0], [1.0, 1.0]),
        start: FragmentEndpoint::on_seam(enclosure([0.0, 0.0], 1.0e-9), 2),
        end: FragmentEndpoint::on_seam(enclosure([1.0, 1.0], 1.0e-9), 3),
    }];
    let graph = stitch(&fragments).expect("the single fragment stitches");
    let complex = embed_intersection_graph(&adjacency, &graph).expect("unique co-adjacency");
    assert_eq!(complex.patches[0].chords, vec![(1, 2)]);
    assert!(complex.patches[1].chords.is_empty());

    // A fragment whose seams share no patch refuses typed.
    let fragments = vec![StitchFragment {
        fragment: segment_fragment([0.0, 0.0], [1.0, 1.0]),
        start: FragmentEndpoint::on_seam(enclosure([0.0, 0.0], 1.0e-9), 1),
        end: FragmentEndpoint::on_seam(enclosure([1.0, 1.0], 1.0e-9), 6),
    }];
    let graph = stitch(&fragments).expect("the single fragment stitches");
    assert_eq!(
        embed_intersection_graph(&adjacency, &graph),
        Err(CutRefusal::AmbiguousCut)
    );

    // An uncertified endpoint refuses typed.
    let fragments = vec![StitchFragment {
        fragment: segment_fragment([0.0, 0.0], [1.0, 1.0]),
        start: FragmentEndpoint::bare(enclosure([0.0, 0.0], 1.0e-9)),
        end: FragmentEndpoint::on_seam(enclosure([1.0, 1.0], 1.0e-9), 3),
    }];
    let graph = stitch(&fragments).expect("the single fragment stitches");
    assert_eq!(
        embed_intersection_graph(&adjacency, &graph),
        Err(CutRefusal::AmbiguousCut)
    );
}

// ---------------------------------------------------------------------------
// Empty complex and corpus-scale fill-cost measurement.
// ---------------------------------------------------------------------------

#[test]
fn empty_complex_floods_to_no_regions() {
    let complex = CutComplex {
        patches: Vec::new(),
    };
    let regions = cut_regions(&complex).expect("the empty complex is well formed");
    assert_eq!(regions.region_count(), 0);
    assert_eq!(regions.cells, 0);
    assert_eq!(regions.cut_edges, 0);
}

#[test]
fn corpus_scale_latitude_fill_cost_is_recorded() {
    // The synthetic corpus-scale sizing evidence: one separating loop cuts a
    // sphere of `m + 2` patches into two regions, so the membership cost is
    // `R = 2` against `m + 2` cellwise patches. The landed production rows do
    // not yet reach the cut graph (LP-ADM-2C's patch->chart projection gap), so
    // the measurement is the sizing evidence stage E consumes. The two sizes
    // match the target rows' total patch counts (LP-ADM-2B RESULT: monocoque
    // 2924+1092 = 4016, engine_cover 1620+1740 = 3360).
    for m in [3358usize, 4014] {
        let complex = latitude_sphere(m);
        let started = std::time::Instant::now();
        let regions = cut_regions(&complex).expect("the latitude sphere cuts cleanly");
        let micros = started.elapsed().as_micros() as u64;
        assert_eq!(regions.region_count(), 2);
        assert_eq!(regions.cut_edges, m);
        assert_eq!(regions.cells, 2 * m + 2);
        assert_eq!(regions.patches, m + 2);
        eprintln!(
            "LP-ADM-2D latitude fill: {m} cut edges -> R={} regions, fill cost {} cells vs {} cellwise patches (R/C={:.5}) in {micros} us",
            regions.region_count(),
            regions.cells,
            regions.patches,
            2.0 / (m + 2) as f64,
        );
    }
}
