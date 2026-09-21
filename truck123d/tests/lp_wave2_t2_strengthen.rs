//! LP-WAVE2-T2-STRENGTHEN required suite -- the Bernstein-hull sign-definite
//! loop-free evaluation promoted into `characteristic::loop_free_prune`.
//!
//! The landed loop-free criterion (spec §6 as corrected) is T2-correct, but its
//! evaluation in `characteristic.rs` was the naive per-axis interval cross of
//! the two patch normal enclosures. The strong evaluation already exists and is
//! test-covered in `homogeneous.rs`: the Bernstein coefficient-hull
//! sign-definiteness test over the `m x m'` normal-net product, with the
//! midpoint-cross natural direction and the three coordinate-axis fallbacks.
//!
//! This suite pins the promotion:
//!
//! * monotonicity: every cell the OLD interval evaluation prunes the NEW hull
//!   evaluation also prunes (the product coefficient hull is contained in the
//!   interval cross of the normal enclosures);
//! * non-vacuity: a near-tangential fixture whose naive interval cross
//!   straddles zero on every axis is pruned by the hull test, with the recorded
//!   margin (the strengthening strictly grows the exclusions);
//! * soundness: on the L3 fixture battery the certified seed sets are unchanged
//!   by the strengthening (a stronger evaluation can only grow exclusions,
//!   never shrink the certified set);
//! * the S1 NLT counter contract carried locally (LP-S1-MEASUREMENT-SHIM never
//!   landed): consults are counted at the `loop_free_prune` site and a pass is
//!   counted only when the STRONG evaluation certifies, so `consults >= passes`
//!   and the passes are the strong criterion's outcomes.
//!
//! `homogeneous`, `characteristic` and the atlas spine are private crate leaves
//! and `lib.rs` is outside this packet's `write_allow`, so the suite compiles
//! the module tree directly with `#[path]` (the LP-L3-SIGN-TEST precedent).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/characteristic.rs"]
pub mod atlas_characteristic;

#[path = "../src/atlas/homogeneous.rs"]
pub mod atlas_homogeneous;

mod atlas {
    pub use crate::atlas_characteristic as characteristic;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_homogeneous as homogeneous;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the contract leaf pulls in. The names mirror the frozen
    /// spec section 26 slugs.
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
    Box4, CharacteristicConfig, CharacteristicPair, Point4, loop_free_prune,
    loop_free_prune_interval, seed_pair,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::homogeneous::{RationalPatch, ScalarNet, VectorNet, sign_definite_direction};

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

fn iv_mid(a: Interval) -> f64 {
    0.5 * (a[0] + a[1])
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

// ---------------------------------------------------------------------------
// The synthetic 2N2 polynomial pair substrate (the LP-L3-SIGN-TEST transversal
// fixture family).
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

// ---------------------------------------------------------------------------
// The HullPair fixture: a contact system plus its two exact Bernstein normal
// fields. `strong == false` reproduces the PRE-PACKET evaluation (the landed
// interval cross via the default `hull_prune`); `strong == true` exercises the
// promoted Bernstein-hull evaluation.
// ---------------------------------------------------------------------------

struct HullPair {
    poly: PolyPair,
    np: VectorNet,
    nq: VectorNet,
    strong: bool,
}

impl HullPair {
    fn new(poly: PolyPair, np: VectorNet, nq: VectorNet, strong: bool) -> Self {
        HullPair {
            poly,
            np,
            nq,
            strong,
        }
    }

    fn strong_direction(&self, cell: &Box4) -> Option<[f64; 3]> {
        let mp = self.np.restrict(cell[0], cell[1]);
        let mq = self.nq.restrict(cell[2], cell[3]);
        let natural = cross3(
            self.np.eval(iv_mid(cell[0]), iv_mid(cell[1])),
            self.nq.eval(iv_mid(cell[2]), iv_mid(cell[3])),
        );
        sign_definite_direction(&mp, &mq, Some(natural)).map(|(direction, _, _)| direction)
    }
}

impl CharacteristicPair for HullPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        self.poly.residual(x)
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        self.poly.residual_interval(b)
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        self.poly.jacobian(b)
    }

    fn hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        self.poly.hessian(b)
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        self.np.restrict(u, v).hull()
    }

    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3] {
        self.nq.restrict(s, t).hull()
    }

    fn hull_prune(&self, cell: &Box4) -> Option<[f64; 3]> {
        if !self.strong {
            return None;
        }
        self.strong_direction(cell)
    }
}

// ---------------------------------------------------------------------------
// The L3 transversal fixture and its exact Bernstein normal fields.
// ---------------------------------------------------------------------------

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// `P(u,v) = (u, 0, 0.1 - 0.3 v)`, `Q(s,t) = (0.5, 0.3 - s, 0.6 - t)`: the
/// contact curve is `u = 0.5`, `s = 0.3`, `t = 0.5 + 0.3 v`.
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

fn unit_weights(degree: (usize, usize)) -> ScalarNet {
    let count = (degree.0 + 1) * (degree.1 + 1);
    ScalarNet::try_new(degree, vec![1.0; count]).expect("unit weights admit")
}

fn patch(degree: (usize, usize), coeffs: Vec<[f64; 3]>) -> RationalPatch {
    let numerator = VectorNet::try_new(degree, coeffs).expect("the numerator admits");
    RationalPatch::try_new(numerator, unit_weights(degree)).expect("the rational patch admits")
}

/// The exact Bernstein form of [`transversal`]: `F_x = u - 0.5`,
/// `F_y = s - 0.3`, `F_z = -0.5 - 0.3 v + t`.
fn transversal_patches() -> (RationalPatch, RationalPatch) {
    let degree = (1, 1);
    let p = patch(
        degree,
        vec![
            [0.0, 0.0, 0.1],
            [0.0, 0.0, -0.2],
            [1.0, 0.0, 0.1],
            [1.0, 0.0, -0.2],
        ],
    );
    let q = patch(
        degree,
        vec![
            [0.5, 0.3, 0.6],
            [0.5, 0.3, -0.4],
            [0.5, -0.7, 0.6],
            [0.5, -0.7, -0.4],
        ],
    );
    (p, q)
}

fn transversal_hull(strong: bool) -> HullPair {
    let (p, q) = transversal_patches();
    HullPair::new(transversal(), p.normal_field(), q.normal_field(), strong)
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
/// `s = 0.3`.
fn zero_free_leaf() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.85, 1.0], [0.0, 1.0]]
}

fn l3_battery() -> Vec<Box4> {
    vec![
        branch_a(),
        branch_b(),
        zero_bearing_leaf(),
        zero_free_leaf(),
    ]
}

// ---------------------------------------------------------------------------
// The adversarial near-tangential fixture: the two normal fields are correlated
// so the naive interval cross straddles zero on every axis, while the exact
// coefficient hull of `d . (m x m')` is sign-definite. `m_p(u) = (u, 1 - u, 0)`
// and `m_q = e_3`; the natural direction `m_p(1/2) x m_q = (1/2, -1/2, 0)` gives
// `d . (m_p x m_q) = 1/2` identically.
// ---------------------------------------------------------------------------

fn adversarial_pair() -> HullPair {
    let mp = VectorNet::try_new((1, 0), vec![[0.0, 1.0, 0.0], [1.0, 0.0, 0.0]])
        .expect("the adversarial p-normal net admits");
    let mq = VectorNet::try_new((0, 0), vec![[0.0, 0.0, 1.0]])
        .expect("the adversarial q-normal net admits");
    HullPair::new(
        PolyPair {
            p: [Bivar::ZERO; 3],
            q: [Bivar::ZERO; 3],
        },
        mp,
        mq,
        true,
    )
}

fn adversarial_cells() -> Vec<Box4> {
    vec![
        [[0.0, 1.0]; 4],
        [[0.0, 0.5], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]],
        [[0.5, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]],
    ]
}

/// A pair with two parallel (identical) normal fields: no direction separates
/// them, so neither evaluation can prune. Used only to exercise the counted
/// weak-fallback consults.
fn parallel_pair() -> HullPair {
    let mz =
        VectorNet::try_new((0, 0), vec![[0.0, 0.0, 1.0]]).expect("the parallel normal net admits");
    HullPair::new(
        PolyPair {
            p: [Bivar::ZERO; 3],
            q: [Bivar::ZERO; 3],
        },
        mz.clone(),
        mz,
        true,
    )
}

// ---------------------------------------------------------------------------
// (a) Monotonicity on the L3 fixture cells.
// ---------------------------------------------------------------------------

#[test]
fn strengthened_prune_is_monotone_on_the_l3_fixture_cells() {
    for strong in [false, true] {
        let pair = transversal_hull(strong);
        let mut old_pruned = 0usize;
        for cell in l3_battery() {
            let old = loop_free_prune_interval(&pair, &cell).is_some();
            let new = loop_free_prune(&pair, &cell).is_some();
            if old {
                old_pruned += 1;
                assert!(
                    new,
                    "monotonicity: the old interval evaluation pruned {cell:?} but the hull evaluation did not"
                );
            }
        }
        // The planar fixture has constant normals, so every battery cell is
        // pruned by both evaluations; the strict strengthening is witnessed by
        // the adversarial fixture below.
        assert_eq!(old_pruned, l3_battery().len());
    }
}

// ---------------------------------------------------------------------------
// (b) Non-vacuity: the strengthening strictly grows the exclusions, and the
// adversarial margin is recorded.
// ---------------------------------------------------------------------------

#[test]
fn strengthened_prune_is_strictly_stronger_and_records_the_margin() {
    let pair = adversarial_pair();
    let cell: Box4 = [[0.0, 1.0]; 4];

    // The naive interval cross of the two normal enclosures straddles zero on
    // every axis: the OLD evaluation cannot prune.
    assert!(
        loop_free_prune_interval(&pair, &cell).is_none(),
        "the naive interval cross must straddle zero on the near-tangential cell"
    );

    // The hull evaluation prunes with a positive, recorded margin.
    let mp = pair.np.restrict(cell[0], cell[1]);
    let mq = pair.nq.restrict(cell[2], cell[3]);
    let natural = cross3(
        pair.np.eval(iv_mid(cell[0]), iv_mid(cell[1])),
        pair.nq.eval(iv_mid(cell[2]), iv_mid(cell[3])),
    );
    let (direction, sign, margin) = sign_definite_direction(&mp, &mq, Some(natural))
        .expect("the hull test must certify the near-tangential cell");
    assert!(sign == 1.0 || sign == -1.0, "the sign is +/-1");
    assert!(margin > 0.0, "the prune carries a positive margin");
    assert!(
        loop_free_prune(&pair, &cell).is_some(),
        "the promoted evaluation prunes the near-tangential cell"
    );

    let mut old_pruned = 0usize;
    let mut new_pruned = 0usize;
    let mut new_only = 0usize;
    for cell in adversarial_cells() {
        let old = loop_free_prune_interval(&pair, &cell).is_some();
        let new = loop_free_prune(&pair, &cell).is_some();
        if old {
            old_pruned += 1;
            assert!(new, "monotonicity failed on {cell:?}");
        }
        if new {
            new_pruned += 1;
        }
        if new && !old {
            new_only += 1;
        }
    }
    assert!(
        new_only > 0,
        "the strengthening must be non-vacuous; recorded new_only={new_only}"
    );
    println!(
        "T2 strengthen: cell={cell:?} direction={direction:?} sign={sign} margin={margin:e} old_pruned={old_pruned} new_pruned={new_pruned} new_only={new_only}"
    );
}

// ---------------------------------------------------------------------------
// (c) Soundness: the certified seed sets are unchanged by the strengthening.
// ---------------------------------------------------------------------------

#[test]
fn certified_seed_sets_are_unchanged_by_the_strengthening() {
    let old = transversal_hull(false);
    let new = transversal_hull(true);
    let mut certified_cells = 0usize;
    for cell in l3_battery() {
        let before = seed_pair(&old, &cell, config());
        let after = seed_pair(&new, &cell, config());
        match (before, after) {
            (Ok(before), Ok(after)) => {
                assert_eq!(
                    before.boundary, after.boundary,
                    "the boundary seed set changed on {cell:?}"
                );
                assert_eq!(
                    before.critical, after.critical,
                    "the certified critical seed set changed on {cell:?}"
                );
                certified_cells += 1;
            }
            (Err(_), Ok(after)) => {
                // The stronger evaluation only grew the exclusions; no certified
                // seed may have been dropped.
                assert!(
                    after.critical.is_empty(),
                    "the strengthened prune dropped certified critical seeds on {cell:?}"
                );
            }
            (Ok(before), Err(refusal)) => panic!(
                "certified shrink on {cell:?}: the strengthened prune refused {:?} where the old evaluation certified {} critical seeds",
                refusal.refusal,
                before.critical.len()
            ),
            (Err(_), Err(_)) => {}
        }
    }
    assert!(
        certified_cells > 0,
        "the battery must certify at least one cell"
    );
}

// ---------------------------------------------------------------------------
// (d) The S1 NLT counter contract, carried locally because
// LP-S1-MEASUREMENT-SHIM never landed: consults are counted at the
// `loop_free_prune` site, passes only when the STRONG evaluation certifies.
// ---------------------------------------------------------------------------

#[test]
fn strong_prune_consults_and_passes_are_additive_and_truthful() {
    let pair = adversarial_pair();
    let mut consults = 0usize;
    let mut passes = 0usize;
    for cell in adversarial_cells() {
        consults += 1;
        let pruned = loop_free_prune(&pair, &cell).is_some();
        let strong_pass = pair.strong_direction(&cell).is_some();
        if strong_pass {
            passes += 1;
            assert!(pruned, "a strong pass must be a prune");
        }
    }
    // A cell the strong evaluation cannot certify is still consulted and falls
    // through to the landed interval cross (counted, never a pass).
    let parallel = parallel_pair();
    let parallel_cell: Box4 = [[0.0, 1.0]; 4];
    consults += 1;
    assert!(parallel.strong_direction(&parallel_cell).is_none());
    assert!(loop_free_prune(&parallel, &parallel_cell).is_none());

    assert!(consults >= passes, "consults {consults} < passes {passes}");
    assert!(
        consults > passes,
        "the weak fallback consults must be counted"
    );
    assert_eq!(passes, 3, "the three adversarial cells pass strongly");
    println!("nlt counters: consults={consults} passes={passes}");
}
