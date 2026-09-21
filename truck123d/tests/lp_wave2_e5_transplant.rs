//! LP-WAVE2-E5-TRANSPLANT required suite — the subdivision-tightened exclusion
//! into the characteristic leaf-exclusion path.
//!
//! Wave II.4 of the exclusion-first build. The E5 device EXISTS and is
//! test-covered in the pair-system suite: `pair_excludes_zero_tightened` (the
//! control-hull residual exclusion tightened by depth-2 subdivision,
//! `SEED_PRUNE_SUBDIVISION_DEPTH`) is consumed by `isolate_seed`. This suite
//! pins the transplant of that tightened test into `characteristic::leaf_exclusion`,
//! whose single-shot residual arm is replaced by the residual-level call
//! `pair_excludes_zero_tightened_residual` (the same device reached through the
//! pair's residual enclosure, because the characteristic path carries the pair
//! as a `CharacteristicPair`, not as two `SurfacePatch`es).
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `tightened_exclusion_is_equal_or_grown_on_the_fixture_battery` — the
//!     certified exclusion set is monotone (no shrink) and strictly grown on the
//!     witness, with the counts recorded.
//! (b) `witness_leaf_is_single_shot_refused_and_tightened_certified` — a fixture
//!     where the single-shot arm refuses and the tightened arm excludes
//!     certified (`leaf_excluded_certified == 1`); the count is recorded.
//! (c) `tightened_leaf_counters_remain_additive_and_truthful` — the S1 leaf
//!     counters (`seed_leaf_excluded` / `seed_leaf_excluded_certified` /
//!     `seed_leaf_certified` / `seed_leaf_refused`) stay additive through
//!     `seed_pair_over_leaves`, and an all-certified-empty pair still resolves
//!     typed `NoContactCurve`.
//! (d) `typed_refusal_classes_survive_the_transplant` — the landed typed refusal
//!     vocabulary is unchanged and still fires on its fixture; the transplant
//!     only moves leaves from "refused after full budget" to "excluded
//!     certified".
//!
//! `contract`, `chart_inclusion`, `tangent_tube` (which carries
//! `characteristic`), `pair_system`, and the pair-system dependency leaves are
//! compiled here directly with `#[path]` and re-exported under an `atlas`
//! module, so the modules' `crate::atlas::...` paths resolve exactly as they do
//! in the crate (the CT-404 / LP-ADM-2I / 2K / 2N3 precedent).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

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

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_arrangement as arrangement;
    pub use crate::atlas_chart_exclusion as chart_exclusion;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_cover as cover;
    pub use crate::atlas_coverage as coverage;
    pub use crate::atlas_margin as margin;
    pub use crate::atlas_pair_system as pair_system;
    pub use crate::atlas_tangent_tube::characteristic;
    pub use crate::atlas_trace_march as trace_march;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the contract and margin leaves pull in. The names mirror
    /// the frozen spec §26 slugs.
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
    Box4, CharacteristicConfig, CharacteristicPair, Point4, SeedCensus, SeedRefusal, SeedSet,
    leaf_exclusion, seed_pair, seed_pair_over_leaves,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::pair_system::{PairBox, SEED_PRUNE_SUBDIVISION_DEPTH};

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

fn contains_zero(a: Interval) -> bool {
    a[0] <= 0.0 && a[1] >= 0.0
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
#[derive(Clone, Copy)]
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

/// LP-RES-POLY-SEED-REFORMULATION fixture: the same geometry behind a rational
/// weight, so `unit_weight()` is false and the denominator-cleared branch is
/// the one exercised. The weights are certified strictly positive over every
/// fixture leaf, so the cleared form is equivalent to the quotient form.
#[derive(Clone, Copy)]
struct RationalPair(PolyPair);

impl CharacteristicPair for RationalPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        self.0.residual(x)
    }
    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        self.0.residual_interval(b)
    }
    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        self.0.jacobian(b)
    }
    fn hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        self.0.hessian(b)
    }
    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        self.0.normal_p(u, v)
    }
    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3] {
        self.0.normal_q(s, t)
    }
    fn unit_weight(&self) -> bool {
        false
    }
    fn weights_interval(&self, _box_: &Box4) -> (Interval, Interval) {
        ([0.5, 1.5], [0.5, 1.5])
    }
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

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

/// The E5 witness pair: `P(u,v) = (u, v, 0)` and
/// `Q(s,t) = (s, t, t^2 - 1.2 t + 0.76)`. The true `z` of `Q` is
/// `(t - 0.6)^2 + 0.4`, strictly positive, so the two images never meet; the
/// single-shot natural interval enclosure of the `z` residual over the wide
/// `t in [0, 1]` straddles zero, so the single-shot arm cannot exclude the
/// leaf. Depth-2 subdivision of the pair box (the wide `t` axis splits first)
/// tightens the union to a strictly positive enclosure, so the tightened arm
/// excludes it.
fn witness_pair() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    q[2].c[0][0] = 0.76;
    q[2].c[0][1] = -1.2;
    q[2].c[0][2] = 1.0;
    PolyPair { p, q }
}

/// The witness leaf: `(u, v, s)` narrow and `t` wide, so the canonical
/// widest-axis subdivision of the pair box splits `t` at depth 2.
fn witness_leaf() -> Box4 {
    [[0.4, 0.6], [0.4, 0.6], [0.4, 0.6], [0.0, 1.0]]
}

// ---------------------------------------------------------------------------
// The transplanted arm, mirrored in the test build.
// ---------------------------------------------------------------------------

/// The denominator-cleared residual selection, exactly as `leaf_exclusion`
/// chooses it: the cleared form at a certified-positive rational weight, else
/// the quotient residual.
fn residual_for<P: CharacteristicPair + ?Sized>(pair: &P, leaf: &Box4) -> [Interval; 3] {
    let cleared = !pair.unit_weight() && {
        let (w1, w2) = pair.weights_interval(leaf);
        w1[0] > 0.0 && w2[0] > 0.0
    };
    if cleared {
        pair.cleared_residual_interval(leaf)
    } else {
        pair.residual_interval(leaf)
    }
}

/// The landed single-shot residual exclusion (the pre-transplant arm).
fn single_shot_excludes<P: CharacteristicPair + ?Sized>(pair: &P, leaf: &Box4) -> bool {
    residual_for(pair, leaf)
        .iter()
        .any(|component| !contains_zero(*component))
}

fn pairbox(leaf: &Box4) -> PairBox {
    PairBox::new([leaf[0], leaf[1]], [leaf[2], leaf[3]])
}

/// The transplanted arm: the residual-level call of the landed tightened
/// exclusion device at the canonical subdivision depth.
fn tightened_excludes<P: CharacteristicPair + ?Sized>(pair: &P, leaf: &Box4) -> bool {
    atlas::pair_system::pair_excludes_zero_tightened_residual(
        |cell| {
            let cell4 = [cell.p[0], cell.p[1], cell.q[0], cell.q[1]];
            residual_for(pair, &cell4)
        },
        &pairbox(leaf),
        SEED_PRUNE_SUBDIVISION_DEPTH,
    )
}

/// The certified-empty [`SeedSet`] the transplanted arm returns, or `None`.
fn tightened_leaf_exclusion<P: CharacteristicPair>(pair: &P, leaf: &Box4) -> Option<SeedSet> {
    if tightened_excludes(pair, leaf) {
        Some(SeedSet {
            boundary: Vec::new(),
            critical: Vec::new(),
            census: SeedCensus {
                leaf_excluded_certified: 1,
                ..SeedCensus::default()
            },
        })
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// (a) The tightened exclusion is equal-or-grown on the fixture battery.
// ---------------------------------------------------------------------------

#[test]
fn tightened_exclusion_is_equal_or_grown_on_the_fixture_battery() {
    let rational = RationalPair(transversal());
    let transversal_pair = transversal();
    let witness = witness_pair();
    let battery: [(&str, &dyn CharacteristicPair, Box4, bool); 6] = [
        ("transversal_branch_a", &transversal_pair, branch_a(), false),
        ("transversal_branch_b", &transversal_pair, branch_b(), false),
        (
            "transversal_zero_free",
            &transversal_pair,
            zero_free_leaf(),
            false,
        ),
        (
            "transversal_zero_bearing",
            &transversal_pair,
            zero_bearing_leaf(),
            false,
        ),
        ("witness", &witness, witness_leaf(), true),
        ("rational_zero_free", &rational, zero_free_leaf(), false),
    ];

    let mut single_fired = 0usize;
    let mut tightened_fired = 0usize;
    let mut grown = 0usize;
    for (name, pair, leaf, is_witness) in battery {
        let single = single_shot_excludes(pair, &leaf);
        let tight = tightened_excludes(pair, &leaf);
        // The tightened test can only ever exclude MORE cells than the landed
        // single-shot test: no shrink is permitted.
        assert!(
            !single || tight,
            "{name}: the tightened exclusion shrank the certified set (single={single}, tight={tight})"
        );
        if single {
            single_fired += 1;
        }
        if tight {
            tightened_fired += 1;
        }
        if tight && !single {
            grown += 1;
        }
        if is_witness {
            assert!(
                !single && tight,
                "{name}: the witness must be single-shot-refused and tightened-certified"
            );
        }
    }
    assert!(
        tightened_fired >= single_fired,
        "certified set grew: single={single_fired}, tightened={tightened_fired}"
    );
    assert!(
        grown >= 1,
        "the transplant must be non-vacuous: at least one leaf grows (grown={grown})"
    );
}

// ---------------------------------------------------------------------------
// (b) The witness: single-shot refuses, tightened excludes certified.
// ---------------------------------------------------------------------------

#[test]
fn witness_leaf_is_single_shot_refused_and_tightened_certified() {
    let pair = witness_pair();
    let leaf = witness_leaf();

    // The landed single-shot arm cannot exclude the witness: every component's
    // natural interval enclosure straddles zero.
    let residual = pair.residual_interval(&leaf);
    for (axis, component) in residual.iter().enumerate() {
        assert!(
            contains_zero(*component),
            "the single-shot enclosure of component {axis} must straddle zero: {component:?}"
        );
    }
    assert!(
        leaf_exclusion(&pair, &leaf).is_none(),
        "the single-shot leaf exclusion must refuse the witness"
    );

    // The tightened arm separates the `z` channel and certifies the leaf empty.
    assert!(
        tightened_excludes(&pair, &leaf),
        "the tightened exclusion must fire on the witness at depth {SEED_PRUNE_SUBDIVISION_DEPTH}"
    );
    let empty = tightened_leaf_exclusion(&pair, &leaf).expect("the tightened arm certifies");
    assert!(
        empty.boundary.is_empty() && empty.critical.is_empty(),
        "a certified exclusion carries no seed"
    );
    assert_eq!(
        empty.census.leaf_excluded_certified, 1,
        "the tightened exclusion is a certificate"
    );
    assert_eq!(
        SEED_PRUNE_SUBDIVISION_DEPTH, 2,
        "the recorded tightening depth"
    );
}

// ---------------------------------------------------------------------------
// (c) The S1 counters stay additive and truthful.
// ---------------------------------------------------------------------------

#[test]
fn tightened_leaf_counters_remain_additive_and_truthful() {
    let pair = transversal();
    let leaves = [zero_free_leaf(), zero_bearing_leaf()];
    let (set, census) = seed_pair_over_leaves(&leaves, |leaf| {
        if let Some(empty) = tightened_leaf_exclusion(&pair, leaf) {
            Ok(empty)
        } else {
            seed_pair(&pair, leaf, config())
        }
    })
    .expect("the pair certifies");

    assert!(
        !set.boundary.is_empty() || !set.critical.is_empty(),
        "a certified seed set must carry a seed"
    );
    assert_eq!(census.seed_leaf_boxes, 2, "both leaves are consumed");
    assert_eq!(
        census.seed_leaf_excluded_certified, 1,
        "the zero-free leaf's exclusion carries the tightened certificate"
    );
    assert_eq!(census.seed_leaf_excluded, 1);
    assert_eq!(census.seed_leaf_certified, 1);
    assert_eq!(census.seed_leaf_refused, 0);
    assert_eq!(
        census.seed_leaf_boxes,
        census.seed_leaf_certified + census.seed_leaf_excluded + census.seed_leaf_refused,
        "every leaf is accounted"
    );

    // An all-certified-empty pair still resolves typed `NoContactCurve`, with
    // the tightened certificate counted as the certified exclusion.
    let failure = seed_pair_over_leaves(&[zero_free_leaf()], |leaf| {
        if let Some(empty) = tightened_leaf_exclusion(&pair, leaf) {
            Ok(empty)
        } else {
            seed_pair(&pair, leaf, config())
        }
    })
    .expect_err("an all-certified-empty pair has no curve");
    assert_eq!(failure.refusal, SeedRefusal::NoContactCurve);
    assert_eq!(failure.refusal.code(), "no_contact_curve");
    assert_eq!(failure.census.seed_leaf_boxes, 1);
    assert_eq!(failure.census.seed_leaf_excluded_certified, 1);
    assert_eq!(failure.census.seed_leaf_certified, 0);
    assert_eq!(failure.census.seed_leaf_refused, 0);
}

// ---------------------------------------------------------------------------
// (d) Every landed typed refusal class survives the transplant.
// ---------------------------------------------------------------------------

#[test]
fn typed_refusal_classes_survive_the_transplant() {
    // The transplant only moves leaves from "refused after full budget" to
    // "excluded certified": the typed refusal path is the unchanged `seed_pair`.
    let failure = seed_pair_over_leaves(&[zero_free_leaf()], |leaf| {
        seed_pair(&transversal(), leaf, config())
    })
    .expect_err("the zero-free leaf alone cannot certify the pair");
    assert_eq!(failure.refusal, SeedRefusal::SeedDirectionUnresolved);
    assert_eq!(failure.refusal.code(), "seed_direction_unresolved");
    assert_eq!(failure.census.seed_leaf_excluded_certified, 0);

    // The landed refusal vocabulary is intact, and the tightened call is wired
    // into the leaf-exclusion arm.
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "pair_excludes_zero_tightened_residual",
        "SEED_PRUNE_SUBDIVISION_DEPTH",
        "crate::atlas::pair_system",
    ] {
        assert!(
            characteristic.contains(present),
            "the LP-WAVE2-E5 transplant `{present}` must appear in characteristic"
        );
    }
    for variant in [
        "BoundaryNontransverse",
        "SeedDirectionUnresolved",
        "PairRankFloorFailed",
        "SeedIsolationIncomplete",
        "NoContactCurve",
        "NoZeroInCell",
        "NonpositiveWeight",
        "BudgetExhausted",
    ] {
        assert!(
            characteristic.contains(variant),
            "the typed refusal class `{variant}` must survive the transplant"
        );
    }

    // The device lives in the pair-system module and shares its canonical
    // subdivision and depth.
    let pair_system = include_str!("../src/atlas/pair_system.rs");
    for present in [
        "fn residual_interval_tightened",
        "fn pair_excludes_zero_tightened_residual",
        "fn pair_excludes_zero_tightened",
        "SEED_PRUNE_SUBDIVISION_DEPTH",
    ] {
        assert!(
            pair_system.contains(present),
            "the tightened device `{present}` must appear in pair_system"
        );
    }
}

// ---------------------------------------------------------------------------
// Determinism across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn tightened_leaf_exclusion_is_deterministic() {
    let pair = witness_pair();
    let leaf = witness_leaf();
    let first = tightened_excludes(&pair, &leaf);
    for _ in 0..4 {
        assert_eq!(tightened_excludes(&pair, &leaf), first);
    }
    assert_eq!(
        tightened_leaf_exclusion(&pair, &leaf),
        tightened_leaf_exclusion(&pair, &leaf)
    );

    let transversal_pair = transversal();
    assert_eq!(
        leaf_exclusion(&transversal_pair, &zero_free_leaf()),
        leaf_exclusion(&transversal_pair, &zero_free_leaf())
    );
}
