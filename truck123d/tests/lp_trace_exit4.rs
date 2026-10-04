//! LP-TRACE-EXIT-4 required suite — the cofactor-seed sub-tags, the
//! certified-root tangent fix, and the per-direction `exits_lt_2` attribution.
//!
//! The CENSUS-LOFT-MATCH door histogram on `f1/monocoque` reported
//! `exit_seal_sites: cofactor_tangent_seed=107, exits_lt_2=135,
//! rank_deficient=79` with `trace_exit_seeds=0, trace_exit_unresolved=165`.
//! LP-TRACE-EXIT-3 named the *sites* but the dominant `cofactor_tangent_seed`
//! site still folded three distinct causes (`zero_norm`, `non_finite`,
//! `computation_refused`) into one tag, and the `exits_lt_2` site never said
//! WHICH direction stopped.
//!
//! This packet:
//!
//! (i)   sub-tags the cofactor site and carries the certified-root evaluation
//!       distance on the existing `exit_seal_diag` site string;
//! (ii)  evaluates the cofactor tangent AT the certified root (the
//!       `critical_seed_from_certificate` point) rather than the float
//!       proposal `e4_propose` returned — the certificate's `d^T tau != 0`
//!       rank assertion holds only on the certification box, and a `zero_norm`
//!       AT the certified root is a lying-certificate SOUNDNESS event that
//!       refuses the whole route with the loud typed marker;
//! (iii) records the per-direction termination of the two-direction trace, so
//!       an `exits_lt_2` leaf names the failing direction and why.
//!
//! `characteristic` (through `tangent_tube`) is compiled here directly with
//! `#[path]`, exactly as the LP-TRACE-EXIT-2/3 suites compile their leaves, so
//! the fixtures drive the real tracer. The write set is atlas-only: the frozen
//! Krawczyk chain (`bd_bridge.rs`) is source-pinned unchanged.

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
    Box4, CharacteristicPair, Point4, exit_seal_site_census, record_exit_seal_site,
    reset_exit_seal_site_census, take_exit_seal_sites,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::tangent_tube::{
    CofactorSeedFailure, ContinuationConfig, DirectionTermination, ExitSealReason,
    continue_trace_leaf, continue_trace_leaf_certified, continue_trace_leaf_from_proposal,
};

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
// `s = rank_s` point: a *float proposal* can sit there while the certified root
// does not. This is exactly the site-1 detection defect.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct ProposalPair {
    rank_s: f64,
}

impl ProposalPair {
    fn regular() -> Self {
        ProposalPair { rank_s: f64::NAN }
    }

    fn with_rank_site(rank_s: f64) -> Self {
        ProposalPair { rank_s }
    }
}

fn is_point_box(b: &Box4) -> bool {
    (0..4).all(|k| (b[k][0] - b[k][1]).abs() <= f64::EPSILON)
}

impl CharacteristicPair for ProposalPair {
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

/// The certified root: on the regular contact arc, away from the synthetic rank
/// site.
fn certified_root() -> Point4 {
    [0.5, 0.5, 0.5, 0.5]
}

/// The float proposal: sits exactly on the synthetic `s = 0.3` rank site.
fn float_proposal() -> Point4 {
    [0.5, 0.5, 0.3, 0.5]
}

// ---------------------------------------------------------------------------
// (i) The cofactor sub-tags render and record.
// ---------------------------------------------------------------------------

#[test]
fn cofactor_sub_tags_render_and_record() {
    assert_eq!(CofactorSeedFailure::ZeroNorm.code(), "zero_norm");
    assert_eq!(CofactorSeedFailure::NonFinite.code(), "non_finite");
    assert_eq!(
        CofactorSeedFailure::ComputationRefused.code(),
        "computation_refused"
    );

    reset_exit_seal_site_census();
    record_exit_seal_site("cofactor_tangent_seed:zero_norm:eval_dist=2.000e-1");
    let sites = exit_seal_site_census();
    assert_eq!(
        sites
            .sites
            .get("cofactor_tangent_seed:zero_norm:eval_dist=2.000e-1"),
        Some(&1),
        "the sub-tagged site records on the landed BTreeMap machinery"
    );
    // The landed reason histogram is untouched.
    let mut census = atlas::characteristic::SeedCensus::default();
    census.exit_seal_reasons.record("other");
    assert_eq!(census.exit_seal_reasons.get("other"), 1);
    let _ = take_exit_seal_sites();
    reset_exit_seal_site_census();
}

// ---------------------------------------------------------------------------
// (ii) The certified-root tangent fix seals a formerly-unresolved leaf.
// ---------------------------------------------------------------------------

#[test]
fn certified_root_tangent_seals_the_formerly_unresolved_leaf() {
    let pair = ProposalPair::with_rank_site(0.3);
    let config = continuation();

    // The pre-fix proposal evaluation: the tangent is read at the float
    // proposal, which sits on the rank site (zero_norm), and the leaf is
    // refused with the transport distance it skipped.
    let before = continue_trace_leaf_from_proposal(
        &pair,
        float_proposal(),
        certified_root(),
        &unit(),
        &config,
    );
    assert!(
        before.unresolved,
        "the proposal evaluation refuses: {before:?}"
    );
    assert_eq!(before.site, "cofactor_tangent_seed");
    assert_eq!(before.seed_sub_tag, "zero_norm");
    assert!(
        (before.seed_eval_distance - 0.2).abs() < 1.0e-12,
        "the certified root is 0.2 from the proposal: {:?}",
        before.seed_eval_distance
    );

    // The fix: the tangent is evaluated AT the certified root, which is regular,
    // so the formerly-unresolved die-hard leaf seals both crossings.
    let after = continue_trace_leaf_certified(&pair, certified_root(), &unit(), &config);
    assert!(
        !after.unresolved,
        "the certified-root tangent seals the leaf: {after:?}"
    );
    assert!(
        after.exits.len() >= 2,
        "both leaf-plane crossings seal: {after:?}"
    );
    assert_eq!(after.seed_sub_tag, "", "a sealed leaf carries no sub-tag");
    assert_eq!(
        after.seed_eval_distance, 0.0,
        "the corrected entry evaluates exactly at the certified root"
    );
    assert_eq!(after.soundness, None, "a regular certified root is sound");
    for exit in &after.exits {
        assert!(exit.face < 8, "the exit face is a leaf face: {exit:?}");
    }
}

// ---------------------------------------------------------------------------
// (iii) A lying certificate refuses with the loud typed marker.
// ---------------------------------------------------------------------------

#[test]
fn a_zero_tangent_at_a_certified_root_is_a_loud_soundness_event() {
    let pair = RankTwoPair;
    let outcome = continue_trace_leaf_certified(&pair, certified_root(), &unit(), &continuation());
    assert!(outcome.unresolved, "the route refuses: {outcome:?}");
    assert_eq!(outcome.site, "cofactor_tangent_seed");
    assert_eq!(outcome.seed_sub_tag, "zero_norm");
    assert_eq!(
        outcome.soundness,
        Some("certified_root_cofactor_zero"),
        "a zero cofactor tangent AT the certified root is a soundness event"
    );
    assert!(outcome.exits.is_empty());
}

// ---------------------------------------------------------------------------
// (iv) The site-2 attribution: WHICH direction stopped, and why.
// ---------------------------------------------------------------------------

#[test]
fn exits_lt_2_records_the_per_direction_attribution() {
    let pair = ProposalPair::regular();
    let mut config = continuation();
    // One slab per orientation: neither direction reaches a face, so the branch
    // ordering produces no candidate seal. This is the `exits_lt_2` class.
    config.slab.max_slabs = 1;
    let outcome = continue_trace_leaf(&pair, certified_root(), &unit(), &config);
    assert!(!outcome.unresolved, "no reach crossed a face: {outcome:?}");
    assert!(outcome.exits.is_empty(), "no exit was named: {outcome:?}");
    assert_eq!(outcome.reason, ExitSealReason::OrderingEmpty);
    assert_eq!(
        outcome.direction_terms,
        [DirectionTermination::Budget, DirectionTermination::Budget],
        "both directions terminate on the slab budget: {outcome:?}"
    );
    assert_eq!(outcome.direction_exits, [0, 0]);
    assert_eq!(
        outcome.direction_summary(),
        "d0:+:budget,d1:-:budget",
        "the attribution rendering is order-stable"
    );

    // A traced direction that reaches a face records its sealed termination.
    let sealed = continue_trace_leaf_certified(&pair, certified_root(), &unit(), &continuation());
    assert!(!sealed.unresolved);
    assert_eq!(
        sealed.direction_terms,
        [DirectionTermination::Sealed, DirectionTermination::Sealed]
    );
    assert_eq!(sealed.direction_exits, [1, 1]);
    assert_eq!(sealed.direction_summary(), "d0:+:sealed,d1:-:sealed");
}

// ---------------------------------------------------------------------------
// (v) Unarmed byte-identity and determinism.
// ---------------------------------------------------------------------------

#[test]
fn unarmed_census_and_site_census_are_untouched() {
    reset_exit_seal_site_census();
    assert!(
        exit_seal_site_census().sites.is_empty(),
        "the site census defaults empty"
    );
    let left = atlas::characteristic::SeedCensus::default();
    let right = atlas::characteristic::SeedCensus::default();
    assert_eq!(left, right, "two unarmed seed censuses are equal");
    assert!(left.exit_seal_reasons.is_empty());

    // A regular sealed trace carries no sub-tag, no site and no reason.
    let outcome = continue_trace_leaf_certified(
        &ProposalPair::regular(),
        certified_root(),
        &unit(),
        &continuation(),
    );
    assert_eq!(outcome.reason.code(), "", "a sealed trace has no reason");
    assert_eq!(outcome.site, "", "a sealed trace has no site tag");
    assert_eq!(outcome.seed_sub_tag, "");
    assert_eq!(outcome.soundness, None);
}

#[test]
fn lp_trace_exit4_attribution_is_deterministic() {
    let pair = ProposalPair::with_rank_site(0.3);
    let first = continue_trace_leaf_from_proposal(
        &pair,
        float_proposal(),
        certified_root(),
        &unit(),
        &continuation(),
    );
    let second = continue_trace_leaf_from_proposal(
        &pair,
        float_proposal(),
        certified_root(),
        &unit(),
        &continuation(),
    );
    assert_eq!(first, second, "identical input gives identical outcomes");
    assert_eq!(format!("{first:?}"), format!("{second:?}"));

    let a = continue_trace_leaf_certified(&pair, certified_root(), &unit(), &continuation());
    let b = continue_trace_leaf_certified(&pair, certified_root(), &unit(), &continuation());
    assert_eq!(a, b);
    assert_eq!(a.direction_summary(), b.direction_summary());
}

// ---------------------------------------------------------------------------
// (vi) The atlas-only write set: bd_bridge.rs (the frozen Krawczyk chain) is
// untouched.
// ---------------------------------------------------------------------------

#[test]
fn bd_bridge_is_untouched_by_the_atlas_only_write_set() {
    let bridge = include_str!("../src/bd_bridge.rs");
    assert!(
        !bridge.contains("LP-TRACE-EXIT-4"),
        "the frozen Krawczyk chain must not carry this packet"
    );
    assert!(
        bridge.contains("take_exit_seal_sites()"),
        "the landed door site mirror must still drain the thread-local census"
    );
    assert!(
        bridge.contains("exit_seal_sites"),
        "the landed door histogram is unchanged"
    );
    assert!(
        !bridge.contains("cofactor_tangent_seed:zero_norm"),
        "the new sub-tag is an atlas-only string, never mirrored into bd_bridge"
    );

    let tangent = include_str!("../src/atlas/tangent_tube.rs");
    for present in [
        "pub enum CofactorSeedFailure",
        "\"zero_norm\"",
        "\"non_finite\"",
        "\"computation_refused\"",
        "pub fn continue_trace_leaf_certified",
        "pub enum DirectionTermination",
        "pub fn direction_summary",
    ] {
        assert!(
            tangent.contains(present),
            "the atlas sub-tag machinery `{present}` must be present"
        );
    }

    let characteristic = include_str!("../src/atlas/characteristic.rs");
    assert!(
        characteristic.contains("continue_trace_leaf_certified"),
        "the route must evaluate the tangent at the certified root"
    );
    assert!(
        characteristic.contains("exits_lt_2:{}"),
        "the route must render the per-direction `exits_lt_2` attribution"
    );
}
