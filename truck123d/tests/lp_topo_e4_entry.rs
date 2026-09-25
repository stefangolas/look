//! TOPO-E4-ENTRY required suite — the e4 proposal arm is reached from BOTH
//! entries into the shared per-direction dovetail.
//!
//! The E4-FLOATARM falsifying comparison (loop/results/TOPO-E4-FLOATARM-ACCEPT.json)
//! recorded the proposal arm revived on the gate-bypass class 89/119 only, with
//! the R-leaf pairs 105/147/108/144 showing zero proposals. This packet wires
//! the two entries into one shared proposal site
//! (`characteristic::solve_direction_inner`, whose float arm is
//! `characteristic::e4_propose`) and attributes the proposals by entry:
//!
//! * the gate-bypass entry is the whole-cell `interior_critical_seeds`;
//! * the R-leaf entry is `interior_critical_seeds_over_domain`, the gate's
//!   Residual leaves under the canonical C1 direction order.
//!
//! The synthetic `E4ProbePair` answers the E4 route with an exact linear cleared
//! map and has a deliberately singular landed evaluator square Jacobian, so the
//! landed `polish` cannot propose and the shared site falls through to
//! `e4_propose` — exactly the production defect shape (PROBE-2 D1/D5). The
//! certified interval path is never consulted by the proposal (choose-then-
//! verify, spec §0.2); the Krawczyk acceptance is untouched.
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! LP-GATE-1 / LP-E4-FLOATARM suites compile their leaves.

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

#[path = "../src/atlas/characteristic.rs"]
pub mod atlas_characteristic;

mod atlas {
    pub use crate::atlas_characteristic as characteristic;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary (the
    /// LP-GATE-1 harness precedent), sufficient for the symbols the contract
    /// leaf pulls in.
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
    Box4, CharacteristicConfig, CharacteristicPair, DovetailDomain, E4Entry, NodeKey, Point4,
    e4_entry_proposals, interior_critical_seeds, interior_critical_seeds_over_domain,
    reset_e4_entry_census, with_e4_entry,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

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
// The synthetic E4-answering pair.
// ---------------------------------------------------------------------------

/// `G(x) = (u - 1/2, v - 1/2, s - 1/2)` with a constant, full-rank gradient.
/// The landed evaluator exposes the SAME point residual but a square Jacobian
/// whose `psi_a` row is identically zero (zero Hessian over a constant
/// Jacobian), so the landed `polish` is singular and proposes nothing. The E4
/// route carries its own exact cleared gradient, so the shared site's
/// `e4_propose` is the only arm that can propose — the production evaluator
/// defect shape, reproduced synthetically.
#[derive(Clone, Copy)]
struct E4ProbePair {
    /// When false the E4 route answers `None`, leaving the pair fully on the
    /// landed evaluator route (the regression control).
    e4: bool,
}

impl CharacteristicPair for E4ProbePair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        [point[0] - 0.5, point[1] - 0.5, point[2] - 0.5]
    }

    fn residual_interval(&self, box_: &Box4) -> [Interval; 3] {
        [
            iv_sub(box_[0], deg(0.5)),
            iv_sub(box_[1], deg(0.5)),
            iv_sub(box_[2], deg(0.5)),
        ]
    }

    fn jacobian(&self, _box_: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(0.0), deg(1.0), deg(0.0)],
        ]
    }

    fn hessian(&self, _box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn e4_residual(&self, point: Point4) -> Option<[f64; 3]> {
        if self.e4 {
            Some([point[0] - 0.5, point[1] - 0.5, point[2] - 0.5])
        } else {
            None
        }
    }

    fn e4_gradient(&self, _point: Point4) -> Option<[[f64; 4]; 3]> {
        if self.e4 {
            Some([
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ])
        } else {
            None
        }
    }
}

fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// The R-leaf dovetail domain: one Residual leaf at the unit cell (the gate's
/// `dovetail_domain` output on a single unfinished node).
fn single_leaf_domain() -> DovetailDomain {
    DovetailDomain {
        leaves: vec![(NodeKey::root(), unit())],
        retired: 0,
        retired_nodes: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// (a) The R-leaf entry reaches the shared E4 proposal site.
// ---------------------------------------------------------------------------

#[test]
fn rleaf_entry_reaches_the_shared_e4_proposal_site() {
    let pair = E4ProbePair { e4: true };
    reset_e4_entry_census();
    let outcome = interior_critical_seeds_over_domain(&pair, &single_leaf_domain(), config());
    let (bypass, rleaf) = e4_entry_proposals();
    assert!(
        rleaf > 0,
        "the R-leaf entry must reach the shared e4 proposal site: \
         outcome={outcome:?} entries=(bypass={bypass}, rleaf={rleaf})"
    );
    assert_eq!(
        bypass, 0,
        "the R-leaf entry must attribute its proposals to the rleaf bucket"
    );
    // At least one direction must actually have consulted the proposal arm.
    assert!(
        outcome.directions_tried > 0,
        "the R-leaf dovetail must run its canonical direction order: {outcome:?}"
    );
}

// ---------------------------------------------------------------------------
// (b) The gate-bypass entry reaches the same shared site.
// ---------------------------------------------------------------------------

#[test]
fn bypass_entry_reaches_the_shared_e4_proposal_site() {
    let pair = E4ProbePair { e4: true };
    reset_e4_entry_census();
    let _ = interior_critical_seeds(&pair, &unit(), config());
    let (bypass, rleaf) = e4_entry_proposals();
    assert!(
        bypass > 0,
        "the gate-bypass entry must reach the shared e4 proposal site: \
         entries=(bypass={bypass}, rleaf={rleaf})"
    );
    assert_eq!(
        rleaf, 0,
        "the bypass entry must attribute its proposals to the bypass bucket"
    );
}

// ---------------------------------------------------------------------------
// (c) Both entries propose identically at the shared site.
// ---------------------------------------------------------------------------

#[test]
fn both_entries_propose_identically() {
    let pair = E4ProbePair { e4: true };
    let bypass = interior_critical_seeds(&pair, &unit(), config());
    let rleaf = interior_critical_seeds_over_domain(&pair, &single_leaf_domain(), config());
    // On a single-leaf domain the two entries must run the identical dovetail:
    // same iteration constants, same acceptance thresholds, same C1 direction
    // order, and therefore the same recorded outcome.
    assert_eq!(
        bypass, rleaf,
        "the two entries must propose and certify identically at the shared site"
    );
}

// ---------------------------------------------------------------------------
// (d) Regression: a pair with no E4 route charges no entry bucket.
// ---------------------------------------------------------------------------

#[test]
fn pair_without_e4_route_charges_no_entry_bucket() {
    let pair = E4ProbePair { e4: false };
    reset_e4_entry_census();
    let _ = interior_critical_seeds(&pair, &unit(), config());
    let _ = interior_critical_seeds_over_domain(&pair, &single_leaf_domain(), config());
    assert_eq!(
        e4_entry_proposals(),
        (0, 0),
        "a pair that does not answer the E4 route must add nothing to either bucket"
    );
}

// ---------------------------------------------------------------------------
// (e) The entry tag is scoped and restored.
// ---------------------------------------------------------------------------

#[test]
fn entry_tag_is_scoped_and_restored() {
    let pair = E4ProbePair { e4: true };
    reset_e4_entry_census();
    // Tag as RLeaf for a purely cosmetic scope, then leave it.
    with_e4_entry(E4Entry::RLeaf, || {});
    // A subsequent whole-cell solve must still land in the bypass bucket: the
    // enclosing tag was restored to the default.
    let _ = interior_critical_seeds(&pair, &unit(), config());
    let (bypass, rleaf) = e4_entry_proposals();
    assert!(
        bypass > 0 && rleaf == 0,
        "the entry tag must be restored after a scoped override: ({bypass}, {rleaf})"
    );
}
