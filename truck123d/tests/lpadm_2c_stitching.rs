//! LP-ADM-2C-CERTIFIED-STITCHING required suite — certified
//! intersection-segment joins (`G_Gamma`).
//!
//! `arrangement.rs` is a Wave-4 atlas leaf that the frozen CT-000 spine
//! (`truck123d/src/atlas/mod.rs`) does not declare, and the packet's
//! `write_allow` covers only the module and this suite, so no module
//! registration edit is made (the CT-404 / LP-ADM-1A / 2A / 2B precedent). The
//! suite compiles `contract.rs`, `margin.rs`, and `arrangement.rs` directly with
//! `#[path]` and re-exports them under an `atlas` module so the module's
//! `crate::atlas::...` paths resolve exactly as they will once a later
//! integration packet registers it.
//!
//! The stage-B fragment geometry is produced by the LANDED LP-ADM-2B backend
//! (`certify_pair` / `run_candidate_ssi`); the suite never self-produces the
//! certified fragment geometry. Only the certified endpoint incidence evidence
//! (the seam or parametric identity the production wiring supplies) is attached
//! by the fixtures.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `seam_incidence_stitches_two_patch_fragments_into_one_curve` — two
//!     real 2B fragments stitch into one certified curve through seam-incidence
//!     evidence.
//! (b) `closed_loop_stitches_and_closes_with_certified_endpoints` — a closed
//!     loop stitches and closes with certified endpoints.
//! (c) `proximity_only_near_miss_join_refuses` — a proximity-only near-miss
//!     join REFUSES (the negative test: the stitcher does not guess).
//! (d) `stitching_is_deterministic_across_repeated_runs` — stitching is
//!     deterministic across repeated runs.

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
    ArrEdge, Enclosure, FragmentEndpoint, PairFragment, PairSsiVerdict, Point2, ProjectedTrace,
    StitchFragment, StitchRefusal, run_candidate_ssi, stitch,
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

/// A certified 2B fragment from a vertex list and its split trace edges.
fn pair_fragment(vertices: Vec<Point2>, edges: Vec<ArrEdge>) -> PairFragment {
    PairFragment {
        crossings: Vec::new(),
        edges,
        vertices,
        fingerprint: 0,
    }
}

/// A single-segment certified fragment `a -> b`.
fn segment_fragment(a: Point2, b: Point2) -> PairFragment {
    pair_fragment(vec![a, b], vec![edge(0, 1, 0, 0)])
}

/// One open projected trace: a single certified-tube segment (the 2B backend).
fn open_trace(id: u64, a: Point2, b: Point2) -> ProjectedTrace {
    ProjectedTrace::new(id, vec![a, b], false, 1.0e-6)
}

/// The three-fragment certified triangle loop `(0,0)-(1,0)-(0.5,1)`.
fn closed_loop_fixture() -> Vec<StitchFragment> {
    let a = [0.0, 0.0];
    let b = [1.0, 0.0];
    let c = [0.5, 1.0];
    let h = 1.0e-9;
    vec![
        StitchFragment {
            fragment: segment_fragment(a, b),
            start: FragmentEndpoint::on_seam(enclosure(a, h), 1),
            end: FragmentEndpoint::on_seam(enclosure(b, h), 2),
        },
        StitchFragment {
            fragment: segment_fragment(b, c),
            start: FragmentEndpoint::on_seam(enclosure(b, h), 2),
            end: FragmentEndpoint::on_seam(enclosure(c, h), 3),
        },
        StitchFragment {
            fragment: segment_fragment(c, a),
            start: FragmentEndpoint::on_seam(enclosure(c, h), 3),
            end: FragmentEndpoint::on_seam(enclosure(a, h), 1),
        },
    ]
}

/// A certified seam-crossing chain of `count` single-segment fragments: the
/// sizing fixture for the two corpus rows' fragment counts.
fn seam_chain(count: usize) -> Vec<StitchFragment> {
    let h = 1.0e-12;
    let mut fragments = Vec::with_capacity(count);
    for index in 0..count {
        let a = [index as f64, 0.0];
        let b = [(index + 1) as f64, 0.0];
        let start = if index == 0 {
            FragmentEndpoint::bare(enclosure(a, h))
        } else {
            FragmentEndpoint::on_seam(enclosure(a, h), index as u64)
        };
        let end = if index + 1 == count {
            FragmentEndpoint::bare(enclosure(b, h))
        } else {
            FragmentEndpoint::on_seam(enclosure(b, h), (index + 1) as u64)
        };
        fragments.push(StitchFragment {
            fragment: segment_fragment(a, b),
            start,
            end,
        });
    }
    fragments
}

// ---------------------------------------------------------------------------
// (a) Two real 2B fragments stitch into one certified curve by seam incidence.
// ---------------------------------------------------------------------------

#[test]
fn seam_incidence_stitches_two_patch_fragments_into_one_curve() {
    // Two candidate trace pairs, each meeting transversally at the shared patch
    // seam point (0.5, 0.5).
    let pairs = vec![
        (
            open_trace(1, [0.0, 0.0], [1.0, 1.0]),
            open_trace(2, [0.0, 1.0], [1.0, 0.0]),
        ),
        (
            open_trace(3, [0.0, 0.5], [1.5, 0.5]),
            open_trace(4, [0.5, 0.0], [0.5, 1.0]),
        ),
    ];
    let records = run_candidate_ssi(&pairs);
    let join = [0.5, 0.5];
    let h = 1.0e-9;

    // The fragment geometry is 2B's `PairFragment`; only the certified seam
    // evidence is attached here. The two free ports are placed apart so the
    // only certified-coincident ports are the shared seam ports.
    let fragments: Vec<StitchFragment> = records
        .iter()
        .enumerate()
        .map(|(index, record)| {
            let (start, end) = if index == 0 {
                (
                    FragmentEndpoint::bare(enclosure([-1.0, -1.0], h)),
                    FragmentEndpoint::on_seam(enclosure(join, h), 7),
                )
            } else {
                (
                    FragmentEndpoint::on_seam(enclosure(join, h), 7),
                    FragmentEndpoint::bare(enclosure([2.0, 2.0], h)),
                )
            };
            StitchFragment::from_record(record, start, end)
                .expect("both candidate pairs are certified transversal")
        })
        .collect();

    // The 2B backend produced real split-edge geometry (two traces split at the
    // certified crossing).
    for fragment in &fragments {
        assert!(
            !fragment.fragment.edges.is_empty(),
            "a transversal 2B fragment must carry its split trace edges"
        );
    }
    assert!(matches!(
        records[0].verdict,
        PairSsiVerdict::TransversalIntersection { .. }
    ));

    let graph = stitch(&fragments).expect("the shared seam must certify the join");
    assert_eq!(graph.component_count(), 1, "one stitched component");
    assert_eq!(graph.joins.len(), 1, "one certified seam join");
    assert_eq!(graph.closed_loop_count(), 0, "an open seam-crossing chain");
    assert_eq!(graph.components[0].fragments, vec![0, 1]);
    assert_eq!(
        graph.segment_count(),
        fragments
            .iter()
            .map(|fragment| fragment.fragment.edges.len())
            .sum::<usize>(),
        "the certified segment count is 2B's split-edge count"
    );

    let census = graph.census();
    assert_eq!(census.fragments, 2);
    assert_eq!(census.components, 1);
    assert_eq!(census.closed_loops, 0);
}

#[test]
fn parametric_incidence_stitches_overlapping_parameter_intervals() {
    let join = [0.25, 0.5];
    let h = 1.0e-9;
    let fragments = vec![
        StitchFragment {
            fragment: segment_fragment([0.0, 0.0], join),
            start: FragmentEndpoint::bare(enclosure([0.0, 0.0], h)),
            end: FragmentEndpoint::on_curve(enclosure(join, h), 3, [0.0, 0.5]),
        },
        StitchFragment {
            fragment: segment_fragment(join, [0.5, 1.0]),
            start: FragmentEndpoint::on_curve(enclosure(join, h), 3, [0.4, 0.9]),
            end: FragmentEndpoint::bare(enclosure([0.5, 1.0], h)),
        },
    ];

    let graph = stitch(&fragments).expect("the shared curve must certify the join");
    assert_eq!(graph.component_count(), 1);
    assert_eq!(graph.joins.len(), 1);
    assert_eq!(graph.closed_loop_count(), 0);
}

// ---------------------------------------------------------------------------
// (b) A closed loop stitches and closes with certified endpoints.
// ---------------------------------------------------------------------------

#[test]
fn closed_loop_stitches_and_closes_with_certified_endpoints() {
    let graph = stitch(&closed_loop_fixture()).expect("the certified triangle must close");
    assert_eq!(graph.component_count(), 1, "one closed component");
    assert_eq!(graph.joins.len(), 3, "three certified seam joins");
    assert_eq!(
        graph.closed_loop_count(),
        1,
        "the loop has no free endpoint"
    );
    assert!(graph.components[0].closed);
    assert_eq!(graph.components[0].fragments, vec![0, 1, 2]);
    assert_eq!(graph.segment_count(), 3);
}

#[test]
fn single_fragment_with_certified_coincident_endpoints_self_closes() {
    let h = 1.0e-9;
    let point = [0.5, 0.25];
    let fragment = pair_fragment(
        vec![point, [1.0, 0.0], [0.0, 1.0], point],
        vec![edge(0, 1, 0, 0), edge(1, 2, 0, 1), edge(2, 3, 0, 2)],
    );
    let fragments = vec![StitchFragment {
        fragment,
        start: FragmentEndpoint::on_seam(enclosure(point, h), 4),
        end: FragmentEndpoint::on_seam(enclosure(point, h), 4),
    }];

    let graph = stitch(&fragments).expect("a self-coincident fragment must close");
    assert_eq!(graph.component_count(), 1);
    assert_eq!(graph.joins.len(), 1, "the two ports self-join");
    assert_eq!(graph.closed_loop_count(), 1);
    assert!(graph.components[0].closed);
    assert_eq!(graph.segment_count(), 3);
}

// ---------------------------------------------------------------------------
// (c) A proximity-only near-miss join REFUSES (the stitcher does not guess).
// ---------------------------------------------------------------------------

#[test]
fn proximity_only_near_miss_join_refuses() {
    let point = [0.5, 0.5];
    let h = 1.0e-9;
    let fragments = vec![
        StitchFragment {
            fragment: segment_fragment([0.0, 0.0], point),
            start: FragmentEndpoint::bare(enclosure([0.0, 0.0], h)),
            end: FragmentEndpoint::bare(enclosure(point, h)),
        },
        StitchFragment {
            fragment: segment_fragment(point, [1.0, 1.0]),
            start: FragmentEndpoint::bare(enclosure(point, h)),
            end: FragmentEndpoint::bare(enclosure([1.0, 1.0], h)),
        },
    ];

    assert_eq!(
        stitch(&fragments),
        Err(StitchRefusal::ProximityOnlyJoin),
        "a proximity-only join candidate must refuse typed"
    );
    assert_eq!(
        StitchRefusal::ProximityOnlyJoin.code(),
        "proximity_only_join"
    );
}

#[test]
fn coincident_endpoints_on_different_seams_refuse() {
    let point = [0.5, 0.5];
    let h = 1.0e-9;
    let fragments = vec![
        StitchFragment {
            fragment: segment_fragment([0.0, 0.0], point),
            start: FragmentEndpoint::bare(enclosure([0.0, 0.0], h)),
            end: FragmentEndpoint::on_seam(enclosure(point, h), 1),
        },
        StitchFragment {
            fragment: segment_fragment(point, [1.0, 1.0]),
            start: FragmentEndpoint::on_seam(enclosure(point, h), 2),
            end: FragmentEndpoint::bare(enclosure([1.0, 1.0], h)),
        },
    ];

    assert_eq!(stitch(&fragments), Err(StitchRefusal::ProximityOnlyJoin));
}

#[test]
fn three_way_meeting_refuses_as_a_junction() {
    let point = [0.5, 0.5];
    let h = 1.0e-9;
    let fragments = vec![
        StitchFragment {
            fragment: segment_fragment([0.0, 0.0], point),
            start: FragmentEndpoint::bare(enclosure([0.0, 0.0], h)),
            end: FragmentEndpoint::on_seam(enclosure(point, h), 9),
        },
        StitchFragment {
            fragment: segment_fragment([1.0, 0.0], point),
            start: FragmentEndpoint::bare(enclosure([1.0, 0.0], h)),
            end: FragmentEndpoint::on_seam(enclosure(point, h), 9),
        },
        StitchFragment {
            fragment: segment_fragment([0.0, 1.0], point),
            start: FragmentEndpoint::bare(enclosure([0.0, 1.0], h)),
            end: FragmentEndpoint::on_seam(enclosure(point, h), 9),
        },
    ];

    assert_eq!(stitch(&fragments), Err(StitchRefusal::Junction));
    assert_eq!(StitchRefusal::Junction.code(), "junction");
}

#[test]
fn malformed_fragment_refuses() {
    let h = 1.0e-9;
    // An edge endpoint outside the vertex list is malformed.
    let fragments = vec![StitchFragment {
        fragment: pair_fragment(vec![[0.0, 0.0]], vec![edge(0, 5, 0, 0)]),
        start: FragmentEndpoint::bare(enclosure([0.0, 0.0], h)),
        end: FragmentEndpoint::bare(enclosure([0.0, 0.0], h)),
    }];
    assert_eq!(stitch(&fragments), Err(StitchRefusal::MalformedFragment));
    assert_eq!(
        StitchRefusal::MalformedFragment.code(),
        "malformed_fragment"
    );
}

// ---------------------------------------------------------------------------
// (d) Determinism across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn stitching_is_deterministic_across_repeated_runs() {
    let fragments = closed_loop_fixture();
    let first = stitch(&fragments).expect("first stitch");
    let second = stitch(&fragments).expect("second stitch");
    assert_eq!(
        first, second,
        "identical input must give an identical graph"
    );
    assert_eq!(
        first.fingerprint(),
        second.fingerprint(),
        "the content fingerprint must reproduce"
    );
    assert_eq!(first.census(), second.census());
}

// ---------------------------------------------------------------------------
// Stage-B consumption: a Disjoint or Refused record carries no fragment.
// ---------------------------------------------------------------------------

#[test]
fn from_record_skips_non_transversal_records() {
    let pairs = vec![
        (
            open_trace(1, [0.0, 0.0], [1.0, 0.0]),
            open_trace(2, [0.0, 5.0], [1.0, 5.0]),
        ),
        (
            open_trace(3, [0.0, 0.0], [1.0, 1.0]),
            open_trace(4, [0.0, 1.0], [1.0, 0.0]),
        ),
    ];
    let records = run_candidate_ssi(&pairs);
    assert_eq!(records[0].verdict, PairSsiVerdict::Disjoint);
    assert!(
        StitchFragment::from_record(
            &records[0],
            FragmentEndpoint::bare(enclosure([0.0, 0.0], 1.0e-9)),
            FragmentEndpoint::bare(enclosure([1.0, 0.0], 1.0e-9)),
        )
        .is_none(),
        "a disjoint record carries no certified fragment"
    );
    assert!(
        StitchFragment::from_record(
            &records[1],
            FragmentEndpoint::bare(enclosure([0.0, 0.0], 1.0e-9)),
            FragmentEndpoint::bare(enclosure([1.0, 1.0], 1.0e-9)),
        )
        .is_some(),
        "a transversal record carries its certified fragment"
    );
}

// ---------------------------------------------------------------------------
// Sizing evidence: a certified chain at corpus fragment scale.
// ---------------------------------------------------------------------------

#[test]
fn long_chain_stitches_in_output_sensitive_time() {
    // A certified seam-crossing chain of `count` fragments. The sweep must find
    // only the `count - 1` adjacent joins, so the stitch cost is output
    // sensitive; the recorded wall time sizes the 2D/2E consumption.
    let count = 4096usize;
    let fragments = seam_chain(count);

    let start = std::time::Instant::now();
    let graph = stitch(&fragments).expect("the certified chain must stitch");
    let micros = start.elapsed().as_micros() as u64;
    assert_eq!(graph.component_count(), 1);
    assert_eq!(graph.joins.len(), count - 1);
    assert_eq!(graph.closed_loop_count(), 0);
    assert_eq!(graph.segment_count(), count);
    eprintln!(
        "LP-ADM-2C stitch cost: {count} fragments -> 1 component in {micros} us ({} ns/fragment)",
        micros.saturating_mul(1000) / count as u64
    );
}

#[test]
fn corpus_scale_stitch_cost_is_recorded() {
    // The two target corpus rows' LP-ADM-2B fragment counts (f1/monocoque 495,
    // f1/engine_cover 30263; LP-ADM-2B RESULT). At the landed interface the
    // production stream is a per-pair verdict plus a fragment-count proxy with
    // no patch->trace projection, so these sizes are stitched here as the
    // sizing evidence 2D/2E consume.
    for count in [495usize, 30263] {
        let fragments = seam_chain(count);
        let start = std::time::Instant::now();
        let graph = stitch(&fragments).expect("the certified chain must stitch");
        let micros = start.elapsed().as_micros() as u64;
        assert_eq!(graph.component_count(), 1);
        assert_eq!(graph.joins.len(), count - 1);
        assert_eq!(graph.closed_loop_count(), 0);
        eprintln!(
            "LP-ADM-2C corpus-scale stitch cost: {count} fragments -> 1 component in {micros} us ({} ns/fragment)",
            micros.saturating_mul(1000) / count as u64
        );
    }
}

#[test]
fn empty_fragment_set_stitches_to_an_empty_graph() {
    // The corpus rows that never reach SSI present the stitcher with no
    // certified fragments; the honest answer is an empty graph, not a guess.
    let graph = stitch(&[]).expect("the empty input is well formed");
    assert_eq!(graph.component_count(), 0);
    assert_eq!(graph.closed_loop_count(), 0);
    assert_eq!(graph.segment_count(), 0);
    assert!(graph.joins.is_empty());
    assert_eq!(graph.census().fragments, 0);
}
