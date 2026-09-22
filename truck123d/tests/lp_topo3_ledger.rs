//! LP-TOPO-3-LEDGER required suite — the union-find component ledger over the
//! certified face roots the seed stage already produces.
//!
//! The seed stage pays per LEAF; the owner theory revision makes the topology
//! combinatorial over certificates (`k_X = b_X / 2` under the NLT cone
//! premises), so the per-leaf duplicate payment collapses to a union-find over
//! certified face roots. This suite drives that ledger directly (the
//! SIGMA-MIN / TOPO-1 harness-compat pattern: the production wiring is
//! source-pinned, and the device is exercised through its public surface).
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `edge_merge_joins_two_roots_into_one_class` /
//!     `disjoint_arcs_form_disjoint_classes` /
//!     `cycle_class_closes_without_a_new_class` — the union-find unit tests;
//! (b) `completeness_invariant_refuses_a_parity_violation` — the loud typed
//!     refusal on a manufactured parity violation (and the outer-boundary and
//!     shared-interior controls that must NOT refuse);
//! (c) `ledger_on_and_off_are_verdict_identical` — the differential identity on
//!     a multi-leaf fixture;
//! (d) `adjacent_leaves_account_the_shared_arc` — `ledger_accounted > 0` on an
//!     adjacent-leaf fixture and the accountancy identities;
//! (e) `ledger_wiring_is_pinned_in_source` — the production wiring pins.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

#[path = "../src/atlas/characteristic.rs"]
pub mod characteristic;

mod atlas {
    pub use crate::{characteristic, chart_inclusion, contract};

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract` module's `AtlasRefusal` mapping.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
        }
    }
}

use atlas::characteristic::{
    BoundarySeed, Box4, CharacteristicConfig, CharacteristicPair, ComponentLedger, LeafSeedCensus,
    LedgerRefusal, Point4, SeedCensus, SeedFailure, SeedSet, leaf_exclusion, seed_pair,
    seed_pair_over_leaves_with_ledger,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the leaf's private outward-rounded operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

// ---------------------------------------------------------------------------
// The affine rational pair substrate (the LP-W4-CERT-ATLAS fixture).
// ---------------------------------------------------------------------------

/// `P(u,v) = (u, 0, 0.1 - 0.3 v)`, `Q(s,t) = (0.5, 0.3 - s, 0.6 - t)` with
/// constant positive rational weights. The contact curve is `u = 0.5`,
/// `s = 0.3`, `t = 0.3 v + 0.5`; the system is affine, so the certificate is
/// exact and the loop-free prune always fires.
struct WeightedPair;

impl CharacteristicPair for WeightedPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        [u - 0.5, s - 0.3, t - 0.3 * v - 0.5]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        [
            iv_sub(u, deg(0.5)),
            iv_sub(s, deg(0.3)),
            iv_sub(iv_sub(t, iv_mul(deg(0.3), v)), deg(0.5)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(0.0), deg(1.0), deg(0.0)],
            [deg(0.0), deg(-0.3), deg(0.0), deg(1.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.3), deg(0.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(1.0), deg(0.0), deg(0.0)]
    }

    fn weights_interval(&self, _b: &Box4) -> (Interval, Interval) {
        (deg(0.5), deg(0.5))
    }

    fn unit_weight(&self) -> bool {
        false
    }
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// The production-shaped per-leaf attempt: the certified leaf-scale exclusion
/// first, then the seed stage (the `bd_bridge` order).
fn seed_leaf(pair: &WeightedPair, leaf: &Box4) -> Result<SeedSet, SeedFailure> {
    if let Some(excluded) = leaf_exclusion(pair, leaf) {
        return Ok(excluded);
    }
    seed_pair(pair, leaf, config())
}

// ---------------------------------------------------------------------------
// The adjacent-leaf fixture: two leaves that tile `v` and share the `v = 0.5`
// hyperface. The affine contact arc crosses that shared face at `t = 0.65`, so
// the same certified root is emitted by both leaves.
// ---------------------------------------------------------------------------

fn leaf_low_v() -> Box4 {
    [[0.0, 1.0], [0.0, 0.5], [0.0, 1.0], [0.0, 1.0]]
}

fn leaf_high_v() -> Box4 {
    [[0.0, 1.0], [0.5, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

/// Zeros the additive ledger counters of a seed census.
fn zero_seed_census(census: SeedCensus) -> SeedCensus {
    SeedCensus {
        ledger_accounted: 0,
        ledger_vertices: 0,
        ledger_arcs: 0,
        ledger_tentative: 0,
        ledger_unresolved: 0,
        ..census
    }
}

/// Zeros the ledger counters so the ledger-off reference can be compared.
fn zero_ledger_census(census: LeafSeedCensus) -> LeafSeedCensus {
    LeafSeedCensus {
        ledger_classes: 0,
        ledger_parity_violations: 0,
        seeds: zero_seed_census(census.seeds),
        ..census
    }
}

// ---------------------------------------------------------------------------
// Direct ledger construction helpers.
// ---------------------------------------------------------------------------

/// A root seed on `face` of `cell`, with a degenerate domain (the Krawczyk
/// enclosure collapsed to the certified point).
fn root_seed(face: usize, cell: &Box4, point: Point4) -> BoundarySeed {
    let axis = face / 2;
    let side = face % 2;
    let fixed = cell[axis][side];
    let mut domain = [deg(0.0); 4];
    for a in 0..4 {
        domain[a] = deg(if a == axis { fixed } else { point[a] });
    }
    BoundarySeed {
        face,
        point,
        domain,
        edge_corner: false,
    }
}

// ---------------------------------------------------------------------------
// (a) The union-find unit tests.
// ---------------------------------------------------------------------------

#[test]
fn edge_merge_joins_two_roots_into_one_class() {
    let cell: Box4 = [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let mut ledger = ComponentLedger::new();
    // The same face root emitted twice is the SAME vertex (the exact key).
    let p = ledger.add_root(&root_seed(0, &cell, [0.0, 0.2, 0.5, 0.5]), &cell);
    let q = ledger.add_root(&root_seed(0, &cell, [0.0, 0.2, 0.5, 0.5]), &cell);
    assert_eq!(p, q, "the exact root key is the same vertex");
    assert_eq!(ledger.vertex_count(), 1);

    // A well-separated second root on the same face is a distinct vertex.
    let r = ledger.add_root(&root_seed(0, &cell, [0.0, 0.8, 0.5, 0.5]), &cell);
    assert_ne!(p, r, "a distinct root is a distinct vertex");
    assert_eq!(ledger.vertex_count(), 2);

    let accounted = ledger.add_arc(p, r);
    assert!(!accounted, "the first arc populates the class");
    assert_eq!(ledger.arc_count(), 1);
    assert_eq!(ledger.class_count(), 1, "the arc joins the two vertices");
}

#[test]
fn disjoint_arcs_form_disjoint_classes() {
    let cell: Box4 = [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let mut ledger = ComponentLedger::new();
    let p = ledger.add_root(&root_seed(0, &cell, [0.0, 0.2, 0.5, 0.5]), &cell);
    let q = ledger.add_root(&root_seed(0, &cell, [0.0, 0.3, 0.5, 0.5]), &cell);
    let r = ledger.add_root(&root_seed(0, &cell, [0.0, 0.7, 0.5, 0.5]), &cell);
    let s = ledger.add_root(&root_seed(0, &cell, [0.0, 0.8, 0.5, 0.5]), &cell);
    assert_ne!(p, r, "the two arcs have distinct roots");
    assert!(!ledger.add_arc(p, q));
    assert!(!ledger.add_arc(r, s));
    assert_eq!(ledger.class_count(), 2, "two disjoint arcs are two classes");
    assert_eq!(ledger.arc_count(), 2);
}

#[test]
fn cycle_class_closes_without_a_new_class() {
    let cell: Box4 = [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let mut ledger = ComponentLedger::new();
    let p = ledger.add_root(&root_seed(0, &cell, [0.0, 0.2, 0.5, 0.5]), &cell);
    let q = ledger.add_root(&root_seed(0, &cell, [0.0, 0.5, 0.5, 0.5]), &cell);
    let r = ledger.add_root(&root_seed(0, &cell, [0.0, 0.8, 0.5, 0.5]), &cell);
    assert_ne!(p, q);
    assert_ne!(q, r);
    // A 3-cycle in the component graph: the third arc closes the class and
    // introduces no new one (the "cycles need no closing step" property).
    assert!(!ledger.add_arc(p, q));
    assert!(ledger.add_arc(q, r), "the second arc is accounted");
    assert!(ledger.add_arc(r, p), "the closing arc is accounted");
    assert_eq!(ledger.class_count(), 1, "the cycle is one class");
}

#[test]
fn tentative_marking_on_an_unresolved_leaf() {
    let cell: Box4 = [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let mut ledger = ComponentLedger::new();
    let p = ledger.add_root(&root_seed(0, &cell, [0.0, 0.2, 0.5, 0.5]), &cell);
    let q = ledger.add_root(&root_seed(0, &cell, [0.0, 0.8, 0.5, 0.5]), &cell);
    assert!(!ledger.add_arc(p, q));
    assert_eq!(ledger.tentative_classes(), 0);
    ledger.mark_unresolved(&[p]);
    assert_eq!(
        ledger.tentative_classes(),
        1,
        "a class touching an unresolved leaf is tentative"
    );
}

// ---------------------------------------------------------------------------
// (b) The completeness invariant: the loud typed refusal.
// ---------------------------------------------------------------------------

#[test]
fn completeness_invariant_refuses_a_parity_violation() {
    // A leaf whose `u = 0.5` high face carries one interior root. The interior
    // multiplicity of a codim-1 root is two incident leaves; one incident leaf
    // is the manufactured parity violation.
    let cell: Box4 = [[0.0, 0.5], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let mut ledger = ComponentLedger::new();
    let _ = ledger.add_root(&root_seed(1, &cell, [0.5, 0.5, 0.5, 0.5]), &cell);
    match ledger.finish() {
        Err(LedgerRefusal::ParityViolation {
            incident, expected, ..
        }) => {
            assert_eq!(incident, 1);
            assert_eq!(expected, 2);
        }
        other => panic!("the parity violation must refuse loudly: {other:?}"),
    }
    assert_eq!(
        LedgerRefusal::ParityViolation {
            vertex: 0,
            incident: 1,
            expected: 2
        }
        .code(),
        "parity_violation"
    );
}

#[test]
fn completeness_invariant_accepts_an_outer_boundary_root() {
    // The outer-boundary multiplicity of a codim-1 root is one: the same one
    // incident leaf must NOT refuse.
    let cell: Box4 = [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let mut ledger = ComponentLedger::new();
    let _ = ledger.add_root(&root_seed(0, &cell, [0.0, 0.5, 0.5, 0.5]), &cell);
    assert_eq!(
        ledger.finish(),
        Ok(()),
        "an outer-boundary root is exactly one incident leaf"
    );
}

#[test]
fn completeness_invariant_accepts_a_shared_interior_root() {
    // Two incident leaves on the same interior root satisfy the interior
    // multiplicity and must not refuse.
    let low: Box4 = [[0.0, 0.5], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let high: Box4 = [[0.5, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let mut ledger = ComponentLedger::new();
    let a = ledger.add_root(&root_seed(1, &low, [0.5, 0.5, 0.5, 0.5]), &low);
    let b = ledger.add_root(&root_seed(0, &high, [0.5, 0.5, 0.5, 0.5]), &high);
    assert_eq!(a, b, "the shared root is one vertex");
    assert_eq!(ledger.finish(), Ok(()));
}

// ---------------------------------------------------------------------------
// (c) Ledger on vs off: identical verdicts.
// ---------------------------------------------------------------------------

#[test]
fn ledger_on_and_off_are_verdict_identical() {
    let pair = WeightedPair;
    let leaves = [leaf_low_v(), leaf_high_v()];
    let on = seed_pair_over_leaves_with_ledger(&leaves, |leaf| seed_leaf(&pair, leaf), true)
        .expect("the adjacent-leaf pair certifies");
    let off = seed_pair_over_leaves_with_ledger(&leaves, |leaf| seed_leaf(&pair, leaf), false)
        .expect("the ledger-off reference certifies identically");

    assert_eq!(
        on.0.boundary, off.0.boundary,
        "the certified boundary sets are identical"
    );
    assert_eq!(
        on.0.critical, off.0.critical,
        "the certified critical sets are identical"
    );
    assert_eq!(
        zero_seed_census(on.0.census),
        off.0.census,
        "the seed-set census is identical modulo the ledger counters"
    );
    assert_eq!(
        zero_ledger_census(on.1),
        off.1,
        "every landed census field is identical with the ledger on vs off"
    );
    assert_eq!(off.1.seeds.ledger_accounted, 0);
    assert_eq!(off.1.ledger_classes, 0);
}

// ---------------------------------------------------------------------------
// (d) The accounted win and the accountancy identities.
// ---------------------------------------------------------------------------

#[test]
fn adjacent_leaves_account_the_shared_arc() {
    let pair = WeightedPair;
    let leaves = [leaf_low_v(), leaf_high_v()];
    let (_set, census) =
        seed_pair_over_leaves_with_ledger(&leaves, |leaf| seed_leaf(&pair, leaf), true)
            .expect("the adjacent-leaf pair certifies");

    assert_eq!(
        census.seeds.ledger_accounted, 1,
        "the second leaf's arc merges into the populated class: {census:?}"
    );
    assert_eq!(census.seeds.ledger_arcs, 2, "two b=2 arc events");
    assert_eq!(
        census.seeds.ledger_vertices, 3,
        "the shared root is one vertex, so three roots total"
    );
    assert_eq!(census.ledger_classes, 1, "one connected component");
    assert_eq!(
        census.ledger_parity_violations, 0,
        "the completeness invariant holds on the tiling fixture"
    );

    // The landed FACE-MEMO accountancy is unchanged by the ledger.
    assert_eq!(
        census.seeds.face_memo_hits + census.seeds.face_memo_misses,
        census.seeds.faces_solved,
        "hits + misses == faces_solved"
    );
    // The leaf fold reconciles.
    assert_eq!(
        census.seed_leaf_boxes,
        census.seed_leaf_certified + census.seed_leaf_excluded + census.seed_leaf_refused,
        "every consumed leaf ends in exactly one counted state"
    );
}

// ---------------------------------------------------------------------------
// (e) The production wiring pins.
// ---------------------------------------------------------------------------

#[test]
fn ledger_wiring_is_pinned_in_source() {
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "pub struct ComponentLedger",
        "static ACTIVE_COMPONENT_LEDGER",
        "fn install_component_ledger(",
        "fn ledger_observe_leaf(",
        "fn component_ledger_summary(",
        "pub fn seed_pair_over_leaves_with_ledger(",
        "ledger_observe_leaf(cell, &boundary)",
        "census.ledger_accounted = ledger_delta.accounted;",
        "census.ledger_classes = ledger_classes;",
        "target.ledger_accounted += source.ledger_accounted;",
        "pub ledger_accounted: usize",
        "pub ledger_vertices: usize",
        "pub ledger_arcs: usize",
        "pub ledger_classes: usize",
        "pub ledger_parity_violations: usize",
    ] {
        assert!(
            characteristic.contains(present),
            "the ledger wiring `{present}` must exist in characteristic.rs"
        );
    }

    let bridge = include_str!("../src/bd_bridge.rs");
    for present in [
        "pub fn format_ledger_diag(",
        "ledger_diag candidate={candidate} accounted={accounted}",
        "format_ledger_diag(",
        "acc.ledger_accounted += delta.ledger_accounted;",
        "target.ledger_accounted += source.ledger_accounted;",
    ] {
        assert!(
            bridge.contains(present),
            "the ledger wiring `{present}` must exist in bd_bridge.rs"
        );
    }
}
