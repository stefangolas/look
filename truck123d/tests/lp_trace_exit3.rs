//! LP-TRACE-EXIT-3 required suite — the per-site attribution of the trace-exit
//! route's unresolved `Other` class and the rank-deficiency detection fix.
//!
//! The LP-TRACE-EXIT-CENSUS on `f1/monocoque` reported
//! `exit_seal_reasons: ordering_empty=13, other=152` with `trace_exit_seeds=0`.
//! LP-TRACE-EXIT-2 named the *reasons* but not the *sites*, so the dominant
//! `Other` bucket (152/165) could not be attributed. This packet mirrors the
//! per-site tags into a thread-local census (the landed `EnvelopeCensus`
//! sites-map pattern, keeping [`SeedCensus`] `Copy`), records them at every
//! unresolved increment, folds them into the door counters, and fixes the
//! in-scope `rank_deficient` detection artifact: a rank-deficient predictor was
//! treated as a dead end instead of a step to shrink, so a regular crossing
//! whose predictor left the manifold was mis-named.
//!
//! `characteristic` (through `tangent_tube`) is compiled here directly with
//! `#[path]`, exactly as the LP-TRACE-EXIT-2 / LP-H7-RENDER-1 suites compile
//! their leaves, so the fixtures drive the real tracer.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (i)   the per-site histogram records, merges and drains;
//! (ii)  the rendered dump path names the dominant site (source-pinned);
//! (iii) the attributed fixture's site class is the exact tag;
//! (iv)  the in-scope rank-deficiency fix seals a formerly-unresolved die-hard;
//! (v)   unarmed byte-identity (the thread-local defaults empty);
//! (vi)  determinism.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_tangent_tube as tangent_tube;
    pub use crate::atlas_tangent_tube::characteristic;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient for
    /// the symbols the contract leaf pulls in.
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

use atlas::characteristic::{
    Box4, CharacteristicPair, Point4, SeedCensus, exit_seal_site_census, record_exit_seal_site,
    reset_exit_seal_site_census, take_exit_seal_sites,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::tangent_tube::{ContinuationConfig, continue_trace_leaf, continue_trace_leaf_legacy};

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers (mirrors of the leaf's private operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

// ---------------------------------------------------------------------------
// The synthetic evaluator: `F = (u - 0.5, v - 0.5, t - 0.5)`. The contact curve
// is the `s`-axis at `u = v = t = 0.5`, and the tangent at every regular point
// is `(0, 0, 1, 0)`. The point Jacobian is reported rank-2 at the one exact
// `s = rank_s` point, the synthetic detection artifact: the geometry is
// regular, but a full step whose predictor lands there is mis-named
// `RankDeficient`.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct SitePair {
    rank_s: f64,
}

impl SitePair {
    fn regular() -> Self {
        SitePair { rank_s: f64::NAN }
    }

    fn with_rank_site(rank_s: f64) -> Self {
        SitePair { rank_s }
    }
}

fn is_point_box(b: &Box4) -> bool {
    (0..4).all(|k| (b[k][0] - b[k][1]).abs() <= f64::EPSILON)
}

impl CharacteristicPair for SitePair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        [point[0] - 0.5, point[1] - 0.5, point[3] - 0.5]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [
            iv_sub(b[0], deg(0.5)),
            iv_sub(b[1], deg(0.5)),
            iv_sub(b[3], deg(0.5)),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let s_mid = 0.5 * (b[2][0] + b[2][1]);
        if is_point_box(b) && (s_mid - self.rank_s).abs() < 1.0e-9 {
            return [
                [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
                [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
                [deg(0.0), deg(0.0), deg(0.0), deg(0.0)],
            ];
        }
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(0.0), deg(0.0), deg(1.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }
}

/// An everywhere-rank-2 pair: the cofactor tangent vanishes at every point
/// (`F = 0`, `DF = 0`), the pure geometry degeneracy.
#[derive(Clone, Copy)]
struct RankTwoPair;

impl CharacteristicPair for RankTwoPair {
    fn residual(&self, _point: Point4) -> [f64; 3] {
        [0.0; 3]
    }

    fn residual_interval(&self, _b: &Box4) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [[deg(0.0); 4]; 3]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }
}

fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

fn continuation() -> ContinuationConfig {
    ContinuationConfig::default()
}

/// The die-hard seed: the first `+` step's predictor lands exactly on the
/// synthetic `s = 0.3` rank site (`0.175 + 0.5 * 0.25 = 0.3`).
fn die_hard_seed() -> Point4 {
    [0.5, 0.5, 0.175, 0.5]
}

// ---------------------------------------------------------------------------
// (i) The per-site histogram records, merges and drains.
// ---------------------------------------------------------------------------

#[test]
fn exit_seal_site_histogram_records_merges_and_drains() {
    reset_exit_seal_site_census();
    assert!(
        exit_seal_site_census().sites.is_empty(),
        "the unarmed site census is empty"
    );

    record_exit_seal_site("rank_deficient");
    record_exit_seal_site("rank_deficient");
    record_exit_seal_site("cofactor_tangent_seed");

    let snapshot = exit_seal_site_census();
    assert_eq!(snapshot.sites.get("rank_deficient"), Some(&2));
    assert_eq!(snapshot.sites.get("cofactor_tangent_seed"), Some(&1));
    assert_eq!(snapshot.sites.get("e4_propose_failed"), None);

    // The reason histogram (LP-TRACE-EXIT-2) stays the landed `Copy` shape.
    let mut census = SeedCensus::default();
    census.exit_seal_reasons.record("other");
    assert_eq!(census.exit_seal_reasons.get("other"), 1);
    assert!(!census.exit_seal_reasons.is_empty());

    // Draining is componentwise and resets the thread-local.
    let drained = take_exit_seal_sites();
    assert_eq!(drained.get("rank_deficient"), Some(&2));
    assert_eq!(drained.get("cofactor_tangent_seed"), Some(&1));
    assert!(
        exit_seal_site_census().sites.is_empty(),
        "the drain resets the census"
    );
}

// ---------------------------------------------------------------------------
// (ii) The rendered dump path names the dominant site (source-pinned).
// ---------------------------------------------------------------------------

#[test]
fn exit_seal_sites_are_wired_into_the_door_and_dump_path() {
    let bridge = include_str!("../src/bd_bridge.rs");
    assert!(
        bridge.contains("fn format_exit_seal_diag("),
        "the per-pair `exit_seal_diag` renderer must exist"
    );
    assert!(
        bridge.contains("pub exit_seal_sites: std::collections::BTreeMap"),
        "the door census must carry the mirrored per-site histogram"
    );
    assert!(
        bridge.contains("fn format_exit_seal_sites"),
        "the door must render the per-site histogram"
    );
    assert!(
        bridge.contains("take_exit_seal_sites()"),
        "the door must drain and mirror the thread-local site census"
    );
    assert!(
        bridge.contains("*acc.exit_seal_sites.entry(site).or_insert(0) += count"),
        "the door merge must fold the per-site histogram additively"
    );
    let projection = bridge
        .lines()
        .find(|line| line.contains("trace_projection candidate_pairs="))
        .expect("the trace_projection format string must be present");
    assert!(
        projection.contains("exit_seal_sites={}"),
        "trace_projection must render the mirrored per-site histogram"
    );

    let characteristic = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "pub struct ExitSealSiteCensus",
        "sites: std::collections::BTreeMap<String, u64>",
        "pub fn record_exit_seal_site",
        "pub fn take_exit_seal_sites",
        "record_exit_seal_site(site)",
    ] {
        assert!(
            characteristic.contains(present),
            "the site-census instrumentation `{present}` must be present"
        );
    }

    let tangent = include_str!("../src/atlas/tangent_tube.rs");
    for present in [
        "cofactor_tangent_seed",
        "cofactor_tangent_anchor",
        "rank_deficient",
        "bisect_exit_in",
    ] {
        assert!(
            tangent.contains(present),
            "the site tag `{present}` must be present"
        );
    }
}

// ---------------------------------------------------------------------------
// (iii) The attributed fixture's site class is the exact tag.
// ---------------------------------------------------------------------------

#[test]
fn rank_two_fixture_is_attributed_to_the_cofactor_tangent_seed_site() {
    let pair = RankTwoPair;
    let outcome = continue_trace_leaf(&pair, [0.5, 0.5, 0.5, 0.5], &unit(), &continuation());
    assert!(
        outcome.unresolved,
        "the rank-2 seed cannot trace: {outcome:?}"
    );
    assert!(outcome.exits.is_empty());
    assert_eq!(
        outcome.reason.code(),
        "other",
        "the rank-2 seed is the `other` class: {outcome:?}"
    );
    assert_eq!(
        outcome.site, "cofactor_tangent_seed",
        "the site is the exact tag: {outcome:?}"
    );
}

// ---------------------------------------------------------------------------
// (iv) The in-scope fix: the formerly-unresolved die-hard leaf seals.
// ---------------------------------------------------------------------------

#[test]
fn rank_deficient_predictor_no_longer_aborts_the_trace() {
    let pair = SitePair::with_rank_site(0.3);
    let seed = die_hard_seed();
    let config = continuation();

    // A regular pair with the same geometry seals both crossings; the ONLY
    // difference is the synthetic point where the Jacobian is reported rank-2.
    let regular = SitePair::regular();
    let sealed = continue_trace_leaf(&regular, seed, &unit(), &config);
    assert!(
        !sealed.unresolved && sealed.exits.len() >= 2,
        "the regular control seals: {sealed:?}"
    );

    // The landed detector aborted on the rank-deficient predictor.
    let legacy = continue_trace_leaf_legacy(&pair, seed, &unit(), &config);
    assert!(
        legacy.exits.len() < 2,
        "the pre-fix detector leaves the die-hard unresolved: {legacy:?}"
    );
    assert!(
        legacy.unresolved,
        "the pre-fix detector refuses the die-hard: {legacy:?}"
    );

    // The fixed detector shrinks past the rank-deficient predictor and seals.
    let fixed = continue_trace_leaf(&pair, seed, &unit(), &config);
    assert!(
        !fixed.unresolved,
        "the fixed detector seals the die-hard: {fixed:?}"
    );
    assert!(
        fixed.exits.len() >= 2,
        "the fixed detector names both crossings: {fixed:?}"
    );
    let orders: Vec<usize> = fixed.exits.iter().map(|exit| exit.order).collect();
    for exit in &fixed.exits {
        assert!(exit.face < 8, "the exit face is a leaf face: {exit:?}");
        for axis in 0..4 {
            assert!(
                exit.domain[axis][1] >= exit.domain[axis][0],
                "the enclosure is a proper interval: {exit:?}"
            );
        }
    }
    assert!(
        orders.windows(2).all(|pair| pair[0] != pair[1]),
        "the exits carry distinct branch orderings: {orders:?}"
    );
}

// ---------------------------------------------------------------------------
// (v) Unarmed byte-identity.
// ---------------------------------------------------------------------------

#[test]
fn unarmed_site_census_is_empty_and_the_seed_census_is_copy_identical() {
    reset_exit_seal_site_census();
    assert!(
        exit_seal_site_census().sites.is_empty(),
        "the new site census defaults empty"
    );

    let left = SeedCensus::default();
    let right = SeedCensus::default();
    assert_eq!(left, right, "two unarmed seed censuses are equal");
    assert!(
        left.exit_seal_reasons.is_empty(),
        "the landed reason histogram defaults empty"
    );

    // A regular trace carries no site tag and no unresolved reason.
    let outcome = continue_trace_leaf(
        &SitePair::regular(),
        die_hard_seed(),
        &unit(),
        &continuation(),
    );
    assert_eq!(outcome.reason.code(), "", "a sealed trace has no reason");
    assert_eq!(outcome.site, "", "a sealed trace has no site tag");
}

// ---------------------------------------------------------------------------
// (vi) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn exit_seal_site_attribution_is_deterministic() {
    let pair = SitePair::with_rank_site(0.3);
    let seed = die_hard_seed();
    let first = continue_trace_leaf(&pair, seed, &unit(), &continuation());
    let second = continue_trace_leaf(&pair, seed, &unit(), &continuation());
    assert_eq!(first, second, "identical input gives identical outcomes");
    assert_eq!(format!("{:?}", first), format!("{:?}", second));

    reset_exit_seal_site_census();
    record_exit_seal_site("rank_deficient");
    let a = exit_seal_site_census();
    reset_exit_seal_site_census();
    record_exit_seal_site("rank_deficient");
    let b = exit_seal_site_census();
    assert_eq!(a, b, "the site census is order-stable and deterministic");
}
