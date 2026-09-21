//! LP-W3-FACE-MEMO required suite — per-pair shared-face memoization across
//! adjacent leaves.
//!
//! Wave III.3. Adjacent broad-phase leaves of one candidate pair meet along a
//! codimension-1 hyperface: the same face system (same pair, fixed axis, fixed
//! coordinate and free box) is solved once per leaf even though its inputs are
//! bitwise identical. The per-pair [`FaceMemo`] stores each face solve keyed by
//! exactly those inputs and the second consumer replays it. The reuse is sound
//! because [`solve_face_counted`] is a pure function of the key.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the characteristic leaf directly with `#[path]` under an `atlas`
//! alias (the LP-W3-A3-ABSENCE / LP-W3-CONTRACTION precedent) and source-pins
//! the production mirror/merge/trace wiring.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `adjacent_leaves_share_a_hyperface_and_hit_the_memo` — the restructure
//!     premise: adjacent leaves sharing a hyperface achieve hits > 0;
//! (b) `memo_replay_is_identical_to_the_pre_packet_path` — verdicts and census
//!     totals identical except the new hit/miss counters;
//! (c) `memo_counters_are_additive_over_leaves` — the counters are additive
//!     through the leaf fold;
//! (d) `replayed_faces_reconcile_the_leaf_accounting` — every face counted once
//!     per consuming leaf, `hits + misses == faces_solved`, and the leaf
//!     accounting totals still reconcile;
//! (e) `memo_key_is_the_exact_hyperface` — a differing free box is a miss;
//! (f) source pinning of the production wiring and trace visibility.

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
    Box4, CharacteristicConfig, CharacteristicPair, LeafSeedCensus, Point4, SeedCensus, SeedSet,
    seed_pair, seed_pair_over_leaves,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the leaf's private outward-rounded operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_add(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

fn jacobian3x4(rows: [[f64; 4]; 3]) -> [[Interval; 4]; 3] {
    rows.map(|row| row.map(deg))
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

fn unit_box() -> Box4 {
    [[0.0, 1.0]; 4]
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// `F(u,v,s,t) = P(u,v) - Q(s,t)` with `P(u,v) = (u, v, u + v - 1)` and
/// `Q(s,t) = (s, t, 1 - s - t)`. The contact curve is `u = s`, `v = t`,
/// `u + v = 1`: the line `(u, 1 - u, u, 1 - u)`, whose tangent `(1, -1, 1, -1)`
/// has every component nonzero, so it crosses all eight codimension-1 faces
/// transversally. Every face free `3 x 3` minor is the constant `2`, so no face
/// refuses `boundary_nontransverse`.
struct CrossPair;

impl CharacteristicPair for CrossPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        [u - s, v - t, u + v + s + t - 2.0]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        [
            iv_sub(u, s),
            iv_sub(v, t),
            iv_sub(iv_add(iv_add(u, v), iv_add(s, t)), deg(2.0)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        jacobian3x4([
            [1.0, 0.0, -1.0, 0.0],
            [0.0, 1.0, 0.0, -1.0],
            [1.0, 1.0, 1.0, 1.0],
        ])
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(-1.0), deg(-1.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(1.0), deg(1.0), deg(1.0)]
    }
}

/// The low-`u` leaf: `u in [0, 1/2]`.
fn low_leaf() -> Box4 {
    [[0.0, 0.5], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

/// The high-`u` leaf: `u in [1/2, 1]`. It shares the `u = 1/2` hyperface with
/// [`low_leaf`] (same free `(v, s, t)` box), so that face solve is reused.
fn high_leaf() -> Box4 {
    [[0.5, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

/// A leaf that meets [`low_leaf`] at `u = 1/2` but with a DIFFERENT free box
/// (`v in [1/2, 1]`): the fixed coordinate agrees, the hyperface does not.
fn diagonal_leaf() -> Box4 {
    [[0.5, 1.0], [0.5, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

/// Zeros the new memo counters of a leaf census so the pre-packet totals can be
/// compared.
fn zero_memo_census(mut census: SeedCensus) -> SeedCensus {
    census.face_memo_hits = 0;
    census.face_memo_misses = 0;
    census
}

fn memo_run(pair: &CrossPair, leaves: &[Box4]) -> (SeedSet, LeafSeedCensus) {
    seed_pair_over_leaves(leaves, |leaf| seed_pair(pair, leaf, config()))
        .expect("the memoized leaf-domain seed certifies")
}

fn memo_census(pair: &CrossPair, leaves: &[Box4]) -> LeafSeedCensus {
    match seed_pair_over_leaves(leaves, |leaf| seed_pair(pair, leaf, config())) {
        Ok((_, census)) => census,
        Err(failure) => failure.census,
    }
}

// ---------------------------------------------------------------------------
// (a) Adjacent leaves sharing a hyperface hit the memo.
// ---------------------------------------------------------------------------

#[test]
fn adjacent_leaves_share_a_hyperface_and_hit_the_memo() {
    let pair = CrossPair;
    let leaves = [low_leaf(), high_leaf()];
    let (_set, census) = memo_run(&pair, &leaves);

    assert!(
        census.seeds.face_memo_hits > 0,
        "adjacent leaves sharing the u = 1/2 hyperface must reuse its solve: {census:?}"
    );
    assert!(
        census.seeds.face_memo_misses > 0,
        "the first consumer of every face is a miss: {census:?}"
    );
    assert_eq!(
        census.seeds.face_memo_hits + census.seeds.face_memo_misses,
        census.seeds.faces_solved,
        "every face solve is either a hit or a miss"
    );
    assert_eq!(census.seed_leaf_boxes, 2);
}

// ---------------------------------------------------------------------------
// (b) Replay changes nothing but the memo counters.
// ---------------------------------------------------------------------------

/// The componentwise sum of two seed censuses (the leaf-fold arithmetic,
/// mirrored so the test can build the pre-packet total without the memo).
fn add_census(mut acc: SeedCensus, next: &SeedCensus) -> SeedCensus {
    acc.faces_solved += next.faces_solved;
    acc.boundary_seeds += next.boundary_seeds;
    acc.edge_corner_admitted += next.edge_corner_admitted;
    acc.boundary_nontransverse += next.boundary_nontransverse;
    acc.cells_loop_free_pruned += next.cells_loop_free_pruned;
    acc.directions_tried += next.directions_tried;
    acc.critical_seed_boxes_expanded += next.critical_seed_boxes_expanded;
    acc.critical_seed_boxes_minors += next.critical_seed_boxes_minors;
    acc.critical_seeds += next.critical_seeds;
    acc.rank_floor_witnesses += next.rank_floor_witnesses;
    acc.leaf_excluded_certified += next.leaf_excluded_certified;
    acc.face_newton_proposals += next.face_newton_proposals;
    acc.face_newton_converged += next.face_newton_converged;
    acc.face_newton_containment_failed += next.face_newton_containment_failed;
    acc.face_interval_nodes += next.face_interval_nodes;
    acc.face_interval_capped += next.face_interval_capped;
    acc.regularity_consults += next.regularity_consults;
    acc.regularity_certified += next.regularity_certified;
    acc.face_nodes_pruned_certified += next.face_nodes_pruned_certified;
    acc.face_nodes_dropped_at_floor += next.face_nodes_dropped_at_floor;
    acc.nlt_consults += next.nlt_consults;
    acc.nlt_passed += next.nlt_passed;
    acc.boundary_roots_certified += next.boundary_roots_certified;
    acc.a3_absence_exits += next.a3_absence_exits;
    acc.contraction_steps += next.contraction_steps;
    acc.contraction_excluded += next.contraction_excluded;
    acc.contraction_tightened += next.contraction_tightened;
    acc.face_memo_hits += next.face_memo_hits;
    acc.face_memo_misses += next.face_memo_misses;
    acc
}

#[test]
fn memo_replay_is_identical_to_the_pre_packet_path() {
    let pair = CrossPair;
    let leaves = [low_leaf(), high_leaf()];
    let (set, census) = memo_run(&pair, &leaves);
    assert!(
        census.seeds.face_memo_hits > 0,
        "the memoized run must actually reuse a face"
    );

    // The pre-packet reference: each leaf solved independently, with no memo
    // installed, so every face is computed.
    let low = seed_pair(&pair, &leaves[0], config()).expect("the low leaf certifies");
    let high = seed_pair(&pair, &leaves[1], config()).expect("the high leaf certifies");
    assert_eq!(low.census.face_memo_hits, 0);
    assert_eq!(high.census.face_memo_hits, 0);

    let mut expected_boundary = low.boundary.clone();
    expected_boundary.extend(high.boundary.clone());
    let mut expected_critical = low.critical.clone();
    expected_critical.extend(high.critical.clone());
    assert_eq!(
        set.boundary, expected_boundary,
        "the replayed boundary seeds are identical to the pre-packet path"
    );
    assert_eq!(
        set.critical, expected_critical,
        "the replayed critical seeds are identical to the pre-packet path"
    );

    let expected = add_census(add_census(SeedCensus::default(), &low.census), &high.census);
    assert_eq!(
        zero_memo_census(census.seeds),
        expected,
        "the census totals are identical to the pre-packet path except the memo counters"
    );
}

// ---------------------------------------------------------------------------
// (c) The memo counters are additive through the leaf fold.
// ---------------------------------------------------------------------------

fn empty_set(hits: usize, misses: usize) -> SeedSet {
    SeedSet {
        boundary: Vec::new(),
        critical: Vec::new(),
        census: SeedCensus {
            face_memo_hits: hits,
            face_memo_misses: misses,
            leaf_excluded_certified: 1,
            ..SeedCensus::default()
        },
    }
}

#[test]
fn memo_counters_are_additive_over_leaves() {
    let leaves = [unit_box(), unit_box(), unit_box()];
    let mut plan = [(1usize, 2usize), (3, 4), (5, 6)].into_iter();
    let failure = seed_pair_over_leaves(&leaves, |_leaf| {
        let (hits, misses) = plan.next().expect("one plan entry per leaf");
        Ok(empty_set(hits, misses))
    })
    .expect_err("all-certified-empty leaves resolve as no-curve");
    assert_eq!(failure.census.seed_leaf_boxes, 3);
    assert_eq!(
        failure.census.seeds.face_memo_hits, 9,
        "the hits must sum across the leaves"
    );
    assert_eq!(failure.census.seeds.face_memo_misses, 12);
}

// ---------------------------------------------------------------------------
// (d) The leaf accounting reconciles with replayed faces.
// ---------------------------------------------------------------------------

#[test]
fn replayed_faces_reconcile_the_leaf_accounting() {
    let pair = CrossPair;
    let leaves = [low_leaf(), high_leaf()];
    let baseline = seed_pair_over_leaves(&leaves, |leaf| seed_pair(&pair, leaf, config()))
        .expect("the baseline path certifies");
    let (_set, census) = memo_run(&pair, &leaves);

    assert_eq!(
        census.seed_leaf_boxes,
        census.seed_leaf_certified + census.seed_leaf_excluded + census.seed_leaf_refused,
        "every consumed leaf ends in exactly one counted state"
    );
    assert_eq!(
        census.seeds.face_memo_hits + census.seeds.face_memo_misses,
        census.seeds.faces_solved,
        "a replayed face still counts once per consuming leaf"
    );
    assert_eq!(
        census.seeds.faces_solved, baseline.1.seeds.faces_solved,
        "reuse never removes a face from the leaf accountancy"
    );
    assert_eq!(
        census.seeds.boundary_seeds, baseline.1.seeds.boundary_seeds,
        "the replayed census is counted exactly once per consuming leaf"
    );
}

// ---------------------------------------------------------------------------
// (e) The memo key is the exact hyperface (fixed coordinate AND free box).
// ---------------------------------------------------------------------------

#[test]
fn memo_key_is_the_exact_hyperface() {
    let pair = CrossPair;
    // The diagonal leaf shares the fixed coordinate u = 1/2 with the low leaf
    // but not the free (v, s, t) box, so its face system is a different
    // problem: no hit may be served.
    let leaves = [low_leaf(), diagonal_leaf()];
    let census = memo_census(&pair, &leaves);
    assert_eq!(
        census.seeds.face_memo_hits, 0,
        "a differing free box is a different hyperface and must miss"
    );
    assert_eq!(
        census.seeds.face_memo_misses, census.seeds.faces_solved,
        "every face of a non-matching hyperface is computed"
    );
}

// ---------------------------------------------------------------------------
// (f) The production wiring and the trace visibility.
// ---------------------------------------------------------------------------

#[test]
fn face_memo_is_wired_into_the_leaf_and_pair_census() {
    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "pub struct FaceMemo",
        "fn install_face_memo(",
        "fn solve_face_active",
        "static ACTIVE_FACE_MEMO",
        "pub face_memo_hits: usize",
        "pub face_memo_misses: usize",
        "target.face_memo_hits += source.face_memo_hits",
        "target.face_memo_misses += source.face_memo_misses",
        "self.fixed.to_bits() == other.fixed.to_bits()",
    ] {
        assert!(
            source.contains(present),
            "the face-memo leaf `{present}` must appear in characteristic"
        );
    }
    // The per-pair memo is installed at seed_pair_over_leaves scope and
    // consulted in the face loop.
    assert!(
        source.contains("let _memo = install_face_memo();"),
        "the memo must be installed in the seed_pair_over_leaves scope"
    );
    assert!(
        source.contains("solve_face_active(pair, cell, axis, fixed, config)"),
        "the face loop must consult the active memo"
    );

    let bridge = include_str!("../src/bd_bridge.rs");
    for present in [
        "pub face_memo_hits: usize",
        "pub face_memo_misses: usize",
        "acc.face_memo_hits += delta.face_memo_hits",
        "acc.face_memo_misses += delta.face_memo_misses",
        "target.face_memo_hits += source.face_memo_hits",
        "target.face_memo_misses += source.face_memo_misses",
        "pub fn format_face_memo_diag(",
        "face_memo_diag candidate={candidate} hits={hits} misses={misses}",
        "format_face_memo_diag(",
    ] {
        assert!(
            bridge.contains(present),
            "the face-memo wiring `{present}` must appear in bd_bridge"
        );
    }
}
