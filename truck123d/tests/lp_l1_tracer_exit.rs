//! LP-L1-TRACER-EXIT required suite — the production tracer reports certified
//! domain exits.
//!
//! The production slab tracer [`continue_trace`] terminates at the domain edge:
//! the boundary-straddling slab is discarded and the march breaks, so a domain
//! exit is indistinguishable from a budget or rank termination and the last
//! certified anchor can sit a full slab from the true face crossing. This
//! packet ports the certified exit pattern of the landed inert census marchers
//! (`endpoint_face4` / `endpoint_enclosure`) into the production tracer:
//! [`TraceOutcome`] gains `exit_face`, `exit_anchor`, `exit_tangent` and
//! `exit_certified`, and the domain-exit arm bisects the straddling slab toward
//! the face before breaking.
//!
//! `characteristic` (through `tangent_tube`) is compiled here directly with
//! `#[path]`, exactly as the 2N2 / 2N3 / 2P / wiring suites compile their
//! leaves, so the fixtures drive the real tracer.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `transversal_trace_reports_a_certified_domain_exit` — a curve that runs
//!     off a face yields `exit_face = Some(_)`, `exit_certified = true` and an
//!     exit anchor within one truncated slab of the face.
//! (b) `closing_loop_still_reports_no_exit` — a loop still closes with no exit
//!     fields.
//! (c) `budget_and_rank_terminations_are_distinguishable_from_an_exit` — budget
//!     and rank terminations stay exit-free and distinguishable.
//! (d) `tracer_exit_is_deterministic` — repeated runs are byte-identical.
//! (e) `tracer_exit_is_wired_into_the_production_tracer` — the new fields and
//!     the bisection appear in the production leaf.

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

use atlas::characteristic::{CharacteristicConfig, CharacteristicPair, Point4, seed_pair};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::tangent_tube::{ContinuationConfig, SeedKind, continue_trace};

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
// The synthetic polynomial pair substrate (the 2N2 / 2N3 fixtures).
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

    fn residual_interval(&self, b: &atlas::characteristic::Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        [
            iv_sub(self.p[0].eval_iv(u, v), self.q[0].eval_iv(s, t)),
            iv_sub(self.p[1].eval_iv(u, v), self.q[1].eval_iv(s, t)),
            iv_sub(self.p[2].eval_iv(u, v), self.q[2].eval_iv(s, t)),
        ]
    }

    fn jacobian(&self, b: &atlas::characteristic::Box4) -> [[Interval; 4]; 3] {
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

    fn hessian(&self, b: &atlas::characteristic::Box4) -> [[[Interval; 4]; 4]; 3] {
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

fn unit() -> atlas::characteristic::Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

fn seed_config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

fn continuation() -> ContinuationConfig {
    ContinuationConfig::default()
}

/// `P(u,v) = (u, 0, 0.1 - 0.3 v)`, `Q(s,t) = (0.5, 0.3 - s, 0.6 - t)`: the
/// contact arc `u = 0.5`, `s = 0.3`, `t = 0.5 + 0.3 v` meets the faces `v = 0`
/// and `v = 1` transversally at interior face points. The system is affine, so
/// the slab chain is exact and the trace runs off the `v = 1` face.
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

/// The 2N1 bump pair: `P(u,v) = (u, v, eps (r^2 - (u - 0.5)^2 - (v - 0.5)^2))`,
/// `Q(s,t) = (s, t, 0)`. The contact set is the closed circle of radius `r`
/// centred at `(0.5, 0.5)`, strictly interior — the trace closes and never
/// reaches the domain edge.
fn bump() -> PolyPair {
    let eps = 1.0_f64;
    let r2 = 0.0625_f64;
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    p[2].c[0][0] = eps * (r2 - 0.5);
    p[2].c[1][0] = eps;
    p[2].c[2][0] = -eps;
    p[2].c[0][1] = eps;
    p[2].c[0][2] = -eps;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    PolyPair { p, q }
}

/// A rank-deficient pair: `P = Q = 0`, so `F = 0` and `DF = 0` everywhere. The
/// cofactor tangent vanishes at every point (the `RankDeficient` signal).
fn degenerate() -> PolyPair {
    PolyPair {
        p: [Bivar::ZERO; 3],
        q: [Bivar::ZERO; 3],
    }
}

/// The boundary seed on the `v = 0` face of the unit box, if the pair has one.
fn low_v_seed(pair: &PolyPair) -> Point4 {
    let seeds = seed_pair(pair, &unit(), seed_config()).expect("the pair seeds");
    seeds
        .boundary
        .iter()
        .find(|seed| seed.point[1] < 0.5)
        .map(|seed| seed.point)
        .expect("a boundary seed on the low-v face")
}

/// The step length of a certified slab (mirrors the leaf's private helper).
fn slab_step(slab: &atlas::tangent_tube::Slab) -> f64 {
    let delta = [
        slab.predictor[0] - slab.start[0],
        slab.predictor[1] - slab.start[1],
        slab.predictor[2] - slab.start[2],
        slab.predictor[3] - slab.start[3],
    ];
    (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2] + delta[3] * delta[3]).sqrt()
}

// ---------------------------------------------------------------------------
// (a) The certified domain exit.
// ---------------------------------------------------------------------------

#[test]
fn transversal_trace_reports_a_certified_domain_exit() {
    let pair = transversal();
    let seed = low_v_seed(&pair);
    let outcome = continue_trace(
        &pair,
        seed,
        SeedKind::Boundary { axis: 1, side: 0 },
        &continuation(),
    );

    assert!(!outcome.closed, "the open transversal trace does not close");
    assert!(!outcome.ambiguous, "the transversal trace is unambiguous");
    assert_eq!(
        outcome.exit_face,
        Some(3),
        "the trace exits through the high-v face (axis 1, side 1)"
    );
    assert!(outcome.exit_certified, "the truncated exit slab is sealed");
    let anchor = outcome.exit_anchor.expect("an exit anchor is recorded");
    let tangent = outcome.exit_tangent.expect("an exit tangent is recorded");
    assert!(
        tangent[1] > 0.0,
        "the exit tangent follows the outward trace direction: {tangent:?}"
    );

    let last_step = outcome
        .slabs
        .last()
        .map(slab_step)
        .expect("the trace certified at least one slab");
    assert!(
        (anchor[1] - 1.0).abs() <= last_step + 1.0e-12, // H-3 same-line opt-out: certified anchor within one truncated slab of the face
        "the exit anchor is within one truncated slab of the face: {anchor:?} step {last_step}"
    );
    assert!(
        anchor[1] <= 1.0 + continuation().slab.domain_margin + 1.0e-12, // H-3 same-line opt-out: the sealed reach stays inside the margin-expanded domain
        "the sealed exit anchor does not overshoot the margin: {anchor:?}"
    );
}

#[test]
fn transversal_backward_trace_exits_through_the_low_v_face() {
    let pair = transversal();
    let seeds = seed_pair(&pair, &unit(), seed_config()).expect("the pair seeds");
    let seed = seeds
        .boundary
        .iter()
        .find(|seed| seed.point[1] > 0.5)
        .map(|seed| seed.point)
        .expect("a boundary seed on the high-v face");
    let outcome = continue_trace(
        &pair,
        seed,
        SeedKind::Boundary { axis: 1, side: 1 },
        &continuation(),
    );

    assert_eq!(
        outcome.exit_face,
        Some(2),
        "the backward trace exits through the low-v face (axis 1, side 0)"
    );
    assert!(outcome.exit_certified, "the backward exit is sealed");
    let anchor = outcome.exit_anchor.expect("an exit anchor is recorded");
    assert!(
        anchor[1] >= -continuation().slab.domain_margin - 1.0e-12, // H-3 same-line opt-out: the sealed reach stays inside the margin-expanded domain
        "the sealed backward exit anchor does not undershoot the margin: {anchor:?}"
    );
}

// ---------------------------------------------------------------------------
// (b) Loop closure is unchanged.
// ---------------------------------------------------------------------------

#[test]
fn closing_loop_still_reports_no_exit() {
    let pair = bump();
    let seeds = seed_pair(&pair, &unit(), seed_config()).expect("the bump seeds");
    assert!(seeds.boundary.is_empty(), "the loop is strictly interior");
    let seed = seeds.critical.first().expect("a critical seed").point;

    let outcome = continue_trace(&pair, seed, SeedKind::Interior, &continuation());
    assert!(
        outcome.closed,
        "the loop must still close by slab containment"
    );
    assert!(!outcome.ambiguous, "the bump loop is unambiguous");
    assert_eq!(outcome.exit_face, None, "a closed loop has no exit face");
    assert_eq!(
        outcome.exit_anchor, None,
        "a closed loop has no exit anchor"
    );
    assert_eq!(
        outcome.exit_tangent, None,
        "a closed loop has no exit tangent"
    );
    assert!(!outcome.exit_certified, "a closed loop is not an exit");
}

// ---------------------------------------------------------------------------
// (c) Budget and rank terminations stay distinguishable.
// ---------------------------------------------------------------------------

#[test]
fn budget_and_rank_terminations_are_distinguishable_from_an_exit() {
    let pair = transversal();
    let seed = low_v_seed(&pair);

    // A budget termination: the step budget is exhausted before any slab.
    let mut budget = continuation();
    budget.slab.max_steps = 0;
    let budgeted = continue_trace(
        &pair,
        seed,
        SeedKind::Boundary { axis: 1, side: 0 },
        &budget,
    );
    assert!(!budgeted.closed, "a budget termination does not close");
    assert_eq!(
        budgeted.exit_face, None,
        "a budget termination is not an exit"
    );
    assert_eq!(budgeted.exit_anchor, None);
    assert_eq!(budgeted.exit_tangent, None);
    assert!(!budgeted.exit_certified);
    assert_eq!(budgeted.steps, 0);

    // A rank termination: the cofactor tangent vanishes at the seed.
    let ranked = continue_trace(
        &degenerate(),
        [0.5, 0.5, 0.5, 0.5],
        SeedKind::Interior,
        &continuation(),
    );
    assert!(ranked.ambiguous, "a rank-deficient seed is ambiguous");
    assert_eq!(ranked.exit_face, None, "a rank termination is not an exit");
    assert_eq!(ranked.exit_anchor, None);
    assert_eq!(ranked.exit_tangent, None);
    assert!(!ranked.exit_certified);

    // The real exit remains distinguishable from both.
    let exited = continue_trace(
        &pair,
        seed,
        SeedKind::Boundary { axis: 1, side: 0 },
        &continuation(),
    );
    assert!(exited.exit_face.is_some());
    assert_ne!(exited.exit_face, budgeted.exit_face);
    assert_ne!(exited.exit_face, ranked.exit_face);
}

// ---------------------------------------------------------------------------
// (d) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn tracer_exit_is_deterministic() {
    let pair = transversal();
    let seed = low_v_seed(&pair);
    let first = continue_trace(
        &pair,
        seed,
        SeedKind::Boundary { axis: 1, side: 0 },
        &continuation(),
    );
    let second = continue_trace(
        &pair,
        seed,
        SeedKind::Boundary { axis: 1, side: 0 },
        &continuation(),
    );
    assert_eq!(first, second);
    assert_eq!(format!("{:?}", first), format!("{:?}", second));

    let bump_pair = bump();
    let bump_seeds = seed_pair(&bump_pair, &unit(), seed_config()).expect("the bump seeds");
    let bump_seed = bump_seeds.critical.first().expect("a critical seed").point;
    let a = continue_trace(&bump_pair, bump_seed, SeedKind::Interior, &continuation());
    let b = continue_trace(&bump_pair, bump_seed, SeedKind::Interior, &continuation());
    assert_eq!(a, b);
}

// ---------------------------------------------------------------------------
// (e) The production wiring.
// ---------------------------------------------------------------------------

#[test]
fn tracer_exit_is_wired_into_the_production_tracer() {
    let source = include_str!("../src/atlas/tangent_tube.rs");
    for present in [
        "exit_face",
        "exit_anchor",
        "exit_tangent",
        "exit_certified",
        "bisect_exit",
        "reach_within",
        "exit_bisection_floor",
    ] {
        assert!(
            source.contains(present),
            "the LP-L1-TRACER-EXIT leaf `{present}` must appear in tangent_tube"
        );
    }
    // The exit arm records the event before the domain-exit break.
    assert!(
        source.contains("outside_domain(&slab.reach"),
        "the domain-exit arm must remain the exit trigger"
    );
}
