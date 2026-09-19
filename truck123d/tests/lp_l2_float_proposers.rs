//! LP-L2-FLOAT-PROPOSERS required suite — the face solve gets the landed
//! "float proposes, interval decides" split.
//!
//! The interior `4 x 4` solve already runs a plain-f64 Newton (`polish`) whose
//! output is only a box proposal for the Krawczyk certificate. The face solve
//! previously ran uniform interval branch-and-bound with `krawczyk3` once per
//! node. This suite pins the new split:
//!
//! * a `3 x 3` float Newton proposes from canonical free-box seeds;
//! * `krawczyk3` + `krawczyk_certifies` decides — a wrong proposal costs one
//!   failed containment check and can never produce a false certificate;
//! * the interval B&B is retained as the fallback arm (exhaustion completeness
//!   and the tangency classifier), never deleted.
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! 2N2 / 2N2R2 / leaf-accounting suites compile their leaves, so the fixtures
//! drive the real seed machinery.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `single_root_face_certifies_via_the_newton_arm` — the Newton arm
//!     certifies and the B&B never runs (node cap never reached).
//! (b) `newton_face_enclosure_is_bit_identical_to_the_interval_arm` — the
//!     certified enclosure equals the direct pre-packet `solve_face` result.
//! (c) `no_root_face_falls_through_to_the_same_typed_outcome` — the fallback
//!     arm is intact and returns the same `None`.
//! (d) `many_root_boundary_set_is_equal_or_grown_and_each_root_confirmed`.
//! (e) `face_solve_is_deterministic_across_repeated_runs`.
//! (f) `float_proposer_counters_are_wired_into_the_census`.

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
    Box4, CharacteristicConfig, CharacteristicPair, FaceSolve, Point4, SeedRefusal, boundary_seeds,
    seed_pair, solve_face, solve_face_counted, solve_face_interval,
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
// The synthetic polynomial pair fixtures (the 2N2 fixture family).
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

/// `P(u,v) = (u, 0, 0.1 - 0.3 v)`, `Q(s,t) = (0.5, 0.3 - s, 0.6 - t)`: the
/// contact arc `u = 0.5`, `s = 0.3`, `t = 0.5 + 0.3 v` meets the faces `v = 0`
/// and `v = 1` transversally at interior face points.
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

/// `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, (t - 0.5)^2 - s)`: the contact arc
/// `u = (v - 0.5)^2` arrives tangentially at the face `u = 0`.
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

/// The 2N1 bump pair: the contact set is a closed circle strictly interior to
/// the cell — no boundary seed exists on any face.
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

/// The face index `v = 0` of the unit cell (`axis = 1`, `side = 0`).
const FACE_V0: usize = 1;

// ---------------------------------------------------------------------------
// (a) The Newton arm certifies; the B&B never reaches its node cap.
// ---------------------------------------------------------------------------

#[test]
fn single_root_face_certifies_via_the_newton_arm() {
    let (solved, census) = solve_face_counted(&transversal(), &unit(), FACE_V0, 0.0, config());
    let FaceSolve::Root { point, .. } = solved else {
        panic!("the transversal face must certify a root: {solved:?}");
    };
    assert_eq!(point[FACE_V0], 0.0, "the face coordinate stays fixed");
    assert!(
        census.newton_proposals >= 1,
        "the float Newton arm must propose: {census:?}"
    );
    assert!(
        census.newton_converged >= 1,
        "the float Newton must converge: {census:?}"
    );
    assert_eq!(
        census.interval_nodes, 0,
        "the Newton arm decides; the interval B&B must not run: {census:?}"
    );
    assert_eq!(
        census.interval_capped, 0,
        "the B&B node cap is never reached: {census:?}"
    );
    assert_eq!(
        census.newton_containment_failed, 0,
        "the first proposal certifies: {census:?}"
    );
}

// ---------------------------------------------------------------------------
// (b) The certified enclosure is bit-identical to the interval-only arm.
// ---------------------------------------------------------------------------

#[test]
fn newton_face_enclosure_is_bit_identical_to_the_interval_arm() {
    let pair = transversal();
    let newton = solve_face_counted(&pair, &unit(), FACE_V0, 0.0, config());
    let interval = solve_face_interval(&pair, &unit(), FACE_V0, 0.0, config());

    let FaceSolve::Root { point, domain } = newton.0 else {
        panic!("the Newton arm must certify on the transversal fixture");
    };
    assert_eq!(
        newton.0, interval.0,
        "the certificate machinery is untouched: only proposal provenance changed"
    );
    // The direct entry point returns the same face solve as the counted one.
    assert_eq!(solve_face(&pair, &unit(), FACE_V0, 0.0, config()), newton.0);

    // The enclosure is a strict interior box around the exact root.
    assert!(domain[FACE_V0][0] == 0.0 && domain[FACE_V0][1] == 0.0);
    assert!(
        point[0] > 0.49 && point[0] < 0.51, // H-3: parameter-space location of the known root u = 0.5
        "the certified point is the known face root: {point:?}"
    );
}

// ---------------------------------------------------------------------------
// (c) A no-root face exhausts to the same typed outcome via the fallback arm.
// ---------------------------------------------------------------------------

#[test]
fn no_root_face_falls_through_to_the_same_typed_outcome() {
    // The face u = 0 is disjoint from the contact arc u = 0.5, so its residual
    // x-component excludes zero and the B&B prunes without a certificate.
    let pair = transversal();
    let (newton, census) = solve_face_counted(&pair, &unit(), 0, 0.0, config());
    let (interval, _) = solve_face_interval(&pair, &unit(), 0, 0.0, config());
    assert!(
        matches!(newton, FaceSolve::None),
        "no root on u = 0: {newton:?}"
    );
    assert_eq!(newton, interval, "the fallback arm is unchanged");
    assert!(
        census.interval_nodes >= 1,
        "the interval fallback ran: {census:?}"
    );
    assert_eq!(census.interval_capped, 0, "the fallback exhausted cleanly");

    // The strictly interior bump circle has no boundary seed on any face; the
    // pre-packet typed outcome is an empty seed set with no refusal.
    let outcome = boundary_seeds(&bump(), &unit(), config());
    assert!(outcome.seeds.is_empty(), "no boundary seed on the bump");
    assert!(outcome.nontransverse.is_none());
}

// ---------------------------------------------------------------------------
// The tangency arm must survive untouched (stop condition).
// ---------------------------------------------------------------------------

#[test]
fn tangency_arm_survives_the_float_proposers() {
    // The contact arc u = (v - 0.5)^2 is tangent to the face u = 0: the free
    // `3 x 3` minor is singular at the root, so the float Newton cannot close a
    // Krawczyk certificate and the fallback B&B hosts the unchanged tangency
    // classifier.
    let (solved, census) = solve_face_counted(&tangency(), &unit(), 0, 0.0, config());
    assert!(
        matches!(solved, FaceSolve::Nontransverse),
        "the tangency arm must survive: {solved:?}"
    );
    assert!(
        census.interval_nodes >= 1,
        "the fallback B&B classified the tangency: {census:?}"
    );

    let failure = seed_pair(&tangency(), &unit(), config()).expect_err("the tangency refuses");
    assert_eq!(
        failure.refusal,
        SeedRefusal::BoundaryNontransverse { face: 0 }
    );
}

// ---------------------------------------------------------------------------
// (d) The many-root boundary set is equal-or-grown, each root confirmed.
// ---------------------------------------------------------------------------

#[test]
fn many_root_boundary_set_is_equal_or_grown_and_each_root_confirmed() {
    let pair = transversal();
    let outcome = boundary_seeds(&pair, &unit(), config());

    // The direct pre-packet boundary roots: one interval solve per face.
    let mut interval_roots = 0usize;
    for face in 0..8usize {
        let axis = face / 2;
        let fixed = if face % 2 == 0 {
            unit()[axis][0]
        } else {
            unit()[axis][1]
        };
        if matches!(
            solve_face_interval(&pair, &unit(), axis, fixed, config()).0,
            FaceSolve::Root { .. }
        ) {
            interval_roots += 1;
        }
    }
    assert!(
        outcome.seeds.len() >= interval_roots,
        "certification can only grow: new={} old={interval_roots}",
        outcome.seeds.len()
    );
    assert!(
        outcome.seeds.len() >= 2,
        "the transversal arc crosses v = 0 and v = 1: {:?}",
        outcome.seeds
    );
    for seed in &outcome.seeds {
        let residual = pair.residual(seed.point);
        for value in residual {
            assert!(
                value.abs() < 1.0e-6, // H-3: unit-scale certified-point residual, not a length
                "each certified root is individually confirmed: {seed:?} residual={residual:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (e) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn face_solve_is_deterministic_across_repeated_runs() {
    let pair = transversal();

    let first = solve_face_counted(&pair, &unit(), FACE_V0, 0.0, config());
    let second = solve_face_counted(&pair, &unit(), FACE_V0, 0.0, config());
    assert_eq!(
        first.0, second.0,
        "the certified face solve repeats exactly"
    );
    assert_eq!(
        first.1.newton_proposals, second.1.newton_proposals,
        "the proposal count is deterministic"
    );
    assert_eq!(
        first.1.newton_converged, second.1.newton_converged,
        "the convergence count is deterministic"
    );
    assert_eq!(
        first.1.interval_nodes, second.1.interval_nodes,
        "the fallback node count is deterministic"
    );

    let first_boundary = boundary_seeds(&pair, &unit(), config());
    let second_boundary = boundary_seeds(&pair, &unit(), config());
    assert_eq!(first_boundary, second_boundary);
    assert_eq!(
        format!("{first_boundary:?}"),
        format!("{second_boundary:?}")
    );
}

// ---------------------------------------------------------------------------
// (f) The split is wired into the pair census.
// ---------------------------------------------------------------------------

#[test]
fn float_proposer_counters_are_wired_into_the_census() {
    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "face_polish",
        "free_minor3_point",
        "face_seed_starts",
        "solve_face_counted",
        "solve_face_interval",
        "face_newton_proposals",
        "face_newton_converged",
        "face_newton_containment_failed",
        "face_interval_nodes",
        "face_interval_capped",
    ] {
        assert!(
            source.contains(present),
            "the LP-L2 leaf `{present}` must appear in characteristic"
        );
    }

    let set = seed_pair(&transversal(), &unit(), config()).expect("the pair seeds");
    assert!(
        set.census.face_newton_proposals > 0,
        "the pair census carries the float-proposal counter: {:?}",
        set.census
    );
    assert!(
        set.census.face_newton_converged > 0,
        "the pair census carries the convergence counter: {:?}",
        set.census
    );
    assert_eq!(
        set.census.face_interval_capped, 0,
        "the fallback B&B never hits the cap on the transversal pair"
    );
}
