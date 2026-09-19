//! LP-SEED-DOMAIN-WIRING required suite — seeding the pairs on the broad-phase's
//! certified contact leaf boxes.
//!
//! The broad-phase already localizes each candidate pair's contact curve to a
//! handful of certified de Casteljau leaf boxes. This packet runs the unchanged
//! 2N2 seed attempt on each leaf box (absolute pair parameters) instead of once
//! on the full `[0,1]^4`, aggregating at the pair level.
//!
//! `characteristic` (through `tangent_tube`) is compiled here directly with
//! `#[path]`, exactly as the 2N2 / 2N3 / 2P suites compile their leaves, so the
//! fixtures drive the real seed machinery.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `known_zero_seeds_at_its_absolute_location_in_a_non_unit_leaf` — a
//!     fixture with a KNOWN zero on a non-unit leaf's face recovers it at the
//!     absolute location (the coordinate-contract test).
//! (b) `leaf_domain_seeding_excludes_a_zero_free_leaf` — a zero-free leaf is
//!     excluded at leaf scale (`seed_leaf_excluded` increments) while the
//!     zero-bearing leaf certifies.
//! (c) `zero_contact_leaves_refuse_without_running_a_direction` — an empty leaf
//!     slice refuses typed without calling the seed routine at all.
//! (d) `leaf_domain_seeding_is_deterministic` — repeated runs are byte-identical.
//! (e) `leaf_domain_wiring_is_present_in_the_census` — the new counters and the
//!     per-leaf aggregation are wired into the production census path.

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
    pub use crate::atlas_tangent_tube::characteristic;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the contract leaf pulls in. The names mirror the frozen
    /// spec §26 slugs.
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
    Box4, CharacteristicConfig, CharacteristicPair, Point4, SeedRefusal, seed_pair,
    seed_pair_over_leaves,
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

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

fn iv_neg(a: Interval) -> Interval {
    [next_down(-a[1]), next_up(-a[0])]
}

fn iv_cross(a: [Interval; 3], b: [Interval; 3]) -> [Interval; 3] {
    [
        iv_sub(iv_mul(a[1], b[2]), iv_mul(a[2], b[1])),
        iv_sub(iv_mul(a[2], b[0]), iv_mul(a[0], b[2])),
        iv_sub(iv_mul(a[0], b[1]), iv_mul(a[1], b[0])),
    ]
}

// ---------------------------------------------------------------------------
// The synthetic 2N2 polynomial pair substrate.
// ---------------------------------------------------------------------------

/// A bivariate polynomial of degree at most two in each variable,
/// `c[i][j] u^i v^j`, with outward-rounded interval evaluations.
#[derive(Clone, Copy)]
struct Bivar {
    c: [[f64; 3]; 3],
}

impl Bivar {
    const ZERO: Bivar = Bivar { c: [[0.0; 3]; 3] };

    fn eval(&self, u: f64, v: f64) -> f64 {
        let mut acc = 0.0_f64;
        let mut up = 1.0_f64;
        for i in 0..3 {
            let mut vp = 1.0_f64;
            for j in 0..3 {
                acc += self.c[i][j] * up * vp;
                vp *= v;
            }
            up *= u;
        }
        acc
    }

    fn eval_iv(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let mut up = deg(1.0);
        for i in 0..3 {
            let mut vp = deg(1.0);
            for j in 0..3 {
                acc = iv_add(acc, iv_mul(deg(self.c[i][j]), iv_mul(up, vp)));
                vp = iv_mul(vp, v);
            }
            up = iv_mul(up, u);
        }
        acc
    }

    fn du(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        for i in 1..3 {
            let mut up = deg(1.0);
            for _ in 1..i {
                up = iv_mul(up, u);
            }
            let mut vp = deg(1.0);
            for j in 0..3 {
                acc = iv_add(acc, iv_mul(deg(i as f64 * self.c[i][j]), iv_mul(up, vp)));
                vp = iv_mul(vp, v);
            }
        }
        acc
    }

    fn dv(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let mut up = deg(1.0);
        for i in 0..3 {
            for j in 1..3 {
                let mut vp = deg(1.0);
                for _ in 1..j {
                    vp = iv_mul(vp, v);
                }
                acc = iv_add(acc, iv_mul(deg(j as f64 * self.c[i][j]), iv_mul(up, vp)));
            }
            up = iv_mul(up, u);
        }
        acc
    }

    fn duu(&self, _u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let i = 2usize;
        let mut vp = deg(1.0);
        for j in 0..3 {
            acc = iv_add(acc, iv_mul(deg((i * (i - 1)) as f64 * self.c[i][j]), vp));
            vp = iv_mul(vp, v);
        }
        acc
    }

    fn duv(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        for i in 1..3 {
            let mut up = deg(1.0);
            for _ in 1..i {
                up = iv_mul(up, u);
            }
            for j in 1..3 {
                let mut vp = deg(1.0);
                for _ in 1..j {
                    vp = iv_mul(vp, v);
                }
                acc = iv_add(
                    acc,
                    iv_mul(deg((i * j) as f64 * self.c[i][j]), iv_mul(up, vp)),
                );
            }
        }
        acc
    }

    fn dvv(&self, u: Interval, _v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let j = 2usize;
        let mut up = deg(1.0);
        for i in 0..3 {
            acc = iv_add(acc, iv_mul(deg((j * (j - 1)) as f64 * self.c[i][j]), up));
            up = iv_mul(up, u);
        }
        acc
    }
}

/// The pair `F(u,v,s,t) = P(u,v) - Q(s,t)` over two bivariate patches.
struct PolyPair {
    p: [Bivar; 3],
    q: [Bivar; 3],
}

impl CharacteristicPair for PolyPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        [
            self.p[0].eval(u, v) - self.q[0].eval(s, t),
            self.p[1].eval(u, v) - self.q[1].eval(s, t),
            self.p[2].eval(u, v) - self.q[2].eval(s, t),
        ]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        [
            iv_sub(self.p[0].eval_iv(u, v), self.q[0].eval_iv(s, t)),
            iv_sub(self.p[1].eval_iv(u, v), self.q[1].eval_iv(s, t)),
            iv_sub(self.p[2].eval_iv(u, v), self.q[2].eval_iv(s, t)),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let mut jacobian = [[deg(0.0); 4]; 3];
        for row in 0..3 {
            jacobian[row][0] = self.p[row].du(u, v);
            jacobian[row][1] = self.p[row].dv(u, v);
            jacobian[row][2] = iv_neg(self.q[row].du(s, t));
            jacobian[row][3] = iv_neg(self.q[row].dv(s, t));
        }
        jacobian
    }

    fn hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let mut hessian = [[[deg(0.0); 4]; 4]; 3];
        for row in 0..3 {
            hessian[row][0][0] = self.p[row].duu(u, v);
            hessian[row][0][1] = self.p[row].duv(u, v);
            hessian[row][1][0] = self.p[row].duv(u, v);
            hessian[row][1][1] = self.p[row].dvv(u, v);
            hessian[row][2][2] = iv_neg(self.q[row].duu(s, t));
            hessian[row][2][3] = iv_neg(self.q[row].duv(s, t));
            hessian[row][3][2] = iv_neg(self.q[row].duv(s, t));
            hessian[row][3][3] = iv_neg(self.q[row].dvv(s, t));
        }
        hessian
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        let du = [self.p[0].du(u, v), self.p[1].du(u, v), self.p[2].du(u, v)];
        let dv = [self.p[0].dv(u, v), self.p[1].dv(u, v), self.p[2].dv(u, v)];
        iv_cross(du, dv)
    }

    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3] {
        let du = [self.q[0].du(s, t), self.q[1].du(s, t), self.q[2].du(s, t)];
        let dv = [self.q[0].dv(s, t), self.q[1].dv(s, t), self.q[2].dv(s, t)];
        iv_cross(du, dv)
    }
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// `P(u,v) = (u, 0, 0.1 - 0.3 v)`, `Q(s,t) = (0.5, 0.3 - s, 0.6 - t)`: the
/// contact curve is `u = 0.5`, `s = 0.3`, `t = 0.5 + 0.3 v`. The system is
/// affine, so the seed certificate is exact.
fn transversal() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[2].c[0][0] = 0.1;
    p[2].c[0][1] = -0.3;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[0][0] = 0.5;
    q[1].c[0][0] = 0.3;
    q[1].c[1][0] = -1.0;
    q[2].c[0][0] = 0.6;
    q[2].c[0][1] = -1.0;
    PolyPair { p, q }
}

/// The non-unit leaf that contains the known zero on its `v = 0.2` face:
/// `u in [0.2, 0.6]`, `v in [0.2, 0.6]`, `s in [0.2, 0.5]`, `t in [0.5, 0.8]`.
fn zero_bearing_leaf() -> Box4 {
    [[0.2, 0.6], [0.2, 0.6], [0.2, 0.5], [0.5, 0.8]]
}

/// The zero-free leaf: `s in [0.85, 1.0]` is disjoint from the contact curve's
/// `s = 0.3`, so the loop-free prune rejects it before any direction runs.
fn zero_free_leaf() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.85, 1.0], [0.0, 1.0]]
}

// ---------------------------------------------------------------------------
// (a) The absolute-coordinate contract.
// ---------------------------------------------------------------------------

#[test]
fn known_zero_seeds_at_its_absolute_location_in_a_non_unit_leaf() {
    let pair = transversal();
    let leaf = zero_bearing_leaf();
    let set = seed_pair(&pair, &leaf, config()).expect("the zero-bearing leaf seeds");
    assert!(
        !set.boundary.is_empty(),
        "the contact curve crosses the leaf's v faces: {set:?}"
    );

    // The known zero (0.5, 0.2, 0.3, 0.56) lies on the leaf's v = 0.2 face.
    // The returned coordinates are ABSOLUTE pair parameters, so it is recovered
    // there; a relative-coordinate convention would report v = 0 instead.
    let known = [0.5_f64, 0.2, 0.3, 0.56];
    let recovered = set
        .boundary
        .iter()
        .map(|seed| seed.point)
        .chain(set.critical.iter().map(|seed| seed.point))
        .any(|point| (0..4).all(|axis| (point[axis] - known[axis]).abs() < 1.0e-6));
    assert!(
        recovered,
        "the known absolute zero must be recovered: {set:?}"
    );

    // The absolute v is 0.2, not the relative 0.0 the full-unit convention
    // would give inside this leaf.
    let v_low = set
        .boundary
        .iter()
        .find(|seed| (seed.point[1] - 0.2).abs() < 1.0e-6)
        .expect("a seed on the absolute v = 0.2 face");
    assert!(
        (v_low.point[0] - 0.5).abs() < 1.0e-6
            && (v_low.point[2] - 0.3).abs() < 1.0e-6
            && (v_low.point[3] - 0.56).abs() < 1.0e-6,
        "the seed is emitted in absolute (u, s, t): {v_low:?}"
    );
}

// ---------------------------------------------------------------------------
// (b) The leaf-scale exclusion.
// ---------------------------------------------------------------------------

#[test]
fn leaf_domain_seeding_excludes_a_zero_free_leaf() {
    let pair = transversal();
    let leaves = [zero_free_leaf(), zero_bearing_leaf()];
    let (set, census) = seed_pair_over_leaves(&leaves, |leaf| seed_pair(&pair, leaf, config()))
        .expect("the pair certifies from the zero-bearing leaf");

    assert!(
        !set.boundary.is_empty() || !set.critical.is_empty(),
        "a certified seed set must carry a seed: {set:?}"
    );
    assert_eq!(census.seed_leaf_boxes, 2, "both leaves are consumed");
    assert_eq!(
        census.seed_leaf_excluded, 1,
        "the zero-free leaf is excluded at leaf scale before any direction runs"
    );
    assert_eq!(census.seed_leaf_certified, 1, "one leaf certifies the pair");

    // The zero-free leaf alone is a certified-empty leaf, so it refuses the
    // pair without ever producing a seed.
    let alone = seed_pair_over_leaves(&[zero_free_leaf()], |leaf| seed_pair(&pair, leaf, config()))
        .expect_err("the zero-free leaf alone cannot certify the pair");
    assert_eq!(alone.refusal, SeedRefusal::SeedDirectionUnresolved);
    assert_eq!(alone.census.seed_leaf_excluded, 1);
    assert_eq!(alone.census.seed_leaf_certified, 0);
}

// ---------------------------------------------------------------------------
// (c) Zero contact leaves: no direction runs.
// ---------------------------------------------------------------------------

#[test]
fn zero_contact_leaves_refuse_without_running_a_direction() {
    let pair = transversal();
    let mut calls = 0usize;
    let result = seed_pair_over_leaves(&[], |leaf| {
        calls += 1;
        seed_pair(&pair, leaf, config())
    });
    assert_eq!(calls, 0, "no direction may run without a contact leaf");
    let failure = result.expect_err("zero contact leaves must refuse");
    assert_eq!(failure.refusal, SeedRefusal::SeedDirectionUnresolved);
    assert_eq!(failure.census.seed_leaf_boxes, 0);
    assert_eq!(failure.census.seed_leaf_excluded, 0);
    assert_eq!(failure.census.seed_leaf_certified, 0);
    assert_eq!(failure.census.seeds.directions_tried, 0);
}

// ---------------------------------------------------------------------------
// (d) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn leaf_domain_seeding_is_deterministic() {
    let pair = transversal();
    let leaves = [zero_free_leaf(), zero_bearing_leaf()];
    let first = seed_pair_over_leaves(&leaves, |leaf| seed_pair(&pair, leaf, config()))
        .expect("first run certifies");
    let second = seed_pair_over_leaves(&leaves, |leaf| seed_pair(&pair, leaf, config()))
        .expect("second run certifies");
    assert_eq!(first, second);
    assert_eq!(format!("{:?}", first), format!("{:?}", second));

    let first_refusal =
        seed_pair_over_leaves(&[zero_free_leaf()], |leaf| seed_pair(&pair, leaf, config()))
            .expect_err("first refusal");
    let second_refusal =
        seed_pair_over_leaves(&[zero_free_leaf()], |leaf| seed_pair(&pair, leaf, config()))
            .expect_err("second refusal");
    assert_eq!(first_refusal, second_refusal);
    assert_eq!(
        format!("{:?}", first_refusal),
        format!("{:?}", second_refusal)
    );
}

// ---------------------------------------------------------------------------
// (e) The production census wiring.
// ---------------------------------------------------------------------------

#[test]
fn leaf_domain_wiring_is_present_in_the_census() {
    let source = include_str!("../src/bd_bridge.rs");
    for present in [
        "seed_leaf_boxes",
        "seed_leaf_excluded",
        "seed_pair_over_leaves",
        "leaf_boxes4",
        "hull_contact_leaf_boxes",
        "stage_seed_begin",
    ] {
        assert!(
            source.contains(present),
            "the LP-SEED-DOMAIN-WIRING wiring `{present}` must appear in bd_bridge"
        );
    }
    // The seed stage calls the unchanged 2N2 `seed_pair` per leaf.
    assert!(
        source.contains("characteristic::seed_pair("),
        "the per-leaf seed attempt must call characteristic::seed_pair"
    );
    let tube = include_str!("../src/atlas/tangent_tube.rs");
    assert!(
        tube.contains("seed_pair("),
        "the tangent-tube seed call site must survive"
    );
}
