//! LP-ADM-2P-SEED-DIAGNOSIS required suite — the seed-stage refusal-code
//! histogram and the per-pair budget counters.
//!
//! The packet is instrumentation only: the 2N2 `SeedRefusal::code()`
//! vocabulary is aggregated into an order-stable per-code histogram and each
//! refused pair records `(candidate, code, directions, proposals, accepts)`.
//! This suite proves the histogram builder, the deterministic renderer and the
//! per-pair formatter against real 2N2 refusals driven by the synthetic
//! bump/transversal fixture substrate; the corpus measurement is the
//! `loop/scripts/seed_refusal_diagnosis.py` door run.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-ADM-2B / 2N2 / 2N3 precedent).
//! The `characteristic` leaf (through `tangent_tube`) is compiled under its own
//! `#[path]` alias so the seed fixtures run exactly as they do in the crate.

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
    pub use crate::atlas_tangent_tube::characteristic;
}

#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/exceptions.rs"]
mod exceptions;
#[path = "../src/facade.rs"]
mod facade;
#[path = "../src/gil.rs"]
mod gil;
#[path = "../src/glb_emit.rs"]
mod glb_emit;
#[path = "../src/marshal.rs"]
mod marshal;
#[path = "../src/python.rs"]
mod python;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use atlas::characteristic::{
    CharacteristicConfig, CharacteristicPair, Point4, SeedRefusal, seed_pair,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use bd_bridge::membership::{
    SeedDiag, format_seed_codes, format_seed_diag, seed_refusal_histogram,
};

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

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// `P(u,v) = (u, 0, 0.1 - 0.3 v)`, `Q(s,t) = (0.5, 0.3 - s, 0.6 - t)`: a
/// successful transversal pair (no seed refusal).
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

/// The 2N1 bump pair: a strictly interior closed loop with no boundary seed.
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

/// `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, (t - 0.5)^2 - s)`: the contact arc
/// arrives tangentially at the face `u = 0`, so the seed stage refuses
/// `boundary_nontransverse`.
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

/// Two parallel disjoint planes `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, 1)`:
/// no boundary root exists, the loop-free exit cannot prune, and the cofactor
/// tangent vanishes, so the dovetail stops at `k = 3` with
/// `pair_rank_floor_failed`.
fn parallel_offset() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    q[2].c[0][0] = 1.0;
    PolyPair { p, q }
}

// ---------------------------------------------------------------------------
// (a) The histogram: the real 2N2 refusals drive the order-stable counts.
// ---------------------------------------------------------------------------

#[test]
fn seed_refusals_drive_the_order_stable_histogram() {
    // Successful bump/transversal pairs contribute NO refusal code.
    seed_pair(&bump(), &unit(), config()).expect("the bump pair seeds");
    seed_pair(&transversal(), &unit(), config()).expect("the transversal pair seeds");

    let tangency = seed_pair(&tangency(), &unit(), config()).expect_err("the tangency must refuse");
    assert_eq!(
        tangency.refusal,
        SeedRefusal::BoundaryNontransverse { face: 0 }
    );
    assert_eq!(tangency.refusal.code(), "boundary_nontransverse");

    let rank = seed_pair(&parallel_offset(), &unit(), config())
        .expect_err("the parallel pair must refuse");
    assert_eq!(rank.refusal.code(), "pair_rank_floor_failed");

    let codes = [tangency.refusal.code(), rank.refusal.code()];
    let histogram = seed_refusal_histogram(&codes);
    assert_eq!(histogram.get("boundary_nontransverse"), Some(&1));
    assert_eq!(histogram.get("pair_rank_floor_failed"), Some(&1));
    assert_eq!(histogram.len(), 2);

    // BTreeMap order is deterministic: boundary_nontransverse < pair_rank...
    assert_eq!(
        format_seed_codes(&histogram),
        "boundary_nontransverse=1,pair_rank_floor_failed=1"
    );
}

// ---------------------------------------------------------------------------
// (b) Every refusal variant maps to its stable slug.
// ---------------------------------------------------------------------------

#[test]
fn every_refusal_variant_maps_to_its_slug() {
    let variants = [
        SeedRefusal::BoundaryNontransverse { face: 0 },
        SeedRefusal::SeedDirectionUnresolved,
        SeedRefusal::PairRankFloorFailed { witness: unit() },
        SeedRefusal::SeedIsolationIncomplete,
        SeedRefusal::BudgetExhausted,
    ];
    let codes: Vec<&'static str> = variants.iter().map(|refusal| refusal.code()).collect();
    let histogram = seed_refusal_histogram(&codes);
    assert_eq!(histogram.len(), 5);
    for refusal in &variants {
        assert_eq!(histogram.get(refusal.code()), Some(&1));
    }
    assert_eq!(
        format_seed_codes(&histogram),
        "boundary_nontransverse=1,budget_exhausted=1,pair_rank_floor_failed=1,\
         seed_direction_unresolved=1,seed_isolation_incomplete=1"
    );
}

// ---------------------------------------------------------------------------
// (c) The per-pair budget counters render as the second trace line.
// ---------------------------------------------------------------------------

#[test]
fn per_pair_budget_counters_render_the_seed_diag_line() {
    let failure =
        seed_pair(&parallel_offset(), &unit(), config()).expect_err("the parallel pair refuses");
    let diag = SeedDiag {
        candidate: 7,
        code: failure.refusal.code(),
        directions: failure.census.directions_tried,
        proposals: failure
            .census
            .critical_seed_boxes_minors
            .max(failure.census.critical_seed_boxes_expanded),
        accepts: failure.census.critical_seed_boxes_minors
            + failure.census.critical_seed_boxes_expanded,
    };
    assert_eq!(diag.code, "pair_rank_floor_failed");
    assert_eq!(
        diag.directions, 3,
        "the rank-floor detector stops at exactly k = 3 directions"
    );
    assert_eq!(diag.proposals, 0, "the rank-deficient cell skips proposals");
    assert_eq!(diag.accepts, 0, "no Krawczyk attempt is reached");
    assert_eq!(
        format_seed_diag(&diag),
        "seed_diag candidate=7 code=pair_rank_floor_failed directions=3 proposals=0 accepts=0"
    );

    // A boundary refusal records the zeroed budget counters (the face solve
    // refuses before the dovetail runs).
    let boundary = seed_pair(&tangency(), &unit(), config()).expect_err("the tangency refuses");
    let boundary_diag = SeedDiag {
        candidate: 0,
        code: boundary.refusal.code(),
        directions: boundary.census.directions_tried,
        proposals: boundary.census.critical_seed_boxes_minors,
        accepts: boundary.census.critical_seed_boxes_expanded,
    };
    assert_eq!(boundary_diag.directions, 0);
    assert_eq!(
        format_seed_diag(&boundary_diag),
        "seed_diag candidate=0 code=boundary_nontransverse directions=0 proposals=0 accepts=0"
    );
}

// ---------------------------------------------------------------------------
// (d) Determinism: the codes and counters are stable across repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn seed_diagnosis_is_deterministic_across_repeated_runs() {
    let first = seed_pair(&parallel_offset(), &unit(), config()).expect_err("first run refuses");
    let second = seed_pair(&parallel_offset(), &unit(), config()).expect_err("second run refuses");
    assert_eq!(first.refusal, second.refusal);
    assert_eq!(
        first.census.directions_tried,
        second.census.directions_tried
    );
    assert_eq!(
        first.census.critical_seed_boxes_minors,
        second.census.critical_seed_boxes_minors
    );
    assert_eq!(
        first.census.critical_seed_boxes_expanded,
        second.census.critical_seed_boxes_expanded
    );

    let first_hist = seed_refusal_histogram(&[first.refusal.code(), "pair_rank_floor_failed"]);
    let second_hist = seed_refusal_histogram(&[second.refusal.code(), "pair_rank_floor_failed"]);
    assert_eq!(first_hist, second_hist);
    assert_eq!(
        format_seed_codes(&first_hist),
        format_seed_codes(&second_hist)
    );
}

// ---------------------------------------------------------------------------
// (e) The instrumentation is wired into the production census path.
// ---------------------------------------------------------------------------

#[test]
fn seed_diagnosis_hooks_are_wired_into_the_census() {
    let source = include_str!("../src/bd_bridge.rs");
    for present in [
        "seed_refusal_histogram",
        "format_seed_codes",
        "format_seed_diag",
        "seed_codes=",
        "seed_diag candidate=",
        "seed_diags",
        "seed_and_project",
    ] {
        assert!(
            source.contains(present),
            "the LP-ADM-2P instrumentation `{present}` must appear in bd_bridge"
        );
    }
}
