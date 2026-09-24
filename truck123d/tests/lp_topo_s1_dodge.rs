//! TOPO-S1-DODGE required suite â€” the dense dovetailed dodge (S1/S1-C) and the
//! G3 totality invariant.
//!
//! The landed dodge cut the canonical widest axis at the first of the fixed
//! three candidates `{m, m Â± w/8}` whose internal face outcome was not
//! Tangential. Per spec S1-C a fixed finite list fails whenever
//! `|Bad_k(X)| >= 3`, which is typical at shallow depth; the depth-â‰¤3 R leaves
//! on the hard pairs are the expected behaviour of that incomplete dodge, not
//! evidence about the geometry. This packet replaces the fixed list with the
//! spec's dense middle-half sequence, dovetailed with geometrically growing
//! budgets so a never-finishing candidate cannot block a good one.
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! LP-GATE-1 / LP-GATE-0 suites compile their leaves, so the fixtures drive the
//! real dodge machinery.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `dense_sequence_succeeds_where_the_three_candidate_list_refuses` â€” the
//!     landed three-candidate list is the dense sequence's first three; a
//!     synthetic multi-fold leaf refuses all three and the dense sequence
//!     reaches a good plane;
//! (b) `dovetail_budget_growth_does_not_block_a_good_candidate` â€” a
//!     never-finishing candidate is budget-limited and the good candidate
//!     certifies in a later round (the growth is observable);
//! (c) `totality_every_leaf_carries_exactly_one_verdict_record` â€” every gate
//!     leaf carries exactly one G3 verdict record;
//! (d) `nodes_zero_with_contact_leaf_is_a_totality_violation` â€” the constructed
//!     89/119 bypass fixture fires the nodes=0 assertion;
//! plus the typed budget refusal and the dense-sequence shape.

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
    Box4, CharacteristicConfig, CharacteristicPair, DODGE_MAX_CANDIDATES, GateVerdict, Point4,
    RecursiveGateParams, TotalityConsumer, TotalityLedger, TotalityVerdict, dodge_candidates,
    dovetail_schedule, recursive_certified_gate,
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

// ---------------------------------------------------------------------------
// (a) The dense sequence succeeds where the fixed three-candidate list refuses.
// ---------------------------------------------------------------------------
// (a) The dense sequence succeeds where the fixed three-candidate list refuses.
// ---------------------------------------------------------------------------

/// The landed fixed candidate list `{m, m Â± w/8}` is the dense sequence's first
/// three planes and no more; the spec's dense extension adds `m Â± w/16`,
/// `m Â± 3w/16`, ... A synthetic multi-fold leaf whose `Bad_k(X)` contains the
/// three landed candidates therefore refuses the landed list while the dense
/// sequence reaches a good plane.
#[test]
fn dense_sequence_succeeds_where_the_three_candidate_list_refuses() {
    let (lo, hi) = (0.0_f64, 1.0_f64);
    let candidates = dodge_candidates(lo, hi);
    assert_eq!(
        candidates.len(),
        atlas::characteristic::DODGE_MAX_CANDIDATES,
        "the dense sequence is capped at {DODGE_MAX_CANDIDATES} candidates"
    );
    // The landed fixed list, in its landed order.
    assert_eq!(candidates[0], 0.5, "m first");
    assert_eq!(candidates[1], 0.625, "m + w/8 second");
    assert_eq!(candidates[2], 0.375, "m - w/8 third");
    // The spec's dense extension offsets.
    for offset in [1.0 / 16.0, 3.0 / 16.0, 1.0 / 32.0, 3.0 / 32.0] {
        assert!(
            candidates
                .iter()
                .any(|c| (c - (0.5 + offset)).abs() < 1.0e-15),
            "the dense sequence contains m + {offset}"
        );
        assert!(
            candidates
                .iter()
                .any(|c| (c - (0.5 - offset)).abs() < 1.0e-15),
            "the dense sequence contains m - {offset}"
        );
    }
    // A synthetic multi-fold leaf: the landed three candidates all cross a fold
    // (they miss); the dense sequence reaches the good plane at index 3.
    let schedule = dovetail_schedule(candidates.len(), 4096, 4096 * 8, |index, _budget| {
        Some((index >= 3, 4096))
    });
    assert_eq!(
        schedule.accepted, 3,
        "the dense sequence reaches the good plane the landed list missed"
    );
    assert!(!schedule.budget_exhausted);
    assert_eq!(
        schedule.rounds, 1,
        "the good candidate is reached in round 1"
    );
}

// ---------------------------------------------------------------------------
// (b) A never-finishing candidate does not block a good one.
// ---------------------------------------------------------------------------

#[test]
fn dovetail_budget_growth_does_not_block_a_good_candidate() {
    let base = 4usize;
    let total = 64usize;
    let mut offered: Vec<(usize, usize)> = Vec::new();
    let schedule = dovetail_schedule(2, base, total, |index, budget| {
        offered.push((index, budget));
        if index == 0 {
            // The never-finishing candidate consumes its whole budget.
            Some((false, budget))
        } else {
            // The good candidate certifies only once the budget has grown 4x.
            Some((budget >= base * 4, budget))
        }
    });
    assert_eq!(schedule.accepted, 1, "the good candidate is not blocked");
    assert!(
        schedule.rounds >= 2,
        "the good candidate needed a later dovetail round: {schedule:?}"
    );
    // Budget growth is observable in the offered budgets: the good candidate
    // saw the base budget, then the 4x-grown budget.
    let good: Vec<usize> = offered
        .iter()
        .filter(|(index, _)| *index == 1)
        .map(|(_, budget)| *budget)
        .collect();
    assert_eq!(good, vec![base, base * 4], "the budget grows geometrically");
}

#[test]
fn dovetail_budget_refusal_is_typed_and_bounded() {
    let schedule = dovetail_schedule(16, 1, 3, |_index, budget| Some((false, budget)));
    assert_eq!(schedule.accepted, usize::MAX, "no candidate certified");
    assert!(schedule.budget_exhausted, "the typed dodge_budget refusal");
    assert!(
        schedule.evals <= 4,
        "the cap bounds the evaluations: {schedule:?}"
    );
}

// ---------------------------------------------------------------------------
// (c) G3 totality: exactly one verdict record per consumed leaf.
// ---------------------------------------------------------------------------

#[test]
fn totality_every_leaf_carries_exactly_one_verdict_record() {
    for pair in [one_arc(), two_arc(), empty_pair(), tangency()] {
        let gate = recursive_certified_gate(&pair, &unit(), config(), params());
        assert_eq!(
            gate.census.totality_records.len(),
            gate.leaves.len(),
            "exactly one record per leaf: {:?}",
            gate.census.totality_records
        );
        let mut seen = vec![0usize; gate.leaves.len()];
        for record in &gate.census.totality_records {
            assert_eq!(
                record.consumer,
                TotalityConsumer::RecursiveGatePartition,
                "the gate is the consumer of every gate leaf"
            );
            assert!(record.leaf < gate.leaves.len());
            seen[record.leaf] += 1;
            match gate.leaves[record.leaf].verdict {
                GateVerdict::Empty => assert_eq!(record.verdict, TotalityVerdict::Excluded),
                GateVerdict::Trace => assert_eq!(record.verdict, TotalityVerdict::Certified),
                GateVerdict::Residual => assert_eq!(record.verdict, TotalityVerdict::Residual),
            }
        }
        assert!(
            seen.iter().all(|&count| count == 1),
            "no leaf is double-counted: {seen:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (d) G3 check 3: nodes = 0 with a broad-phase contact leaf is a violation.
// ---------------------------------------------------------------------------

#[test]
#[should_panic(expected = "totality_violation")]
fn nodes_zero_with_contact_leaf_is_a_totality_violation() {
    // The constructed bypass fixture: the 89/119 class -- a candidate whose
    // broad-phase contact leaf exists (3 leaves) but whose gate census is
    // nodes = 0 because the recursive gate was never consulted.
    let mut ledger = TotalityLedger::default();
    let violated = ledger.check_gate_consulted(89, 0, 3);
    // Unreachable in diagnostic builds (the assertion fires first); the release
    // contract returns the typed boolean and records the violation.
    assert!(violated);
    assert_eq!(ledger.violations, 1);
}
