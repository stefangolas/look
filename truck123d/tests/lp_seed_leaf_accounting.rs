//! LP-SEED-LEAF-ACCOUNTING required suite — full leaf accounting over the
//! broad-phase's certified contact leaf boxes.
//!
//! LP-SEED-DOMAIN-WIRING's "first certifying leaf wins" was a completeness bug:
//! a pair whose intersection curve has two disjoint branches in different leaf
//! boxes got one branch seeded and the other silently dropped. This suite pins
//! the corrected semantics:
//!
//! * every consumed leaf ends in exactly one counted state
//!   (`certified` / `excluded` / `refused`);
//! * the pair is certified iff at least one leaf certified, and its seed set is
//!   the UNION of the certified leaves' sets;
//! * leaf-scale exclusion is a CERTIFICATE (`0 not-in F(leaf)`), counted as
//!   `seed_leaf_excluded_certified`, and runs before the leaf's face solve;
//! * a pair whose every leaf is certified-empty resolves typed as a no-curve
//!   pair (`SeedRefusal::NoContactCurve`), not an unresolved one (X1).
//!
//! `characteristic` (through `tangent_tube`) is compiled here directly with
//! `#[path]`, exactly as the 2N2 / 2N3 / 2P / wiring suites compile their
//! leaves, so the fixtures drive the real seed machinery.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `two_branch_fixture_yields_both_branches` — the regression test for the
//!     early-win bug.
//! (b) `zero_free_leaf_emits_a_certified_exclusion` — the certificate is counted
//!     `seed_leaf_excluded_certified` while the zero-bearing leaf certifies.
//! (c) `all_certified_empty_leaves_resolve_as_no_curve` — the X1 semantics.
//! (d) `single_leaf_certification_is_preserved` — a pair that certified
//!     pre-change still certifies with identical seed enclosures.
//! (e) `leaf_accounting_is_deterministic` — repeated runs are byte-identical.
//! (f) `leaf_accounting_is_wired_into_the_census` — the production wiring.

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
    Box4, CharacteristicConfig, CharacteristicPair, Point4, SeedRefusal, leaf_exclusion, seed_pair,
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
/// contact curve is `u = 0.5`, `s = 0.3`, `t = 0.5 + 0.3 v` — a straight
/// branch parameterized by `v`.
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

/// The low-`v` branch leaf: the contact curve segment `v in [0, 0.4]`.
fn branch_a() -> Box4 {
    [[0.3, 0.7], [0.0, 0.4], [0.2, 0.4], [0.4, 0.7]]
}

/// The high-`v` branch leaf: the disjoint contact curve segment `v in [0.6, 1]`.
fn branch_b() -> Box4 {
    [[0.3, 0.7], [0.6, 1.0], [0.2, 0.4], [0.6, 0.9]]
}

/// The non-unit leaf that contains the known zero on its `v = 0.2` face.
fn zero_bearing_leaf() -> Box4 {
    [[0.2, 0.6], [0.2, 0.6], [0.2, 0.5], [0.5, 0.8]]
}

/// The zero-free leaf: `s in [0.85, 1.0]` is disjoint from the contact curve's
/// `s = 0.3`, so the inclusion function certifies `0 not-in F(leaf)`.
fn zero_free_leaf() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.85, 1.0], [0.0, 1.0]]
}

/// The production leaf attempt: the certified leaf-scale exclusion first (it
/// runs BEFORE the face solve), then the unchanged 2N2 `seed_pair`.
fn seed_leaf(
    pair: &PolyPair,
    leaf: &Box4,
) -> Result<atlas::characteristic::SeedSet, atlas::characteristic::SeedFailure> {
    if let Some(empty) = leaf_exclusion(pair, leaf) {
        return Ok(empty);
    }
    seed_pair(pair, leaf, config())
}

// ---------------------------------------------------------------------------
// (a) The two-branch regression: full accounting unions BOTH branches.
// ---------------------------------------------------------------------------

#[test]
fn two_branch_fixture_yields_both_branches() {
    let pair = transversal();
    let leaves = [branch_a(), branch_b()];
    let (set, census) = seed_pair_over_leaves(&leaves, |leaf| seed_pair(&pair, leaf, config()))
        .expect("both branch leaves certify");

    assert_eq!(census.seed_leaf_boxes, 2, "both leaves are consumed");
    assert_eq!(
        census.seed_leaf_certified, 2,
        "both leaves produce a certified seed (the early-win bug dropped one)"
    );

    let points: Vec<Point4> = set
        .boundary
        .iter()
        .map(|seed| seed.point)
        .chain(set.critical.iter().map(|seed| seed.point))
        .collect();
    assert!(
        points.iter().any(|point| point[1] < 0.5),
        "the low-v branch must be present: {points:?}"
    );
    assert!(
        points.iter().any(|point| point[1] > 0.5),
        "the high-v branch must be present: {points:?}"
    );
}

// ---------------------------------------------------------------------------
// (b) The certified leaf-scale exclusion.
// ---------------------------------------------------------------------------

#[test]
fn zero_free_leaf_emits_a_certified_exclusion() {
    let pair = transversal();
    let leaves = [zero_free_leaf(), zero_bearing_leaf()];
    let (set, census) =
        seed_pair_over_leaves(&leaves, |leaf| seed_leaf(&pair, leaf)).expect("the pair certifies");

    assert!(
        !set.boundary.is_empty() || !set.critical.is_empty(),
        "a certified seed set must carry a seed: {set:?}"
    );
    assert_eq!(census.seed_leaf_boxes, 2, "both leaves are consumed");
    assert_eq!(
        census.seed_leaf_excluded_certified, 1,
        "the zero-free leaf's exclusion carries the inclusion certificate"
    );
    assert_eq!(census.seed_leaf_excluded, 1);
    assert_eq!(census.seed_leaf_certified, 1);
    assert_eq!(census.seed_leaf_refused, 0);
    assert_eq!(
        census.seed_leaf_boxes,
        census.seed_leaf_certified + census.seed_leaf_excluded + census.seed_leaf_refused,
        "every leaf is accounted"
    );
}

// ---------------------------------------------------------------------------
// (c) All-certified-empty resolves typed as no-curve (X1).
// ---------------------------------------------------------------------------

#[test]
fn all_certified_empty_leaves_resolve_as_no_curve() {
    let pair = transversal();
    let result = seed_pair_over_leaves(&[zero_free_leaf()], |leaf| seed_leaf(&pair, leaf));
    let failure = result.expect_err("an all-certified-empty pair has no curve");
    assert_eq!(
        failure.refusal,
        SeedRefusal::NoContactCurve,
        "the X1 semantics: no-curve, not unresolved"
    );
    assert_eq!(failure.refusal.code(), "no_contact_curve");
    assert_eq!(failure.census.seed_leaf_boxes, 1);
    assert_eq!(failure.census.seed_leaf_excluded_certified, 1);
    assert_eq!(failure.census.seed_leaf_certified, 0);
    assert_eq!(failure.census.seed_leaf_refused, 0);

    // The landed uncertified exclusion (the plain 2N2 attempt, no inclusion
    // test) still refuses `seed_direction_unresolved`: the certified counter is
    // what distinguishes a no-curve pair.
    let uncertified =
        seed_pair_over_leaves(&[zero_free_leaf()], |leaf| seed_pair(&pair, leaf, config()))
            .expect_err("the zero-free leaf alone cannot certify the pair");
    assert_eq!(uncertified.refusal, SeedRefusal::SeedDirectionUnresolved);
    assert_eq!(uncertified.census.seed_leaf_excluded_certified, 0);
}

// ---------------------------------------------------------------------------
// (d) Pre-change certification is preserved with identical seed enclosures.
// ---------------------------------------------------------------------------

#[test]
fn single_leaf_certification_is_preserved() {
    let pair = transversal();
    let leaf = zero_bearing_leaf();
    let direct = seed_pair(&pair, &leaf, config()).expect("the leaf certifies");
    let (union, census) = seed_pair_over_leaves(&[leaf], |l| seed_pair(&pair, l, config()))
        .expect("the single-leaf pair certifies");

    assert_eq!(census.seed_leaf_certified, 1);
    assert_eq!(census.seed_leaf_excluded, 0);
    assert_eq!(
        union.boundary, direct.boundary,
        "the union of one certified leaf is that leaf's seed enclosures"
    );
    assert_eq!(union.critical, direct.critical);
}

// ---------------------------------------------------------------------------
// (e) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn leaf_accounting_is_deterministic() {
    let pair = transversal();
    let leaves = [branch_a(), branch_b()];
    let first = seed_pair_over_leaves(&leaves, |leaf| seed_pair(&pair, leaf, config()))
        .expect("first run certifies");
    let second = seed_pair_over_leaves(&leaves, |leaf| seed_pair(&pair, leaf, config()))
        .expect("second run certifies");
    assert_eq!(first, second);
    assert_eq!(format!("{:?}", first), format!("{:?}", second));

    let first_no_curve = seed_pair_over_leaves(&[zero_free_leaf()], |leaf| seed_leaf(&pair, leaf))
        .expect_err("first no-curve refusal");
    let second_no_curve = seed_pair_over_leaves(&[zero_free_leaf()], |leaf| seed_leaf(&pair, leaf))
        .expect_err("second no-curve refusal");
    assert_eq!(first_no_curve, second_no_curve);
    assert_eq!(
        format!("{:?}", first_no_curve),
        format!("{:?}", second_no_curve)
    );
}

// ---------------------------------------------------------------------------
// (f) The production wiring.
// ---------------------------------------------------------------------------

#[test]
fn leaf_accounting_is_wired_into_the_census() {
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "NoContactCurve",
        "seed_leaf_excluded_certified",
        "seed_leaf_refused",
        "leaf_exclusion",
        "leaf_excluded_certified",
    ] {
        assert!(
            characteristic.contains(present),
            "the LP-SEED-LEAF-ACCOUNTING leaf `{present}` must appear in characteristic"
        );
    }
    let bridge = include_str!("../src/bd_bridge.rs");
    for present in [
        "leaf_exclusion",
        "format_leaf_diag",
        "seed_leaf_diag candidate=",
        "seed_no_curve_pairs",
        "seed_leaf_excluded_certified",
        "seed_leaf_refused",
    ] {
        assert!(
            bridge.contains(present),
            "the LP-SEED-LEAF-ACCOUNTING wiring `{present}` must appear in bd_bridge"
        );
    }
    // The per-pair emission moved off the census end (judgement 5).
    assert!(
        !bridge.contains("for diag in &census.seed_diags"),
        "the census-end seed_diag loop must be gone"
    );
}
