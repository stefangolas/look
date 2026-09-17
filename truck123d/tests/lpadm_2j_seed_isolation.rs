//! LP-ADM-2J-SEED-ISOLATION required suite — the certified sub-leaf seed
//! isolation between elimination and seeding.
//!
//! The atlas Wave-4 leaves (`margin`, `chart_inclusion`, `chart_exclusion`,
//! `cover`, `coverage`, `arrangement`), the LP-ADM-2H `trace_march` leaf, and
//! the `pair_system` leaf are compiled here directly with `#[path]` and
//! re-exported under an `atlas` module, so the modules' `crate::atlas::...`
//! paths resolve exactly as they do in the crate once `atlas/mod.rs` declares
//! them (the CT-404 / LP-ADM-1A / 2B / 2C / 2H / 2I precedent). The real
//! `refusal.rs` re-exports a `bd_bridge` type this suite does not compile, so
//! the frozen vocabulary is stood in minimally.
//!
//! Coverage (PACKET.md done-when 2, LP-ADM-2J):
//!
//! (a) `transversal_pair_isolates_seeds_covers_marches_and_stitches` — a
//!     synthetic transversal pair isolates, seeds, covers, marches, and
//!     stitches end to end through the landed 2I/2H path.
//! (b) `leaf_whose_curve_misses_the_midpoint_slice_still_yields_a_certified_seed`
//!     — the r2 defect fixture (the elimination certificate fails over the wide
//!     leaf `t`-interval) is reproduced: the landed `certify_seed` returns
//!     `None`, while `isolate_seed` shrinks the box and certifies.
//! (c) `interval_exclusion_prune_never_removes_a_root_containing_sub_box` —
//!     the certified exclusion prune is sound on sampled roots.
//! (d) `leaf_with_no_root_bottoms_out_and_refuses_seed_unavailable` — a
//!     parallel-planes leaf (and the depth cap) refuses with bounded work.
//! (e) `seed_isolation_is_deterministic_across_repeated_runs` — identical input
//!     gives identical isolation traces, seeds, census, and fingerprints.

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

#[path = "../src/atlas/pair_system.rs"]
pub mod atlas_pair_system;

mod atlas {
    pub use crate::atlas_arrangement as arrangement;
    pub use crate::atlas_chart_exclusion as chart_exclusion;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_cover as cover;
    pub use crate::atlas_coverage as coverage;
    pub use crate::atlas_margin as margin;
    pub use crate::atlas_pair_system as pair_system;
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

use atlas::chart_inclusion::{ContactBox, Interval};
use atlas::pair_system::{
    PairBox, PairRefusal, ReducedPair, SeedIsolationConfig, SurfacePatch, certify_seed,
    isolate_seed, pair_excludes_zero, project_candidate_pair, reduce_pair,
};
use atlas::trace_march::{MarchConfig, SeamTable};

// ---------------------------------------------------------------------------
// Fixtures. `G(u,v,s,t) = P(u,v) - Q(s,t)`.
// ---------------------------------------------------------------------------

/// `P(u, v) = (0.01 u, v, 0)`: a shallow source rectangle (the small `u`
/// dependence keeps the reduced graph coordinate strictly interior).
struct PlaneZ;

impl SurfacePatch for PlaneZ {
    fn point(&self, u: f64, v: f64) -> [f64; 3] {
        [0.01 * u, v, 0.0]
    }
    fn range(&self, u: Interval, v: Interval) -> [Interval; 3] {
        [[0.01 * u[0], 0.01 * u[1]], v, [0.0, 0.0]]
    }
    fn derivative_u(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [[0.01, 0.01], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]]
    }
}

/// `Q(s, t) = (0.5 - s, 0.3, t - 0.5)`: the contact curve is `s = 0.5 - 0.01 u`,
/// `v = 0.3`, `t = 0.5` — a transversal line whose source-plane projection is
/// the full-width segment `v = 0.3`, `u in [0, 1]`.
struct PlaneYT;

impl SurfacePatch for PlaneYT {
    fn point(&self, s: f64, t: f64) -> [f64; 3] {
        [0.5 - s, 0.3, t - 0.5]
    }
    fn range(&self, s: Interval, t: Interval) -> [Interval; 3] {
        [
            [0.5 - s[1], 0.5 - s[0]],
            [0.3, 0.3],
            [t[0] - 0.5, t[1] - 0.5],
        ]
    }
    fn derivative_u(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[-1.0, -1.0], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [0.0, 0.0], [1.0, 1.0]]
    }
}

/// `P(u, v) = (u, v, 0)`: the flat source patch of the r2-defect fixture.
struct PlaneU0;

impl SurfacePatch for PlaneU0 {
    fn point(&self, u: f64, v: f64) -> [f64; 3] {
        [u, v, 0.0]
    }
    fn range(&self, u: Interval, v: Interval) -> [Interval; 3] {
        [u, v, [0.0, 0.0]]
    }
    fn derivative_u(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]]
    }
}

/// `Q(s, t) = (0.5 - s, 0.3, t^2 - 0.99)`: the [`PlaneYT`] source with the
/// parabolic `z` dependence. The only admissible elimination is the `z`
/// component, so the reduced system's `phi_range` certificate fails over the
/// leaf's full `t in [0.5, 1]` interval — the r2 defect. The contact curve is
/// `s = 0.5 - 0.01 u`, `v = 0.3`, `t = sqrt(0.99)`.
struct ParabolaZ;

impl SurfacePatch for ParabolaZ {
    fn point(&self, s: f64, t: f64) -> [f64; 3] {
        [0.5 - s, 0.3, t * t - 0.99]
    }
    fn range(&self, s: Interval, t: Interval) -> [Interval; 3] {
        let lo = (t[0] * t[0]).min(t[1] * t[1]) - 0.99;
        let hi = (t[0] * t[0]).max(t[1] * t[1]) - 0.99;
        [[0.5 - s[1], 0.5 - s[0]], [0.3, 0.3], [lo, hi]]
    }
    fn derivative_u(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[-1.0, -1.0], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _s: Interval, t: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [0.0, 0.0], [2.0 * t[0], 2.0 * t[1]]]
    }
}

/// `Q(s, t) = (s, t, 1)`: parallel planes with no intersection.
struct PlaneParallel;

impl SurfacePatch for PlaneParallel {
    fn point(&self, s: f64, t: f64) -> [f64; 3] {
        [s, t, 1.0]
    }
    fn range(&self, s: Interval, t: Interval) -> [Interval; 3] {
        [s, t, [1.0, 1.0]]
    }
    fn derivative_u(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]]
    }
}

/// A marching configuration at a tight MIN_BOX floor.
fn config() -> MarchConfig {
    MarchConfig::new(1.0e-3, 2)
}

/// The canonical candidate leaf box around the certified root of the
/// [`PlaneZ`] / [`PlaneYT`] pair.
fn contact_candidate() -> PairBox {
    PairBox::new([[0.0, 0.1], [0.2, 0.4]], [[0.45, 0.55], [0.4, 0.6]])
}

/// The r2-defect leaf: the broad `t in [0.5, 1]` interval over which the
/// `phi_range` certificate fails, while the contact curve `s = 0.5 - u`,
/// `v = 0.3` stays strictly interior to the leaf's `(u, v, s)` box.
fn defect_leaf() -> PairBox {
    PairBox::new([[0.1, 0.4], [0.2, 0.4]], [[0.0, 1.0], [0.5, 1.0]])
}

/// The parallel-planes leaf (no root).
fn parallel_leaf() -> PairBox {
    PairBox::new([[0.0, 0.1], [0.2, 0.4]], [[0.0, 0.1], [0.2, 0.4]])
}

// ---------------------------------------------------------------------------
// (a) A transversal pair isolates, seeds, covers, marches, and stitches.
// ---------------------------------------------------------------------------

#[test]
fn transversal_pair_isolates_seeds_covers_marches_and_stitches() {
    let leaves = [contact_candidate()];
    let projection = project_candidate_pair(
        &PlaneZ,
        &PlaneYT,
        0,
        PairBox::unit(),
        &leaves,
        config(),
        &SeamTable::new(),
    )
    .expect("the transversal pair isolates and projects");

    assert_eq!(projection.elimination, 2);
    assert_eq!(projection.leaf_census.leaves, 1);
    assert_eq!(projection.leaf_census.eliminated, 1);
    assert_eq!(projection.leaf_census.seeds_certified, 1);
    assert_eq!(projection.leaf_census.marched, 1);
    assert_eq!(projection.leaf_census.seed_unavailable, 0);
    assert!(
        projection.leaf_census.isolation_nodes >= 1,
        "the isolation must visit at least the leaf"
    );

    assert!(projection.census.charted > 0, "the cover must chart");
    assert_eq!(projection.census.refused, 0, "no refusal leaf");
    assert_eq!(projection.census.traces, 1, "one connected contact trace");
    assert!(
        !projection.pair.fragments.is_empty(),
        "a boundary crossing must yield a stitcher fragment"
    );
    assert_eq!(projection.census.components, 1);
}

// ---------------------------------------------------------------------------
// (b) The r2 defect: the leaf's `t`-interval is far wider than the
//     implicit-function certificate's radius of validity.
// ---------------------------------------------------------------------------

#[test]
fn leaf_whose_curve_misses_the_midpoint_slice_still_yields_a_certified_seed() {
    let leaf = defect_leaf();
    let reduced = reduce_pair(&PlaneU0, &ParabolaZ, leaf).expect("the pair reduces");
    assert_eq!(reduced.elimination(), 2, "only the z component admits t");
    let leaf_root: ContactBox = [leaf.p[0], leaf.p[1], leaf.q[0]];

    // The r2 defect, reproduced: the landed single-slice sampling solve cannot
    // certify over the wide leaf t-interval.
    assert!(
        certify_seed(&reduced, leaf_root).is_none(),
        "the r2 leaf-granularity solve must fail on this fixture"
    );

    // The r3 isolation shrinks the box and certifies.
    let isolation = isolate_seed(&reduced, leaf, SeedIsolationConfig::default());
    assert!(
        isolation.accepted(),
        "the sub-leaf isolation must certify a seed"
    );
    assert!(
        isolation.nodes() > 1,
        "isolation must subdivide before certifying"
    );
    let t_width = |box_: &PairBox| box_.q[1][1] - box_.q[1][0];
    assert!(
        t_width(&isolation.domain) < t_width(&leaf),
        "the accepted sub-box must be narrower in t than the leaf"
    );

    // And the certified seed flows through the landed projection chain.
    let projection = project_candidate_pair(
        &PlaneU0,
        &ParabolaZ,
        0,
        PairBox::unit(),
        &[leaf],
        config(),
        &SeamTable::new(),
    )
    .expect("the isolated leaf projects");
    assert_eq!(projection.leaf_census.eliminated, 1);
    assert_eq!(projection.leaf_census.seeds_certified, 1);
    assert_eq!(projection.leaf_census.seed_unavailable, 0);
}

// ---------------------------------------------------------------------------
// (c) The interval-exclusion prune is sound on sampled roots.
// ---------------------------------------------------------------------------

#[test]
fn interval_exclusion_prune_never_removes_a_root_containing_sub_box() {
    let leaf = defect_leaf();
    let reduced = reduce_pair(&PlaneU0, &ParabolaZ, leaf).expect("the pair reduces");

    // The contact curve: s = 0.5 - u, v = 0.3, t = sqrt(0.99).
    let t_root = 0.99_f64.sqrt();
    for u in [0.1_f64, 0.35, 0.7, 0.95] {
        let s = 0.5 - u;
        let root = PairBox::new(
            [[u - 0.01, u + 0.01], [0.29, 0.31]],
            [[s - 0.005, s + 0.005], [t_root - 0.005, t_root + 0.005]],
        );
        assert!(
            !pair_excludes_zero(&reduced, &root),
            "a sub-box containing a sampled root must never be pruned"
        );
    }

    // A box far from the curve is pruned (the prune is not vacuous).
    let off_curve = PairBox::new([[0.0, 0.1], [0.0, 0.1]], [[0.45, 0.55], [0.5, 0.6]]);
    assert!(
        pair_excludes_zero(&reduced, &off_curve),
        "a box separated from the curve must be pruned"
    );
}

// ---------------------------------------------------------------------------
// (d) A leaf with no root bottoms out and refuses typed.
// ---------------------------------------------------------------------------

#[test]
fn leaf_with_no_root_bottoms_out_and_refuses_seed_unavailable() {
    // Parallel planes: the pair reduces (the y component admits t) but no root
    // exists, so the isolation prunes and refuses with bounded work.
    let leaf = parallel_leaf();
    let reduced = reduce_pair(&PlaneU0, &PlaneParallel, leaf).expect("the pair reduces");
    let isolation = isolate_seed(&reduced, leaf, SeedIsolationConfig::default());
    assert!(
        !isolation.accepted(),
        "no root, so no seed may be certified"
    );
    assert_eq!(
        isolation.nodes(),
        1,
        "the exclusion prune must bound the work"
    );

    let report = project_candidate_pair(
        &PlaneU0,
        &PlaneParallel,
        0,
        PairBox::unit(),
        &[leaf],
        config(),
        &SeamTable::new(),
    )
    .expect_err("a pair with no certified seed must refuse");
    assert_eq!(report.refusal, PairRefusal::SeedUnavailable);
    assert_eq!(report.refusal.code(), "seed_unavailable");
    assert_eq!(report.leaf_census.eliminated, 1);
    assert_eq!(report.leaf_census.seeds_certified, 0);
    assert_eq!(report.leaf_census.seed_unavailable, 1);

    // The depth cap is a real bound: at depth zero the r2-defect leaf cannot
    // subdivide and refuses instead of overrunning.
    let defect = reduce_pair(&PlaneU0, &ParabolaZ, defect_leaf()).expect("the pair reduces");
    let capped = isolate_seed(
        &defect,
        defect_leaf(),
        SeedIsolationConfig::new(0, 4096, 0.0),
    );
    assert!(!capped.accepted(), "the depth cap must refuse, not hang");
    assert_eq!(capped.nodes(), 1, "the capped isolation visits one sub-box");
}

// ---------------------------------------------------------------------------
// (e) Determinism across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn seed_isolation_is_deterministic_across_repeated_runs() {
    let leaf = defect_leaf();
    let reduced = reduce_pair(&PlaneU0, &ParabolaZ, leaf).expect("the pair reduces");

    let first = isolate_seed(&reduced, leaf, SeedIsolationConfig::default());
    let second = isolate_seed(&reduced, leaf, SeedIsolationConfig::default());
    assert_eq!(first.certificate, second.certificate);
    assert_eq!(first.domain, second.domain);
    assert_eq!(first.visited, second.visited);
    assert_eq!(first.depth, second.depth);

    let projection_first = project_candidate_pair(
        &PlaneU0,
        &ParabolaZ,
        7,
        PairBox::unit(),
        &[leaf],
        config(),
        &SeamTable::new(),
    )
    .expect("the isolated leaf projects");
    let projection_second = project_candidate_pair(
        &PlaneU0,
        &ParabolaZ,
        7,
        PairBox::unit(),
        &[leaf],
        config(),
        &SeamTable::new(),
    )
    .expect("the isolated leaf projects");

    assert_eq!(projection_first.seed, projection_second.seed);
    assert_eq!(projection_first.elimination, projection_second.elimination);
    assert_eq!(projection_first.leaf_census, projection_second.leaf_census);
    assert_eq!(
        projection_first.pair.fragments,
        projection_second.pair.fragments
    );
    assert_eq!(
        projection_first.census.fingerprint,
        projection_second.census.fingerprint
    );
    assert_eq!(
        projection_first.census.components,
        projection_second.census.components
    );
}

// ---------------------------------------------------------------------------
// A compile-time guard that the isolation consumes the landed reduced pair.
// ---------------------------------------------------------------------------

#[allow(dead_code)]
fn _isolation_consumes_the_landed_reduced_pair(system: &ReducedPair<'_, PlaneU0, ParabolaZ>) {
    let _ = isolate_seed(system, defect_leaf(), SeedIsolationConfig::default());
}
