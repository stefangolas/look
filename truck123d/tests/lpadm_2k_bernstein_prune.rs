//! LP-ADM-2K-BERNSTEIN-PRUNE required suite — subdivision-tightened enclosures
//! for the seed-isolation prune.
//!
//! LP-ADM-2J landed the sub-leaf seed isolation and measured an honest stop:
//! the pair-residual prune never fired on real monocoque leaves because a
//! single coordinate control hull over a sub-box of a large spline patch is a
//! hopelessly loose enclosure of the patch range. LP-ADM-2K upgrades the
//! prune's enclosure, not the search: each patch's image range over a sub-box is
//! enclosed by subdivision-tightened Bernstein bounds (de Casteljau/interval
//! subdivision of the parameter box, then the tightened control-hull enclosure
//! of the leaves), and `0 notin G_i` runs on the tightened ranges.
//!
//! The atlas Wave-4 leaves (`margin`, `chart_inclusion`, `chart_exclusion`,
//! `cover`, `coverage`, `arrangement`), the LP-ADM-2H `trace_march` leaf, and
//! the `pair_system` leaf are compiled here directly with `#[path]` and
//! re-exported under an `atlas` module, so the modules' `crate::atlas::...`
//! paths resolve exactly as they do in the crate once `atlas/mod.rs` declares
//! them (the CT-404 / LP-ADM-1A / 2B / 2C / 2H / 2I / 2J precedent). The real
//! `refusal.rs` re-exports a `bd_bridge` type this suite does not compile, so
//! the frozen vocabulary is stood in minimally.
//!
//! Coverage (PACKET.md done-when 2, LP-ADM-2K):
//!
//! (a) `tightened_enclosure_contains_the_image_and_is_strictly_tighter` — the
//!     subdivision-tightened enclosure contains the point image on sampled
//!     parameters and is strictly tighter than the landed single control-hull
//!     enclosure on a subdivided box (the tightening property, measured).
//! (b) `transversal_pair_isolates_seeds_covers_marches_and_stitches` — a
//!     synthetic transversal pair isolates, seeds, covers, marches, and
//!     stitches end to end through the landed 2H/2I/2J interfaces.
//! (c) `r2_witness_leaf_is_excluded_by_the_tightened_prune_at_a_recorded_depth`
//!     — the r2 witness shape (a leaf the landed control-hull prune could not
//!     exclude) IS excluded by the tightened prune at the recorded depth.
//! (d) `budget_exhaustion_refuses_typed_seed_unavailable_with_counters` — a
//!     tiny node budget stops the search with the counters recorded and the
//!     pair refuses typed `SeedUnavailable`; bounded work, no hang.
//! (e) `tightened_prune_and_isolation_are_deterministic_across_repeated_runs` —
//!     identical input gives identical tightening, traces, counters, seeds,
//!     census, and fingerprints.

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

use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::pair_system::{
    PairBox, PairRefusal, SEED_PRUNE_SUBDIVISION_DEPTH, SeedIsolationConfig, SurfacePatch,
    isolate_seed, pair_excludes_zero, pair_excludes_zero_tightened, project_candidate_pair,
    reduce_pair,
};
use atlas::trace_march::{MarchConfig, SeamTable};

// ---------------------------------------------------------------------------
// Interval helpers for the test's Bernstein control-hull fixture.
// ---------------------------------------------------------------------------

fn iv_add(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

fn iv_scale(a: Interval, s: f64) -> Interval {
    let products = [a[0] * s, a[1] * s];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

/// The interval-Bernstein enclosure of a quadratic `c0 (1-t)^2 + 2 c1 t (1-t)
/// + c2 t^2` over `t` — the landed single control-hull evaluation the 2J prune
/// used. It contracts as `t` shrinks (the property the tightening exploits).
fn quadratic_control_hull(t: Interval, c: [f64; 3]) -> Interval {
    let s = [1.0 - t[1], 1.0 - t[0]];
    let b0 = iv_mul(s, s);
    let b1 = iv_scale(iv_mul(t, s), 2.0);
    let b2 = iv_mul(t, t);
    iv_add(
        iv_add(iv_scale(b0, c[0]), iv_scale(b1, c[1])),
        iv_scale(b2, c[2]),
    )
}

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

/// `P(u, v) = (u, v, 0)`: the flat source patch of the r2-defect and witness
/// fixtures.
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

/// `Q(s, t) = (s, t, 2 (t - 1/2)^2 + 2/5)`: the Bernstein control-hull
/// witness. Its `range` is the landed single control-hull (interval-Bernstein)
/// evaluation over the box — deliberately loose on a wide `t` (the control
/// coefficients `[9/10, -1/10, 9/10]` give `[-1/5, 9/5]`, straddling zero) and
/// contracting as `t` shrinks. The true `z` lies in `[2/5, 9/10]`, strictly
/// positive, so no root exists and the tightened prune must exclude the leaf.
/// The `y = t` channel admits the elimination over the witness leaf.
struct ParabolaControl;

impl SurfacePatch for ParabolaControl {
    fn point(&self, s: f64, t: f64) -> [f64; 3] {
        [s, t, 2.0 * (t - 0.5) * (t - 0.5) + 0.4]
    }
    fn range(&self, s: Interval, t: Interval) -> [Interval; 3] {
        [s, t, quadratic_control_hull(t, [0.9, -0.1, 0.9])]
    }
    fn derivative_u(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]]
    }
    fn derivative_v(&self, _s: Interval, t: Interval) -> [Interval; 3] {
        [[0.0, 0.0], [1.0, 1.0], [4.0 * t[0] - 2.0, 4.0 * t[1] - 2.0]]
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

/// The r2 witness leaf: the wide pair box over which the landed single
/// control-hull residual straddles zero although the two images are strictly
/// separated. The source is the flat `z = 0` plane and the other patch's `z`
/// stays above `2/5`.
fn witness_leaf() -> PairBox {
    PairBox::new([[0.0, 1.0], [0.0, 1.0]], [[0.0, 1.0], [0.0, 1.0]])
}

// ---------------------------------------------------------------------------
// (a) The tightening property, measured.
// ---------------------------------------------------------------------------

#[test]
fn tightened_enclosure_contains_the_image_and_is_strictly_tighter() {
    let patch = ParabolaControl;
    let u = [0.2_f64, 0.8];
    let v = [0.2_f64, 0.8];

    let control_hull = patch.range(u, v);
    let tightened = patch.range_tightened(u, v, SEED_PRUNE_SUBDIVISION_DEPTH);

    // Containment: the tightened enclosure brackets every sampled image point.
    for &uu in &[0.2_f64, 0.35, 0.5, 0.65, 0.8] {
        for &vv in &[0.2_f64, 0.35, 0.5, 0.65, 0.8] {
            let image = patch.point(uu, vv);
            for axis in 0..3 {
                assert!(
                    tightened[axis][0] <= image[axis] && image[axis] <= tightened[axis][1],
                    "axis {axis} image {image:?} escapes the tightened enclosure {tightened:?}"
                );
            }
        }
    }

    // The tightened enclosure is inside the landed control-hull enclosure and
    // strictly narrower in the curved channel.
    for axis in 0..3 {
        assert!(
            tightened[axis][0] >= control_hull[axis][0]
                && tightened[axis][1] <= control_hull[axis][1],
            "tightened axis {axis} must be enclosed by the control hull"
        );
    }
    let control_width = control_hull[2][1] - control_hull[2][0];
    let tightened_width = tightened[2][1] - tightened[2][0];
    assert!(
        tightened_width < control_width,
        "the tightened z-width {tightened_width} must be strictly below the control-hull width {control_width}"
    );
    // At depth zero the tightening is a no-op (the landed enclosure).
    assert_eq!(patch.range_tightened(u, v, 0), control_hull);
}

// ---------------------------------------------------------------------------
// (b) A transversal pair isolates, seeds, covers, marches, and stitches.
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
// (c) The r2 witness leaf is excluded by the tightened prune.
// ---------------------------------------------------------------------------

#[test]
fn r2_witness_leaf_is_excluded_by_the_tightened_prune_at_a_recorded_depth() {
    let leaf = witness_leaf();
    let reduced = reduce_pair(&PlaneU0, &ParabolaControl, leaf).expect("the pair reduces");
    assert_eq!(reduced.elimination(), 1, "the y channel admits t");

    // The r2 witness, reproduced: the landed single control-hull enclosure of
    // the residual straddles zero, so the prune cannot fire.
    assert!(
        !pair_excludes_zero(&reduced, &leaf),
        "the landed control-hull prune must fail on the witness leaf"
    );
    // At depth zero the tightened prune is the landed enclosure: still no fire.
    assert!(
        !pair_excludes_zero_tightened(&reduced, &leaf, 0),
        "depth zero is the landed enclosure and must not fire"
    );
    // At the canonical subdivision depth the tightened enclosure separates and
    // the prune fires — the recorded depth.
    assert!(
        pair_excludes_zero_tightened(&reduced, &leaf, SEED_PRUNE_SUBDIVISION_DEPTH),
        "the tightened prune must exclude the witness leaf at depth {SEED_PRUNE_SUBDIVISION_DEPTH}"
    );
    assert_eq!(
        SEED_PRUNE_SUBDIVISION_DEPTH, 2,
        "the recorded tightening depth"
    );

    // Soundness: a sub-box containing a sampled root of the 2J defect pair is
    // never removed by the tightened prune either.
    let root_leaf = defect_leaf();
    let root_reduced =
        reduce_pair(&PlaneU0, &ParabolaZ, root_leaf).expect("the defect pair reduces");
    let t_root = 0.99_f64.sqrt();
    for u in [0.1_f64, 0.35, 0.7, 0.95] {
        let s = 0.5 - u;
        let root = PairBox::new(
            [[u - 0.01, u + 0.01], [0.29, 0.31]],
            [[s - 0.005, s + 0.005], [t_root - 0.005, t_root + 0.005]],
        );
        assert!(
            !pair_excludes_zero_tightened(&root_reduced, &root, SEED_PRUNE_SUBDIVISION_DEPTH),
            "a sub-box containing a sampled root must never be pruned"
        );
    }
}

// ---------------------------------------------------------------------------
// (d) Budget exhaustion refuses typed with the counters recorded.
// ---------------------------------------------------------------------------

#[test]
fn budget_exhaustion_refuses_typed_seed_unavailable_with_counters() {
    let leaf = defect_leaf();
    let reduced = reduce_pair(&PlaneU0, &ParabolaZ, leaf).expect("the pair reduces");

    // One visited sub-box with a non-empty queue: the node budget stops the
    // search (bounded work, no hang) and the counters are recorded.
    let exhausted = isolate_seed(&reduced, leaf, SeedIsolationConfig::new(8, 1, 0.0));
    assert!(
        !exhausted.accepted(),
        "the budget must not fabricate a seed"
    );
    assert!(exhausted.budget_exhausted, "the budget must be recorded");
    assert_eq!(exhausted.nodes(), 1, "one sub-box visited");
    assert_eq!(exhausted.pruned, 0, "a root-containing box is not pruned");
    assert_eq!(
        exhausted.phi_hits, 0,
        "the wide leaf has no phi certificate"
    );

    // The same defect leaf certifies under the default budget: the tightened
    // prune fires and the branch-and-bound reaches the elimination
    // certificate, so the r2 stop is lifted on this fixture.
    let isolation = isolate_seed(&reduced, leaf, SeedIsolationConfig::default());
    assert!(
        isolation.accepted(),
        "the tightened prune must let the isolation reach a seed"
    );
    assert!(
        isolation.pruned > 0,
        "the tightened exclusion must actually fire"
    );
    assert!(
        isolation.phi_hits > 0,
        "the elimination certificate must be reached"
    );

    // A rootless pair refuses the unchanged typed `SeedUnavailable` with the
    // isolation counters carried in the census.
    let parallel = PairBox::new([[0.0, 0.1], [0.2, 0.4]], [[0.0, 0.1], [0.2, 0.4]]);
    let parallel_reduced =
        reduce_pair(&PlaneU0, &PlaneParallel, parallel).expect("the pair reduces");
    assert!(
        pair_excludes_zero_tightened(&parallel_reduced, &parallel, SEED_PRUNE_SUBDIVISION_DEPTH),
        "the rootless pair is pruned"
    );
    let report = project_candidate_pair(
        &PlaneU0,
        &PlaneParallel,
        0,
        PairBox::unit(),
        &[parallel],
        config(),
        &SeamTable::new(),
    )
    .expect_err("the rootless pair must refuse");
    assert_eq!(report.refusal, PairRefusal::SeedUnavailable);
    assert_eq!(report.refusal.code(), "seed_unavailable");
    assert_eq!(report.leaf_census.eliminated, 1);
    assert_eq!(report.leaf_census.seeds_certified, 0);
    assert_eq!(report.leaf_census.seed_unavailable, 1);
    assert_eq!(
        report.leaf_census.isolation_nodes, 1,
        "the rootless leaf is pruned at the first sub-box"
    );
    assert_eq!(
        report.leaf_census.isolation_pruned, 1,
        "the tightened prune work is recorded in the census"
    );
}

// ---------------------------------------------------------------------------
// (e) Determinism across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn tightened_prune_and_isolation_are_deterministic_across_repeated_runs() {
    let leaf = defect_leaf();
    let reduced = reduce_pair(&PlaneU0, &ParabolaZ, leaf).expect("the pair reduces");

    for _ in 0..3 {
        assert_eq!(
            pair_excludes_zero_tightened(&reduced, &leaf, SEED_PRUNE_SUBDIVISION_DEPTH),
            pair_excludes_zero_tightened(&reduced, &leaf, SEED_PRUNE_SUBDIVISION_DEPTH)
        );
    }

    let first = isolate_seed(&reduced, leaf, SeedIsolationConfig::default());
    let second = isolate_seed(&reduced, leaf, SeedIsolationConfig::default());
    assert_eq!(first.certificate, second.certificate);
    assert_eq!(first.domain, second.domain);
    assert_eq!(first.visited, second.visited);
    assert_eq!(first.depth, second.depth);
    assert_eq!(first.pruned, second.pruned);
    assert_eq!(first.phi_hits, second.phi_hits);
    assert_eq!(first.budget_exhausted, second.budget_exhausted);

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
