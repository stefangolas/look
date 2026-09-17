//! LP-ADM-2H-TRACE-PROJECTION required suite — the certified
//! patch-to-`ChartProjection` trace projection.
//!
//! The atlas Wave-4 leaves (`margin`, `chart_inclusion`, `chart_exclusion`,
//! `cover`, `coverage`, `arrangement`) and the new `trace_march` leaf are
//! compiled here directly with `#[path]` and re-exported under an `atlas`
//! module, so the modules' `crate::atlas::...` paths resolve exactly as they do
//! in the crate once `atlas/mod.rs` declares them (the CT-404 / LP-ADM-1A / 2B /
//! 2C precedent). The real `refusal.rs` re-exports a `bd_bridge` type this
//! suite does not compile, so the frozen vocabulary is stood in minimally.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `transversal_pair_marches_certified_fragments_and_stitches` — a synthetic
//!     transversal pair marches through the landed coverage/charts into a
//!     `ChartProjection`, the landed SSI produces real `PairFragment`s, and the
//!     stitcher yields at least one component.
//! (b) `two_pairs_sharing_a_seam_join_through_the_identity` — two synthetic
//!     pairs sharing one operand patch-boundary curve join into ONE component
//!     through the certified `on_seam` identity.
//! (c) `proximity_only_endpoints_without_the_seam_refuse` — two endpoints
//!     coinciding by proximity WITHOUT the seam identity still refuse
//!     (`StitchRefusal::ProximityOnlyJoin`, 2C's negative test end to end).
//! (d) `tangential_candidate_produces_no_trace` — a tangential candidate
//!     produces no trace; the refusal is typed and propagates.
//! (e) `non_total_coverage_refuses_typed_without_fabricating_a_trace` — a
//!     non-total coverage refuses typed; no partial trace is fabricated.
//! (f) `marching_is_deterministic_across_repeated_runs` — identical input gives
//!     identical traces, census, and fingerprint.

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/margin.rs"]
pub mod atlas_margin;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/chart_exclusion.rs"]
pub mod atlas_chart_exclusion;

#[path = "../src/atlas/cover.rs"]
pub mod atlas_cover;

#[path = "../src/atlas/coverage.rs"]
pub mod atlas_coverage;

#[path = "../src/atlas/arrangement.rs"]
pub mod atlas_arrangement;

#[path = "../src/atlas/trace_march.rs"]
pub mod atlas_trace_march;

mod atlas {
    pub use crate::atlas_arrangement as arrangement;
    pub use crate::atlas_chart_exclusion as chart_exclusion;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_cover as cover;
    pub use crate::atlas_coverage as coverage;
    pub use crate::atlas_margin as margin;
    pub use crate::atlas_trace_march as trace_march;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the arrangement, contract, and margin leaves pull in.
    /// The names mirror the frozen spec section 26 slugs.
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

use atlas::chart_inclusion::{ContactBox, ContactJacobian, ContactSystem, Interval};
use atlas::contract::{interval, interval_add, interval_scale};
use atlas::trace_march::{
    BoundaryFace, MarchConfig, MarchRefusal, SeamIdentity, SeamTable, march_census,
    march_projection, project_pair, stitch_pairs,
};

// ---------------------------------------------------------------------------
// Fixtures. Each is a single certified contact branch whose source-plane
// projection is a known open curve. The projection plane is (x, y) = axes
// (0, 1); the tangent selects the marching axis deterministically.
// ---------------------------------------------------------------------------

/// `t = 0.2 + 0.6 x`, `y = 0.3`: the source-plane segment from `(0, 0.3)` to
/// `(1, 0.3)`. The tangent `(dx, dy, dt) = (1, 0, 0.6)` selects the marching
/// axis `x` (axis 0); the graph axes are `(y, t)`, both strictly interior.
struct SourceLine;

impl ContactSystem for SourceLine {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [point[2] - 0.2 - 0.6 * point[0], point[1] - 0.3]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        [
            interval_add(
                interval_add(domain[2], interval_scale(domain[0], -0.6)),
                interval(-0.2, -0.2),
            ),
            interval_add(domain[1], interval(-0.3, -0.3)),
        ]
    }

    fn jacobian(&self, _domain: &ContactBox) -> ContactJacobian {
        [
            [interval(-0.6, -0.6), interval(0.0, 0.0), interval(1.0, 1.0)],
            [interval(0.0, 0.0), interval(1.0, 1.0), interval(0.0, 0.0)],
        ]
    }
}

/// `t = 0.2 + 0.6 x`, `y = 0.2 + 0.1 x`: the source-plane segment from
/// `(0, 0.2)` to `(1, 0.3)`, sharing the endpoint `(1, 0.3)` with
/// [`SourceLine`]. The tangent `(1, 0.1, 0.6)` selects the marching axis `x`.
struct SourceLineTwin;

impl ContactSystem for SourceLineTwin {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [
            point[2] - 0.2 - 0.6 * point[0],
            point[1] - 0.2 - 0.1 * point[0],
        ]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        [
            interval_add(
                interval_add(domain[2], interval_scale(domain[0], -0.6)),
                interval(-0.2, -0.2),
            ),
            interval_add(
                interval_add(domain[1], interval_scale(domain[0], -0.1)),
                interval(-0.2, -0.2),
            ),
        ]
    }

    fn jacobian(&self, _domain: &ContactBox) -> ContactJacobian {
        [
            [interval(-0.6, -0.6), interval(0.0, 0.0), interval(1.0, 1.0)],
            [interval(-0.1, -0.1), interval(1.0, 1.0), interval(0.0, 0.0)],
        ]
    }
}

/// Two internally tangent spheres (the CT-402a adversarial fixture): the
/// contact is the single point `(0, 0, 1)`, but the rank deficiency is the whole
/// `z` axis through it, so the singular region cannot be confined to one box and
/// the coverage refuses `ProjectionIncomplete`.
struct TangentSpheres;

impl ContactSystem for TangentSpheres {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [
            point[0] * point[0] + point[1] * point[1] + point[2] * point[2] - 1.0,
            point[0] * point[0] + point[1] * point[1] + (point[2] - 2.0) * (point[2] - 2.0) - 1.0,
        ]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        let first = interval_add(
            interval_add(
                interval_add(interval(-1.0, -1.0), sq(domain[0])),
                sq(domain[1]),
            ),
            sq(domain[2]),
        );
        let shifted = [domain[2][0] - 2.0, domain[2][1] - 2.0];
        let second = interval_add(
            interval_add(
                interval_add(interval(-1.0, -1.0), sq(domain[0])),
                sq(domain[1]),
            ),
            sq(shifted),
        );
        [first, second]
    }

    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
        [
            [
                interval_scale(domain[0], 2.0),
                interval_scale(domain[1], 2.0),
                interval_scale(domain[2], 2.0),
            ],
            [
                interval_scale(domain[0], 2.0),
                interval_scale(domain[1], 2.0),
                interval_scale([domain[2][0] - 2.0, domain[2][1] - 2.0], 2.0),
            ],
        ]
    }
}

/// The outward-rounded interval square `a * a` for the fixture.
fn sq(a: Interval) -> Interval {
    let products = [a[0] * a[0], a[0] * a[1], a[1] * a[0], a[1] * a[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [lo, hi]
}

/// The unit parameter box the fixtures are covered over.
fn unit_root() -> ContactBox {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

/// A marching configuration at a tight MIN_BOX floor.
fn config() -> MarchConfig {
    MarchConfig::new(1.0e-3, 2)
}

// ---------------------------------------------------------------------------
// (a) A transversal pair marches real fragments and stitches a component.
// ---------------------------------------------------------------------------

#[test]
fn transversal_pair_marches_certified_fragments_and_stitches() {
    let seams = SeamTable::new();
    let projection = march_projection(&SourceLine, [0.0, 0.3, 0.2], unit_root(), config(), &seams)
        .expect("the transversal line coverage is total");

    // The certified coverage produced charted leaves and no refusal.
    assert!(
        projection.counts.chart > 0,
        "the cover must chart the curve"
    );
    assert_eq!(projection.counts.refused, 0, "no refusal leaf");
    assert_eq!(projection.counts.junction, 0, "no junction on a line");
    assert_eq!(projection.traces.len(), 1, "one connected contact trace");
    assert!(!projection.projection.traces.is_empty());

    // The landed SSI produced a real geometric fragment.
    let pair = project_pair(&SourceLine, [0.0, 0.3, 0.2], unit_root(), config(), &seams)
        .expect("the pair projects");
    assert!(
        !pair.fragments.is_empty(),
        "a boundary crossing must yield a stitcher fragment"
    );
    for fragment in &pair.fragments {
        assert!(
            !fragment.fragment.edges.is_empty(),
            "the fragment carries the landed 2B split-edge geometry"
        );
        assert!(
            matches!(
                pair.records[0].verdict,
                atlas::arrangement::PairSsiVerdict::TransversalIntersection { .. }
            ),
            "the contact trace meets the patch boundary transversally"
        );
    }

    let graph = stitch_pairs(std::slice::from_ref(&pair)).expect("the fragment stitches");
    assert!(graph.component_count() >= 1, "at least one component");
    assert_eq!(graph.component_count(), 1);
}

// ---------------------------------------------------------------------------
// (b) Two pairs sharing a seam join through the certified identity.
// ---------------------------------------------------------------------------

#[test]
fn two_pairs_sharing_a_seam_join_through_the_identity() {
    let mut seams = SeamTable::new();
    // The shared high-x boundary face is the certified patch seam (operand 7,
    // patches 1 and 2, edge 0).
    seams.insert(
        BoundaryFace { axis: 0, side: 1 },
        SeamIdentity::new(7, 1, 2, 0),
    );

    let first = project_pair(&SourceLine, [0.0, 0.3, 0.2], unit_root(), config(), &seams)
        .expect("the first pair projects");
    let second = project_pair(
        &SourceLineTwin,
        [0.0, 0.2, 0.2],
        unit_root(),
        config(),
        &seams,
    )
    .expect("the second pair projects");

    // Both fragments carry the same certified seam at their shared endpoint.
    let first_seam = first.fragments[0].end.seam.expect("the end is on the seam");
    let second_seam = second.fragments[0]
        .end
        .seam
        .expect("the end is on the seam");
    assert_eq!(first_seam, second_seam, "the shared edge has one identity");

    let graph = stitch_pairs(&[first, second]).expect("the shared seam must certify the join");
    assert_eq!(graph.component_count(), 1, "one cross-pair component");
    assert_eq!(graph.joins.len(), 1, "exactly one certified seam join");
    assert_eq!(graph.components[0].fragments, vec![0, 1]);
}

// ---------------------------------------------------------------------------
// (c) Proximity alone, without the seam identity, refuses.
// ---------------------------------------------------------------------------

#[test]
fn proximity_only_endpoints_without_the_seam_refuse() {
    // The identical geometry, but no seam table: the shared endpoint is bare on
    // both fragments, so the join candidate is proximity-only.
    let seams = SeamTable::new();
    let first = project_pair(&SourceLine, [0.0, 0.3, 0.2], unit_root(), config(), &seams)
        .expect("the first pair projects");
    let second = project_pair(
        &SourceLineTwin,
        [0.0, 0.2, 0.2],
        unit_root(),
        config(),
        &seams,
    )
    .expect("the second pair projects");

    assert_eq!(
        stitch_pairs(&[first, second]),
        Err(MarchRefusal::Stitch(
            atlas::arrangement::StitchRefusal::ProximityOnlyJoin
        )),
        "a proximity-only join candidate must refuse typed"
    );
}

// ---------------------------------------------------------------------------
// (d) A tangential candidate produces no trace and refuses typed.
// ---------------------------------------------------------------------------

#[test]
fn tangential_candidate_produces_no_trace() {
    let point = [0.0, 0.0, 1.0];
    let half = 1.0e-2;
    let root: ContactBox = [
        [point[0] - half, point[0] + half],
        [point[1] - half, point[1] + half],
        [point[2] - half, point[2] + half],
    ];
    let seams = SeamTable::new();
    let refusal = march_projection(
        &TangentSpheres,
        point,
        root,
        MarchConfig::new(1.0e-2, 2),
        &seams,
    )
    .expect_err("a tangential contact must refuse");
    match refusal {
        MarchRefusal::Coverage(atlas::coverage::ProjectionRefusal::ProjectionIncomplete {
            boxes,
        }) => {
            assert!(!boxes.is_empty(), "the refusal carries the MIN_BOX boxes");
            assert!(boxes.iter().all(|b| b.is_refused()));
        }
        other => panic!("expected a typed projection refusal, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// (e) A non-total coverage refuses typed; no partial trace is fabricated.
// ---------------------------------------------------------------------------

#[test]
fn non_total_coverage_refuses_typed_without_fabricating_a_trace() {
    let point = [0.0, 0.0, 1.0];
    let half = 1.0e-2;
    let root: ContactBox = [
        [point[0] - half, point[0] + half],
        [point[1] - half, point[1] + half],
        [point[2] - half, point[2] + half],
    ];
    let seams = SeamTable::new();

    // The raw coverage is non-total and carries the refused boxes.
    let raw = atlas::coverage::projection_coverage(
        &TangentSpheres,
        point,
        root,
        atlas::coverage::CoverageConfig::new(1.0e-2),
    );
    assert!(!raw.is_total());
    assert!(raw.counts().refused > 0);

    // The pair entry propagates the identical typed refusal; it never returns a
    // partial `PairSsi`.
    let pair = project_pair(
        &TangentSpheres,
        point,
        root,
        MarchConfig::new(1.0e-2, 2),
        &seams,
    );
    assert!(matches!(
        pair,
        Err(MarchRefusal::Coverage(
            atlas::coverage::ProjectionRefusal::ProjectionIncomplete { .. }
        ))
    ));

    let census = march_census(
        &TangentSpheres,
        point,
        root,
        MarchConfig::new(1.0e-2, 2),
        &seams,
    );
    assert!(census.is_err());
    assert_eq!(census.unwrap_err().code(), "projection_incomplete");
}

// ---------------------------------------------------------------------------
// (f) Determinism across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn marching_is_deterministic_across_repeated_runs() {
    let seams = SeamTable::new();
    let first =
        march_projection(&SourceLine, [0.0, 0.3, 0.2], unit_root(), config(), &seams).unwrap();
    let second =
        march_projection(&SourceLine, [0.0, 0.3, 0.2], unit_root(), config(), &seams).unwrap();
    assert_eq!(
        first, second,
        "identical input gives an identical projection"
    );
    assert_eq!(first.projection, second.projection);
    assert_eq!(first.counts, second.counts);

    let first_pair =
        project_pair(&SourceLine, [0.0, 0.3, 0.2], unit_root(), config(), &seams).unwrap();
    let second_pair =
        project_pair(&SourceLine, [0.0, 0.3, 0.2], unit_root(), config(), &seams).unwrap();
    // The per-pair wall times are measurement only and never enter a verdict.
    assert_eq!(first_pair.fragments, second_pair.fragments);
    assert_eq!(first_pair.traces, second_pair.traces);
    for (left, right) in first_pair.records.iter().zip(second_pair.records.iter()) {
        assert_eq!(left.index, right.index);
        assert_eq!(left.verdict, right.verdict);
    }
    let first_graph = stitch_pairs(std::slice::from_ref(&first_pair)).unwrap();
    let second_graph = stitch_pairs(std::slice::from_ref(&second_pair)).unwrap();
    assert_eq!(first_graph.census(), second_graph.census());
    assert_eq!(first_graph.fingerprint(), second_graph.fingerprint());
}
