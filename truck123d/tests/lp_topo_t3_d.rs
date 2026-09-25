//! TOPO-T3-D required suite — directional `d` for the fold leaf (the B1 rescue,
//! generalized).
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! LP-GATE-1 / LP-TOPO-S1-DODGE / TOPO-T3-P2-G1 suites compile their leaves, so
//! the fixtures drive the real machinery.
//!
//! Coverage (PACKET.md done-when 1, segment 4):
//!
//! (a) the landed `e_{k*}`-first coordinate fold fixture is unchanged: FOLD
//!     certifies on the best-coordinate/fallback rung with the landed direction
//!     `[1,0,0,0]`;
//! (b) the tangent-turning direction `Dτ·τ*` is the normalized tangent-turning
//!     sheet at the leaf centre;
//! (c) a general (non-coordinate) direction certifies the fold H-system through
//!     the explicit ladder core — the generalized `d`, sound for every `d`
//!     (spec §0.2);
//! (d) a leaf whose every coordinate direction fails and whose tangent field is
//!     stationary to first order (the genuine B2 class) returns the typed
//!     `Exhausted` with the full direction record, and the gate records that
//!     record in its census (the B2 detector);
//! (e) the exhausted ladder does not change routing: the landed typed R path is
//!     untouched.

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
    Box4, CharacteristicConfig, CharacteristicPair, FOLD_DIRECTION_LADDER_CAP, FoldDirectionRung,
    FoldOutcome, GateVerdict, Point4, RecursiveGateParams, best_coordinate_direction,
    recursive_certified_gate, t3_fold_leaf, t3_fold_leaf_over, tangent_turning_direction,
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

fn box_(lo: [f64; 4], hi: [f64; 4]) -> Box4 {
    [0, 1, 2, 3].map(|axis| [lo[axis], hi[axis]])
}

/// `P(u,v) = (u, v, (u - 0.5) + 0.001 (v - 0.5)^2)`, `Q(s,t) = (s, t, 0)`.
///
/// The contact curve `u = s = 0.5 - 0.001 (v - 0.5)^2`, `t = v` is a single arc
/// with a strict maximum of `u` at `(0.5, 0.5)`, i.e. a genuine fold. Its
/// cofactor tangent at the fold is `τ = (0, -1, 0, -1)`; the folding
/// coordinates are `u` and `s` (`τ_0 = τ_2 = 0`).
fn fold_pair() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    p[2].c[0][0] = -0.49975;
    p[2].c[0][1] = -0.001;
    p[2].c[0][2] = 0.001;
    p[2].c[1][0] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    PolyPair { p, q }
}

/// `P(u,v) = (u, v, u - 0.5)`, `Q(s,t) = (s, t, 0)`: one straight transverse
/// arc. The cofactor tangent is constant along `Z`, so the tangent field is
/// stationary to first order (`Dτ·τ* = 0`): the genuine B2 class.
fn straight_arc() -> PolyPair {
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

/// `P(u,v) = (u, v, u)`, `Q(s,t) = (s, t, 0)`: the contact curve `u = s = 0`
/// lies ON the 2-face, so the leaf routes to the typed R.
fn seam_pair() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    p[2].c[1][0] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    PolyPair { p, q }
}

/// The fold's extremum `(u, v, s, t) = (0.5, 0.5, 0.5, 0.5)` with a small box.
fn fold_box() -> Box4 {
    box_(
        [0.4990, 0.490, 0.4990, 0.490],
        [0.5010, 0.510, 0.5010, 0.510],
    )
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

// ---------------------------------------------------------------------------
// (a) The landed e_{k*}-first coordinate fold is unchanged.
// ---------------------------------------------------------------------------

#[test]
fn landed_best_coordinate_fold_is_preserved() {
    let pair = fold_pair();
    let cell = fold_box();
    // The S2(2) best coordinate at the centre is e_1 (|τ_1| = 1); it is a
    // degenerate fold (τ_1 is constant), so the ladder falls through to the
    // folding coordinate e_0, exactly as the landed TOPO-T3-P2-G1 fixture.
    let preferred = best_coordinate_direction(&pair, &cell);
    assert_eq!(preferred, [0.0, 1.0, 0.0, 0.0], "best coordinate is e_1");
    match t3_fold_leaf(&pair, &cell, 2, config()) {
        FoldOutcome::Fold(cert) => {
            assert_eq!(cert.direction, [1.0, 0.0, 0.0, 0.0]);
            assert_eq!(cert.rung, FoldDirectionRung::CoordinateFallback);
            assert!(
                cert.attempts >= 2 && cert.attempts <= FOLD_DIRECTION_LADDER_CAP,
                "the ladder is bounded: {cert:?}"
            );
            for axis in 0..4 {
                assert!(
                    (cert.point[axis] - 0.5).abs() < 0.05,
                    "the extremum is near (0.5, 0.5, 0.5, 0.5): {cert:?}"
                );
            }
        }
        other => panic!("the landed fold fixture must certify FOLD, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// (b) The tangent-turning direction Dτ·τ* is the normalized sheet.
// ---------------------------------------------------------------------------

#[test]
fn tangent_turning_direction_is_the_normalized_tangent_sheet() {
    let pair = fold_pair();
    let cell = fold_box();
    let tau = tangent_turning_direction(&pair, &cell).expect("the tangent turns");
    // For the fold fixture h(u,v) = u - 0.49975 - 0.001 v + 0.001 v^2:
    // Dτ·τ* = (-h_vv, h_uv, -h_vv, h_uv) = (-0.002, 0, -0.002, 0), normalized.
    let expected = -1.0 / 2.0_f64.sqrt();
    assert!(close(tau[0], expected, 1.0e-9), "tau_0: {tau:?}");
    assert!(close(tau[1], 0.0, 1.0e-9), "tau_1: {tau:?}");
    assert!(close(tau[2], expected, 1.0e-9), "tau_2: {tau:?}");
    assert!(close(tau[3], 0.0, 1.0e-9), "tau_3: {tau:?}");
    let norm = tau.iter().map(|c| c * c).sum::<f64>().sqrt();
    assert!(close(norm, 1.0, 1.0e-12), "normalized: {norm}");
    // The tangent-turning sheet is orthogonal to the degenerate best coordinate.
    assert!(close(tau[1], 0.0, 1.0e-12));
    // A straight arc has a constant cofactor tangent: the tangent field is
    // stationary to first order and the direction is unavailable (B2).
    assert!(tangent_turning_direction(&straight_arc(), &unit()).is_none());
}

// ---------------------------------------------------------------------------
// (c) A general (non-coordinate) d certifies the fold H-system.
// ---------------------------------------------------------------------------

#[test]
fn the_tangent_rung_certifies_a_general_direction_fold() {
    let pair = fold_pair();
    let cell = fold_box();
    let tangent = tangent_turning_direction(&pair, &cell).expect("the tangent turns");
    // Every d is a sound parameter (spec §0.2): the tangent rung alone closes
    // the H = (G, d·τ) Krawczyk containment on the fold leaf.
    let ladder = [(tangent, FoldDirectionRung::TangentTurning)];
    match t3_fold_leaf_over(&pair, &cell, 2, config(), &ladder) {
        FoldOutcome::Fold(cert) => {
            assert_eq!(cert.rung, FoldDirectionRung::TangentTurning);
            assert_eq!(cert.attempts, 1);
            for axis in 0..4 {
                assert!(close(cert.direction[axis], tangent[axis], 1.0e-12));
                assert!(
                    (cert.point[axis] - 0.5).abs() < 0.05,
                    "the extremum is near (0.5, 0.5, 0.5, 0.5): {cert:?}"
                );
            }
        }
        other => panic!("the tangent rung must certify FOLD, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// (d) The both-directions-degenerate case is the typed Exhausted record (B2).
// ---------------------------------------------------------------------------

#[test]
fn exhausted_ladder_records_every_direction() {
    let pair = straight_arc();
    let cell = unit();
    match t3_fold_leaf(&pair, &cell, 2, config()) {
        FoldOutcome::Exhausted(record) => {
            assert!(record.certified_rung.is_none());
            assert!(record.certified_index.is_none());
            assert_eq!(record.attempts, record.directions.len());
            assert_eq!(record.rungs.len(), record.directions.len());
            // The landed best coordinate is tried first, then the remaining
            // coordinates; the tangent is unavailable (stationary tangent
            // field), so the record has exactly the four coordinate directions.
            assert_eq!(record.directions.len(), 4, "{record:?}");
            assert_eq!(record.rungs[0], FoldDirectionRung::BestCoordinate);
            assert!(
                record
                    .rungs
                    .iter()
                    .skip(1)
                    .all(|rung| *rung == FoldDirectionRung::CoordinateFallback)
            );
            for direction in &record.directions {
                let sum: f64 = direction.iter().map(|c| c * c).sum();
                assert!(close(sum, 1.0, 1.0e-12), "unit coordinate: {direction:?}");
            }
        }
        other => panic!("the stationary-tangent ladder must exhaust, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// (e) The B2 detector reaches the gate census; routing is unchanged.
// ---------------------------------------------------------------------------

#[test]
fn the_gate_records_the_fold_direction_ladder() {
    let gate = recursive_certified_gate(&straight_arc(), &unit(), config(), params());
    assert!(
        gate.census.fold_direction_attempts >= 4,
        "the ladder ran: {:?}",
        gate.census
    );
    assert_eq!(
        gate.census.fold_direction_tangent_certified, 0,
        "the tangent field is stationary: no tangent certificate"
    );
    assert!(
        gate.census.fold_direction_exhausted >= 1,
        "the B2 detector fired: {:?}",
        gate.census
    );
    assert!(
        !gate.census.fold_direction_records.is_empty(),
        "the exhausted leaf carries its direction list"
    );
    let record = &gate.census.fold_direction_records[0];
    assert!(record.certified_rung.is_none());
    assert!(record.attempts >= 4);
    // The straight arc is still certified trace-ready: the exhausted ladder is
    // a non-fold diagnostic and never changes the landed routing.
    assert_eq!(gate.leaves[0].verdict, GateVerdict::Trace);
    assert!(gate.leaves[0].fold.is_none());
}

#[test]
fn exhausted_ladder_leaves_the_typed_r_routing_unchanged() {
    // The seam fixture's contact curve lies on the 2-face: the landed typed R
    // fallback. The fold-directory machinery is purely additive and does not
    // turn this into a certificate.
    let gate = recursive_certified_gate(&seam_pair(), &unit(), config(), params());
    assert!(
        gate.leaves
            .iter()
            .any(|leaf| leaf.verdict == GateVerdict::Residual),
        "the seam leaf routes to R: {:?}",
        gate.leaves
    );
}

#[test]
fn the_ladder_is_deterministic_across_runs() {
    let pair = fold_pair();
    let cell = fold_box();
    let first = t3_fold_leaf(&pair, &cell, 2, config());
    let second = t3_fold_leaf(&pair, &cell, 2, config());
    assert_eq!(first, second, "the ladder is deterministic");
}
