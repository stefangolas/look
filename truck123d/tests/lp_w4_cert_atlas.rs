//! LP-W4-CERT-ATLAS required suite — the per-pair certificate atlas: unary
//! patch facts computed once at the highest subdivision node where they fire
//! and inherited by every child.
//!
//! `characteristic` (which declares `patch_atlas` by `#[path]`) is compiled
//! here directly under an `atlas` alias, exactly as the LP-W3-FACE-MEMO /
//! LP-SEED-DOMAIN-WIRING suites compile their leaves, so the fixtures drive the
//! real seed machinery and the real atlas.
//!
//! Coverage (PACKET.md done-when 1):
//!
//! (a) `parent_fact_is_a_valid_enclosure_for_every_child` — the inheritance
//!     property: a decisive parent's cached fact encloses every child's direct
//!     fact and is inherited, while an indecisive parent is never inherited;
//! (b) `exact_node_query_replays_the_stored_fact` — the exact-node replay;
//! (c) `atlas_reuse_is_verdict_identical` — cache on vs off agree on the seed
//!     set, the refusal and every landed census field; only the new atlas
//!     counters differ;
//! (d) `atlas_counters_are_visible_in_the_leaf_census` — the hit/miss counters
//!     surface on the per-pair leaf census;
//! (e) `atlas_is_wired_into_the_leaf_and_pair_census` — source pinning of the
//!     production wiring.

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

use atlas::characteristic::patch_atlas::{FactKind, Node, PatchAtlas, contains_fact};
use atlas::characteristic::{
    Box4, CharacteristicConfig, CharacteristicPair, LeafSeedCensus, Point4, SeedSet,
    leaf_exclusion, seed_pair, seed_pair_over_leaves, seed_pair_over_leaves_with_atlas,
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
// The affine rational pair substrate.
// ---------------------------------------------------------------------------

/// `P(u,v) = (u, 0, 0.1 - 0.3 v)`, `Q(s,t) = (0.5, 0.3 - s, 0.6 - t)` with
/// constant positive rational weights. The contact curve is `u = 0.5`,
/// `s = 0.3`, `t = 0.5 + 0.3 v`; the system is affine, so the certificate is
/// exact. Non-unit weight makes the weight-range unary fact reachable.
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

/// The non-unit leaf that contains the known zero on its `v = 0.2` face.
fn zero_bearing_leaf() -> Box4 {
    [[0.2, 0.6], [0.2, 0.6], [0.2, 0.5], [0.5, 0.8]]
}

/// The zero-free leaf: `s in [0.85, 1.0]` is disjoint from the contact curve's
/// `s = 0.3`.
fn zero_free_leaf() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.85, 1.0], [0.0, 1.0]]
}

/// The production-shaped per-leaf attempt: the certified leaf-scale exclusion
/// first, then the seed stage (the `bd_bridge` order).
fn seed_leaf(
    pair: &WeightedPair,
    leaf: &Box4,
) -> Result<SeedSet, atlas::characteristic::SeedFailure> {
    if let Some(excluded) = leaf_exclusion(pair, leaf) {
        return Ok(excluded);
    }
    seed_pair(pair, leaf, config())
}

/// Zeros the atlas counters so the pre-packet totals can be compared.
fn zero_atlas_census(census: LeafSeedCensus) -> LeafSeedCensus {
    LeafSeedCensus {
        atlas_hits: 0,
        atlas_misses: 0,
        atlas_inherits: 0,
        ..census
    }
}

// ---------------------------------------------------------------------------
// (a) The inheritance property.
// ---------------------------------------------------------------------------

/// The exact range of `5 + u + 2 v - s` over the box: a linear function whose
/// enclosure over a superset always contains the enclosure over a subset.
fn linear_fact(node: &Node) -> Vec<Interval> {
    vec![[
        node[0][0] + 2.0 * node[1][0] - node[2][1] + 5.0,
        node[0][1] + 2.0 * node[1][1] - node[2][0] + 5.0,
    ]]
}

/// `u + 2 v - s` straddles zero on the unit box: an indecisive fact.
fn straddling_fact(node: &Node) -> Vec<Interval> {
    vec![[
        node[0][0] + 2.0 * node[1][0] - node[2][1],
        node[0][1] + 2.0 * node[1][1] - node[2][0],
    ]]
}

fn one_signed(fact: &[Interval]) -> bool {
    fact[0][0] > 0.0 || fact[0][1] < 0.0
}

#[test]
fn parent_fact_is_a_valid_enclosure_for_every_child() {
    let parent: Node = [[0.0, 1.0]; 4];
    let mut atlas = PatchAtlas::new(true);
    let parent_fact = atlas.query(FactKind::Hull, &parent, || linear_fact(&parent), one_signed);

    // The parent is decisive and strictly positive, so every child inherits it
    // and the parent's enclosure contains the child's direct enclosure.
    assert!(one_signed(&parent_fact), "the parent fact is decisive");

    let mut children = 0;
    for axis in 0..4 {
        for split in [0.25_f64, 0.5, 0.75] {
            let mut child = parent;
            child[axis] = [parent[axis][0], split];
            let direct = linear_fact(&child);
            assert!(
                contains_fact(&parent_fact, &direct),
                "the parent's enclosure must contain the child's direct enclosure"
            );
            let inherited = atlas.query(FactKind::Hull, &child, || linear_fact(&child), one_signed);
            assert_eq!(
                inherited, parent_fact,
                "a decisive parent's fact is inherited by every child"
            );
            children += 1;
        }
    }
    assert!(children > 0);
    assert!(
        atlas.counters().inherits >= children,
        "every child query must record an inheritance: {:?}",
        atlas.counters()
    );

    // An INDECISIVE ancestor is never inherited: the child computes its own
    // (tighter) fact, and no inheritance is recorded for that kind.
    let mut indecisive = PatchAtlas::new(true);
    let _ = indecisive.query(
        FactKind::Hull,
        &parent,
        || straddling_fact(&parent),
        one_signed,
    );
    let child = [[0.0, 0.5], [0.0, 0.5], [0.0, 1.0], [0.0, 1.0]];
    let computed = indecisive.query(
        FactKind::Hull,
        &child,
        || straddling_fact(&child),
        one_signed,
    );
    assert_eq!(
        computed,
        straddling_fact(&child),
        "an indecisive ancestor must not be inherited"
    );
    assert_eq!(indecisive.counters().inherits, 0);
}

// ---------------------------------------------------------------------------
// (b) The exact-node replay.
// ---------------------------------------------------------------------------

#[test]
fn exact_node_query_replays_the_stored_fact() {
    let node: Node = [[0.1, 0.2], [0.3, 0.4], [0.5, 0.6], [0.7, 0.8]];
    let mut atlas = PatchAtlas::new(true);
    let first = atlas.query(
        FactKind::NormalCone,
        &node,
        || linear_fact(&node),
        one_signed,
    );
    let counters_after_first = atlas.counters();
    assert_eq!(counters_after_first.misses, 1);
    assert_eq!(counters_after_first.hits, 0);

    let second = atlas.query(
        FactKind::NormalCone,
        &node,
        || linear_fact(&node),
        one_signed,
    );
    assert_eq!(second, first, "the exact node replays the stored fact");
    assert_eq!(atlas.counters().hits, 1, "the replay is a hit");
    assert_eq!(atlas.counters().misses, 1, "the replay is not a miss");
    assert_eq!(
        atlas.counters().inherits,
        0,
        "an exact replay is not inheritance"
    );
    assert_eq!(atlas.len(), 1);
}

// ---------------------------------------------------------------------------
// (c) Cache on vs off: identical verdicts.
// ---------------------------------------------------------------------------

#[test]
fn atlas_reuse_is_verdict_identical() {
    let pair = WeightedPair;
    let leaves = [zero_free_leaf(), zero_bearing_leaf()];

    let on = seed_pair_over_leaves_with_atlas(&leaves, |leaf| seed_leaf(&pair, leaf), true)
        .expect("the pair certifies from the zero-bearing leaf");
    let off = seed_pair_over_leaves_with_atlas(&leaves, |leaf| seed_leaf(&pair, leaf), false)
        .expect("the cache-off reference certifies identically");

    assert_eq!(
        on.0, off.0,
        "the seed sets are identical with cache on vs off"
    );
    assert_eq!(
        zero_atlas_census(on.1),
        off.1,
        "every landed census field is identical with cache on vs off"
    );
    assert!(
        on.1.atlas_hits > 0,
        "the enabled atlas must reuse a fact: {on:?}"
    );
    assert!(
        on.1.atlas_misses > 0,
        "the first query of every fact is a miss"
    );
    assert_eq!(
        off.1.atlas_hits, 0,
        "the disabled atlas never reuses: {off:?}"
    );
    assert_eq!(off.1.atlas_misses, 0);
}

// ---------------------------------------------------------------------------
// (d) The counters surface on the leaf census.
// ---------------------------------------------------------------------------

#[test]
fn atlas_counters_are_visible_in_the_leaf_census() {
    let pair = WeightedPair;
    let (_set, census) =
        seed_pair_over_leaves(&[zero_bearing_leaf()], |leaf| seed_leaf(&pair, leaf))
            .expect("the zero-bearing leaf certifies");

    assert!(
        census.atlas_hits > 0 && census.atlas_misses > 0,
        "the atlas records hits and misses on the leaf census: {census:?}"
    );
    assert_eq!(
        census.atlas_inherits, 0,
        "no ancestor is queried within a single leaf, so no inheritance is recorded"
    );
}

// ---------------------------------------------------------------------------
// (e) The production wiring.
// ---------------------------------------------------------------------------

#[test]
fn atlas_is_wired_into_the_leaf_and_pair_census() {
    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "pub mod patch_atlas",
        "static ACTIVE_PATCH_ATLAS",
        "fn install_patch_atlas(",
        "fn atlas_query(",
        "pub fn seed_pair_over_leaves_with_atlas(",
        "let _atlas = install_patch_atlas(atlas_enabled);",
        "FactKind::NormalCone",
        "FactKind::WeightRange",
        "census.atlas_hits = atlas.hits",
        "census.atlas_misses = atlas.misses",
        "census.atlas_inherits = atlas.inherits",
        "pub atlas_hits: usize",
        "pub atlas_misses: usize",
        "pub atlas_inherits: usize",
    ] {
        assert!(
            source.contains(present),
            "the cert-atlas leaf `{present}` must appear in characteristic"
        );
    }

    let module = include_str!("../src/atlas/patch_atlas.rs");
    for present in [
        "pub struct PatchAtlas",
        "pub enum FactKind",
        "pub struct AtlasCounters",
        "pub fn contains_node",
        "pub fn contains_fact",
        "pub fn same_node",
    ] {
        assert!(
            module.contains(present),
            "the cert-atlas module `{present}` must appear in patch_atlas"
        );
    }
}
