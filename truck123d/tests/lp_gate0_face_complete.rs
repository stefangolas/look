//! TOPO-GATE-0-FACE-COMPLETE required suite — complete per-face root lists
//! with no `Nontransverse` loop abort.
//!
//! The recursive certified gate (TOPO-GATE-1) consumes a three-way face
//! outcome: certified-empty | complete certified root list | typed failure.
//! Before this packet the face solve satisfied neither half: it carried at most
//! ONE root per face and ABORTED the eight-face loop on the first tangential
//! arrival. This suite pins the generalization:
//!
//! * a face crossed twice is solved to its COMPLETE certified root list (the
//!   old single-root solve certifies one, the complete solve certifies both);
//! * a tangential face is recorded PER FACE and the remaining faces are still
//!   solved and their roots certified;
//! * the legacy `solve_face` verdict is the first complete root, so the
//!   generalization is strict (every old verdict survives with more roots).
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! LP-L2 / LP-W3 / LP-ADM-2N2 suites compile their leaves, so the fixtures
//! drive the real seed machinery.
//!
//! Coverage (PACKET.md contract 6):
//!
//! (a) `two_root_face_certifies_both_disjoint_enclosures`;
//! (b) `tangential_face_does_not_abort_the_remaining_faces`;
//! (c) `legacy_single_root_is_the_first_complete_root` and the fixture
//!     determinism check.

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
    BoundarySeed, Box4, CharacteristicConfig, CharacteristicPair, FaceSolve, Point4,
    boundary_seeds, solve_face, solve_face_counted,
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

/// Whether two certified enclosures are disjoint on at least one axis (the
/// certified subdivision partition's disjointness, asserted without reaching
/// the leaf's private `enclosures_intersect`).
fn boxes_disjoint(left: &Box4, right: &Box4) -> bool {
    (0..4).any(|axis| left[axis][1] < right[axis][0] || right[axis][1] < left[axis][0])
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

/// `F = (u - s, t - 0.5, (u - 0.3)(u - 0.7))` with `P = (u, -0.5, u^2 - u +
/// 0.21)` and `Q = (s, -t, 0)`. On the face `v = 0` (face index 2) the free
/// system has the TWO isolated transversal roots
/// `(u, s, t) = (0.3, 0.3, 0.5)` and `(0.7, 0.7, 0.5)`; the same two roots sit
/// on `v = 1` (face index 3). The old single-root solve certifies one; the
/// complete solve certifies both.
fn two_root() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][0] = -0.5;
    p[2].c[0][0] = 0.21;
    p[2].c[1][0] = -1.0;
    p[2].c[2][0] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = -1.0;
    PolyPair { p, q }
}

/// `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, (t - 0.5)^2 - s)`: the contact arc
/// `u = (v - 0.5)^2` arrives tangentially at the face `u = 0` (face index 0),
/// while faces `v = 0` and `v = 1` carry strictly interior transversal roots.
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

/// The face index of `v = 0` in the eight-face loop: `axis = 1`, `side = 0`.
const FACE_V0: usize = 2;
/// The face index of `v = 1` in the eight-face loop.
const FACE_V1: usize = 3;

// ---------------------------------------------------------------------------
// (6a) A face with TWO transversal roots: the old code certifies one, the new
// code certifies both, with disjoint certified enclosures.
// ---------------------------------------------------------------------------

#[test]
fn two_root_face_certifies_both_disjoint_enclosures() {
    let pair = two_root();
    let cell = unit();

    // The legacy single-root solve returns exactly one certified root on v = 0.
    let legacy = solve_face(&pair, &cell, 1, 0.0, config());
    let FaceSolve::Root {
        point: legacy_point,
        ..
    } = legacy
    else {
        panic!("the face carries transversal roots, the old solve certifies one: {legacy:?}");
    };
    assert!(
        legacy_point[1] == 0.0,
        "the legacy root sits on the fixed face: {legacy_point:?}"
    );

    // The complete solve certifies BOTH roots on the same face.
    let outcome = boundary_seeds(&pair, &cell, config());
    let face_v0: Vec<&BoundarySeed> = outcome.seeds.iter().filter(|s| s.face == FACE_V0).collect();
    assert_eq!(
        face_v0.len(),
        2,
        "the complete per-face list carries both transversal roots: {:?}",
        outcome.seeds
    );
    assert_eq!(
        outcome.face_outcomes.len(),
        8,
        "all eight faces are recorded as per-face outcomes"
    );
    assert_eq!(
        outcome.face_outcomes[FACE_V0].roots.len(),
        2,
        "the v = 0 face outcome carries the complete list"
    );
    assert!(
        !outcome.face_outcomes[FACE_V0].nontransverse,
        "a face with two regular roots is not tangential"
    );
    assert!(
        outcome.nontransverse.is_none(),
        "the two-root pair has no tangential face"
    );

    // Each certified root is individually confirmed and on the fixed face.
    for seed in &face_v0 {
        assert!(
            seed.domain[1][0] == 0.0 && seed.domain[1][1] == 0.0,
            "the face coordinate stays fixed: {seed:?}"
        );
        let residual = pair.residual(seed.point);
        for value in residual {
            assert!(
                value.abs() < 1.0e-6, // H-3: unit-scale certified-point residual, not a length
                "each certified root is individually confirmed: {seed:?} residual={residual:?}"
            );
        }
        // The known roots are the two quadratic zeros.
        assert!(
            (seed.point[0] - 0.3).abs() < 1.0e-4 || (seed.point[0] - 0.7).abs() < 1.0e-4, // H-3: parameter-space location of the known roots
            "the certified point is one of the two known face roots: {seed:?}"
        );
    }

    // The certified enclosures are disjoint (the certified subdivision
    // partition). This is the packet's printed disjointness assertion.
    for i in 0..face_v0.len() {
        for j in (i + 1)..face_v0.len() {
            assert!(
                boxes_disjoint(&face_v0[i].domain, &face_v0[j].domain),
                "the two face enclosures are disjoint: {:?} vs {:?}",
                face_v0[i].domain,
                face_v0[j].domain
            );
        }
    }
    println!(
        "FACE_V0_ENCLOSURES {:?}",
        face_v0
            .iter()
            .map(|seed| (seed.point, seed.domain))
            .collect::<Vec<_>>()
    );

    // The complete list strictly generalizes the legacy verdict: the legacy
    // root is one of the two complete roots.
    assert!(
        face_v0
            .iter()
            .any(|seed| (0..4).all(|axis| (seed.point[axis] - legacy_point[axis]).abs() <= 1.0e-9)), // H-3: same certified root
        "the legacy single root survives inside the complete list"
    );
}

// ---------------------------------------------------------------------------
// (6b) A tangential face is recorded per face; the remaining faces are still
// solved and their roots certified.
// ---------------------------------------------------------------------------

#[test]
fn tangential_face_does_not_abort_the_remaining_faces() {
    let pair = tangency();
    let cell = unit();
    let outcome = boundary_seeds(&pair, &cell, config());

    assert_eq!(
        outcome.faces_solved, 8,
        "the tangential face never aborts the eight-face loop"
    );
    assert_eq!(
        outcome.nontransverse,
        Some(0),
        "the u = 0 tangential arrival is recorded as the first offending face"
    );
    assert!(
        outcome.face_outcomes[0].nontransverse,
        "the tangential face records its own typed outcome"
    );
    assert!(
        outcome.face_outcomes[0].roots.is_empty(),
        "the tangential face certifies no regular root"
    );

    // The remaining faces were still solved and their roots certified. The
    // old code broke at face 0, so it emitted ZERO boundary seeds here.
    let other_face_seeds: Vec<&BoundarySeed> =
        outcome.seeds.iter().filter(|s| s.face != 0).collect();
    assert!(
        other_face_seeds.len() >= 2,
        "the tangential face must not suppress the remaining certified roots: {:?}",
        outcome.seeds
    );
    let v0: Vec<&BoundarySeed> = outcome.seeds.iter().filter(|s| s.face == FACE_V0).collect();
    let v1: Vec<&BoundarySeed> = outcome.seeds.iter().filter(|s| s.face == FACE_V1).collect();
    assert!(
        !v0.is_empty() && !v1.is_empty(),
        "both transversal faces v = 0 and v = 1 certify roots: {:?}",
        outcome.seeds
    );
    for seed in v0.iter().chain(v1.iter()) {
        let residual = pair.residual(seed.point);
        for value in residual {
            assert!(
                value.abs() < 1.0e-6, // H-3: unit-scale certified-point residual
                "each surviving root is individually confirmed: {seed:?} residual={residual:?}"
            );
        }
    }
    println!(
        "TANGENTIAL_FACE_SEEDS {:?}",
        outcome
            .seeds
            .iter()
            .map(|seed| (seed.face, seed.point))
            .collect::<Vec<_>>()
    );

    // The seed stage still refuses with the same typed boundary code: the
    // verdict is unchanged, only the root list is complete.
    let failure = atlas::characteristic::seed_pair(&pair, &cell, config())
        .expect_err("the tangency still refuses the pair");
    assert_eq!(
        failure.refusal,
        atlas::characteristic::SeedRefusal::BoundaryNontransverse { face: 0 }
    );
}

// ---------------------------------------------------------------------------
// Strict-generalization consistency: the legacy single-root solve is the first
// terminal event of the complete solve, and the whole pipeline is deterministic.
// ---------------------------------------------------------------------------

#[test]
fn legacy_single_root_is_the_first_complete_root() {
    let pair = two_root();
    let cell = unit();
    // The legacy Newton-counted solve and the direct interval solve agree (the
    // landed LP-L2 identity), and both are one of the complete roots.
    let counted = solve_face_counted(&pair, &cell, 1, 0.0, config());
    let direct = solve_face(&pair, &cell, 1, 0.0, config());
    assert_eq!(
        counted.0, direct,
        "the Newton-counted and direct legacy solves agree"
    );
    let FaceSolve::Root { point, .. } = direct else {
        panic!("the face certifies a legacy root");
    };
    let outcome = boundary_seeds(&pair, &cell, config());
    assert!(
        outcome.face_outcomes[FACE_V0]
            .roots
            .iter()
            .any(|root| (0..4).all(|axis| (root.point[axis] - point[axis]).abs() <= 1.0e-9)), // H-3: same certified root
        "the legacy root is a member of the complete root list"
    );
}

#[test]
fn complete_face_solve_is_deterministic() {
    let pair = two_root();
    let first = boundary_seeds(&pair, &unit(), config());
    let second = boundary_seeds(&pair, &unit(), config());
    assert_eq!(first, second, "the complete solve repeats exactly");
    assert_eq!(
        format!("{first:?}"),
        format!("{second:?}"),
        "the certified enclosures repeat bit for bit"
    );
    assert!(
        first.face_outcomes.len() == 8 && second.face_outcomes.len() == 8,
        "all eight faces are always attempted"
    );
}
