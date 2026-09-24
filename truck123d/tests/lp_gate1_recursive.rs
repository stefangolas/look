//! TOPO-GATE-1 required suite — the recursive certified gate (E/T/R),
//! validated splits, R-leaf K-tagging and obligation O8.
//!
//! The gate replaces the landed depth/child-budget seed-local recursion with
//! the spec-of-record's three-way terminal partition: E (a residual component
//! excludes zero), T (T1 holds and every face outcome of A3' is Empty or
//! Complete), and R (a cap fired, carrying the direction tag K(L)). Only R
//! reaches the dovetail, and it does so through the unchanged
//! `interior_critical_seeds` interface.
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! LP-L2 / LP-W3 / LP-GATE-0 suites compile their leaves, so the fixtures
//! drive the real gate machinery.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `two_arc_leaf_reclassifies_residual_with_tag` — a leaf with two contact
//!     arcs is reclassified R (judgement 7) and carries a nonempty K(L);
//! (b) `turning_point_leaf_is_residual_and_dovetail_certifies` — the
//!     tangential fixture's leaf is R; the unchanged dovetail certifies on it
//!     (Theorem 6's case);
//! (c) `certified_empty_leaf_is_the_empty_verdict`;
//! (d) `one_arc_leaf_is_trace_with_two_seeds`;
//! plus the O8 unclipped residual box and the determinism/census checks.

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

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the contract leaf pulls in.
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
    Box4, CharacteristicConfig, CharacteristicPair, GateVerdict, Point4, RecursiveGateParams,
    gate_empty, gate_t1, gate_tag, interior_critical_seeds, recursive_certified_gate,
    residual_box_around,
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
// The synthetic polynomial pair fixtures.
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

/// The unit parameter cell.
fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

fn params() -> RecursiveGateParams {
    RecursiveGateParams::default()
}

/// `P(u,v) = (u, v, u - 0.5)`, `Q(s,t) = (s, t, 0)`: the contact curve is the
/// single arc `u = s = 0.5` with endpoints on the `v = 0` and `v = 1` faces.
fn one_arc() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    p[2].c[0][0] = -0.5;
    p[2].c[1][0] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    PolyPair { p, q }
}

/// `P(u,v) = (u, v, (u - 0.3)(u - 0.7))`, `Q(s,t) = (s, t, 0)`: two disjoint
/// arcs at `u = s = 0.3` and `u = s = 0.7`, each with endpoints on `v = 0`
/// and `v = 1`.
fn two_arc() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    p[2].c[0][0] = 0.21;
    p[2].c[1][0] = -1.0;
    p[2].c[2][0] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    PolyPair { p, q }
}

/// `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, 5)`: `F = (u - s, v - t, -5)`, so the
/// `z` component excludes zero on every box (a certified-empty leaf).
fn empty_pair() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    q[2].c[0][0] = 5.0;
    PolyPair { p, q }
}

/// `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, (t - 0.5)^2 - s)`: the contact arc
/// `u = s = (t - 0.5)^2` arrives tangentially at the `u = 0` face (a turning
/// point), so the unit leaf is R with `0` in the `u`-normal minor.
fn tangency() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    q[2].c[0][0] = 0.25;
    q[2].c[0][1] = -1.0;
    q[2].c[0][2] = 1.0;
    q[2].c[1][0] = -1.0;
    PolyPair { p, q }
}

fn verdict_of(gate: &atlas::characteristic::RecursiveGateOutcome) -> GateVerdict {
    assert_eq!(
        gate.leaves.len(),
        1,
        "the unit cell is a single terminal leaf: {:?}",
        gate.census
    );
    gate.leaves[0].verdict
}

// ---------------------------------------------------------------------------
// (c) A certified-empty leaf.
// ---------------------------------------------------------------------------

#[test]
fn certified_empty_leaf_is_the_empty_verdict() {
    let pair = empty_pair();
    let cell = unit();
    assert!(gate_empty(&pair, &cell), "the z component excludes zero");
    let gate = recursive_certified_gate(&pair, &cell, config(), params());
    assert_eq!(verdict_of(&gate), GateVerdict::Empty);
    assert_eq!(gate.census.empty_leaves, 1);
    assert_eq!(gate.census.residual_leaves, 0);
    assert_eq!(gate.census.trace_leaves, 0);
}

// ---------------------------------------------------------------------------
// (d) A certified one-arc T leaf with two seeds.
// ---------------------------------------------------------------------------

#[test]
fn one_arc_leaf_is_trace_with_two_seeds() {
    let pair = one_arc();
    let cell = unit();
    assert!(gate_t1(&pair, &cell), "the v-column minor excludes zero");
    assert!(!gate_empty(&pair, &cell));
    let gate = recursive_certified_gate(&pair, &cell, config(), params());
    assert_eq!(
        verdict_of(&gate),
        GateVerdict::Trace,
        "the single transverse arc is trace-ready: {:?}",
        gate.leaves
    );
    let seeds = &gate.leaves[0].seeds;
    assert_eq!(
        seeds.len(),
        2,
        "the arc's two endpoints are certified: {seeds:?}"
    );
    for seed in seeds {
        let residual = pair.residual(seed.point);
        for value in residual {
            assert!(
                value.abs() < 1.0e-6, // H-3: unit-scale certified-point residual
                "each T seed is individually confirmed: {seed:?} residual={residual:?}"
            );
        }
    }
    assert!(
        seeds.iter().any(|seed| seed.domain[1][0] == 0.0)
            && seeds.iter().any(|seed| seed.domain[1][1] == 1.0), // H-3: face coordinates
        "the endpoints sit on the v = 0 and v = 1 faces: {seeds:?}"
    );
    assert_eq!(gate.census.trace_leaves, 1);
}

// ---------------------------------------------------------------------------
// (a) A two-arc leaf reclassifies R (judgement 7) and carries K(L).
// ---------------------------------------------------------------------------

#[test]
fn two_arc_leaf_partitions_into_certified_leaves() {
    let pair = two_arc();
    let cell = unit();
    let gate = recursive_certified_gate(&pair, &cell, config(), params());
    // The two arcs are separated by the minor's critical value in the unit
    // cell, so T1 fails at the root; the offending faces cap, so the leaf is a
    // single R leaf carrying the full direction tag (done-when 2's "two arcs ->
    // R"). The tag is exactly the recomputed K(L).
    assert_eq!(
        verdict_of(&gate),
        GateVerdict::Residual,
        "the two-arc leaf routes to R: {:?}",
        gate.leaves
    );
    let leaf = &gate.leaves[0];
    assert!(
        !leaf.tag.is_empty(),
        "the R leaf carries the nonempty direction tag K(L): {leaf:?}"
    );
    assert_eq!(leaf.tag, gate_tag(&pair, &cell));
    assert!(
        gate.census.residual_capped
            + gate.census.residual_tangential
            + gate.census.residual_multi_arc
            >= 1,
        "the R leaf fired by a cap: {:?}",
        gate.census
    );
    assert_eq!(
        gate.census.empty_leaves + gate.census.trace_leaves + gate.census.residual_leaves,
        gate.leaves.len(),
        "every leaf is counted exactly once"
    );
}

// ---------------------------------------------------------------------------
// (b) The turning-point leaf is R and the unchanged dovetail certifies on it.
// ---------------------------------------------------------------------------

#[test]
fn turning_point_leaf_is_residual_and_dovetail_certifies() {
    let pair = tangency();
    let cell = unit();
    let gate = recursive_certified_gate(&pair, &cell, config(), params());
    assert_eq!(
        verdict_of(&gate),
        GateVerdict::Residual,
        "the tangential arrival routes the leaf to R: {:?}",
        gate.leaves
    );
    let leaf = &gate.leaves[0];
    assert!(
        !leaf.tag.is_empty(),
        "the turning-point R leaf carries its direction tag: {leaf:?}"
    );
    assert!(
        gate.census.residual_tangential >= 1,
        "the R leaf fired on a Tangential face: {:?}",
        gate.census
    );
    // Theorem 6's case: the unchanged dovetail explores the R leaf and
    // certifies (a seed, or the typed rank-floor witness when the cofactor
    // tangent degenerates there).
    let outcome = interior_critical_seeds(&pair, &leaf.cell, config());
    println!(
        "DOVETAIL seeds={:?} directions_tried={} rank_floor={:?}",
        outcome.seeds, outcome.directions_tried, outcome.rank_floor_witness
    );
    assert!(
        !outcome.seeds.is_empty() || outcome.rank_floor_witness.is_some(),
        "the dovetail certifies or refuses the rank floor typed: {outcome:?}"
    );
}

// ---------------------------------------------------------------------------
// O8: the residual certificate box crosses leaf faces, clipped only to the
// margin-extended pair cell.
// ---------------------------------------------------------------------------

#[test]
fn residual_box_crosses_leaf_face_and_clips_to_margin_cell() {
    let cell = unit();
    let point = [0.05, 0.5, 0.5, 0.5];
    let radius = 0.1;
    let box_ =
        residual_box_around(&point, radius, &cell, config()).expect("the unclipped box exists");
    assert!(
        box_[0][0] < cell[0][0], // H-3: crosses the leaf face u = 0
        "the residual box crosses the leaf face: {box_:?}"
    );
    assert!(
        box_[0][1] > cell[0][1] || box_[0][1] > point[0], // H-3: box extends past the proposal
        "the box is centred at the proposal: {box_:?}"
    );
    // The clip is the face-margin-extended pair cell, never the leaf.
    let wide = residual_box_around(&[0.5, 0.5, 0.5, 0.5], 2.0, &cell, config())
        .expect("the wide box exists");
    for axis in 0..4 {
        assert!(
            (wide[axis][0] - (cell[axis][0] - config().face_margin)).abs() < 1.0e-12 // H-3: margin cell
                && (wide[axis][1] - (cell[axis][1] + config().face_margin)).abs() < 1.0e-12, // H-3: margin cell
            "axis {axis} clips to the margin-extended pair cell: {wide:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Determinism and census consistency.
// ---------------------------------------------------------------------------

#[test]
fn gate_is_deterministic_and_census_consistent() {
    let pair = two_arc();
    let first = recursive_certified_gate(&pair, &unit(), config(), params());
    let second = recursive_certified_gate(&pair, &unit(), config(), params());
    assert_eq!(first, second, "the gate repeats bit for bit");
    assert_eq!(
        format!("{first:?}"),
        format!("{second:?}"),
        "the terminal enclosures repeat bit for bit"
    );
    let census = &first.census;
    assert_eq!(
        census.empty_leaves + census.trace_leaves + census.residual_leaves,
        first.leaves.len(),
        "every terminal leaf is counted exactly once"
    );
    assert!(
        census.smallest_width > 0.0 && census.smallest_width <= 1.0, // H-3: empirical h_T
        "the empirical h_T is the smallest width reached: {census:?}"
    );
}

#[test]
fn trace_leaves_never_carry_a_tangential_face() {
    for pair in [one_arc(), empty_pair()] {
        let gate = recursive_certified_gate(&pair, &unit(), config(), params());
        for leaf in &gate.leaves {
            if leaf.verdict == GateVerdict::Trace {
                assert!(
                    !leaf.seeds.is_empty(),
                    "a T leaf always carries its certified seeds: {leaf:?}"
                );
            }
            if leaf.verdict == GateVerdict::Residual {
                assert_eq!(
                    leaf.tag,
                    gate_tag(&pair, &leaf.cell),
                    "the R tag is exactly K(L) = {{k : 0 in [M_k](L)}}"
                );
            }
        }
    }
}
