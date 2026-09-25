//! TOPO-GATE-BUDGETS required suite — the computed per-pair certificate radius
//! `r*`, the adaptive depth/node budgets it derives, the raised enclosing
//! ceilings, and the Tangential -> `h_T`-only-R routing amendment.
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! LP-GATE-1 / LP-TOPO-5 suites compile their leaves, so the fixtures drive the
//! real gate machinery and the real budget arithmetic.
//!
//! Coverage (PACKET.md done-when 1):
//!
//! (a) `certificate_radius_matches_the_known_constants` — the E3/E3' `r*`
//!     arithmetic on synthetic constants with a hand-computed answer;
//! (b) `gate_budgets_read_the_cleared_control_net` — `gate_budgets` answers on
//!     a net-owning adapter and falls back to `None` otherwise;
//! (c) `depth_ceiling_subdivides_past_the_old_six_and_certifies` — the raised
//!     `SCT_SEED_SUBDIV_MAX_DEPTH` lets a chain descend past the landed 6 and
//!     resolve;
//! (d) `budget_exhaustion_is_a_typed_residual` — a spent cap is the typed R
//!     leaf with its refusal width recorded, never a hang;
//! (e) `tangential_routes_to_r_only_below_h_t` — the routing amendment: the
//!     fixed budget routes R, the adaptive budget only below `h_T`.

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
    BoundaryOutcome, Box4, CharacteristicConfig, CharacteristicPair, GATE_BUDGET_MAX_DEPTH,
    GATE_BUDGET_MAX_NODES, GateBudgets, GateNetConstants, GateVerdict, Point4, RecursiveGateParams,
    SCT_SEED_SUBDIV_MAX_CHILDREN, SCT_SEED_SUBDIV_MAX_DEPTH, SeedGateVerdict, SeedSubdivOutcome,
    gate_budgets, gate_budgets_from_constants, recursive_certified_gate, seed_subdivide_recursion,
    tangential_routes_to_residual,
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
// The synthetic polynomial pair fixture (the LP-GATE-1 substrate).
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

/// The pair `F(u,v,s,t) = P(u,v) - Q(s,t)` over two bivariate patches, with an
/// optional synthetic control-net constant bundle.
struct PolyPair {
    p: [Bivar; 3],
    q: [Bivar; 3],
    constants: Option<GateNetConstants>,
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

    fn gate_net_constants(&self) -> Option<GateNetConstants> {
        self.constants
    }
}

fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// `P(u,v) = (u, v, (u - 0.3)(u - 0.7))`, `Q(s,t) = (s, t, 0)`: two disjoint
/// arcs at `u = s = 0.3` and `u = s = 0.7`. The minor's critical value between
/// them keeps the unit leaf terminal-R at the root.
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
    PolyPair {
        p,
        q,
        constants: None,
    }
}

/// `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, (t - 0.5)^2 - s)`: the contact arc
/// `u = s = (t - 0.5)^2` arrives tangentially at the `u = 0` face.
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
    PolyPair {
        p,
        q,
        constants: None,
    }
}

/// The adaptive gate parameters around one budget.
fn adaptive(budget: GateBudgets) -> RecursiveGateParams {
    RecursiveGateParams {
        h_min: budget.h_min,
        n_max: budget.node_ceiling,
        budget: Some(budget),
    }
}

/// A synthetic budget record with the given `h_T` / node ceiling (the routing
/// fixtures do not need the net arithmetic).
fn budget_with(h_min: f64, node_ceiling: usize) -> GateBudgets {
    let mut budget = gate_budgets_from_constants(&GateNetConstants::default(), 0.0, 0.0, 1.0);
    budget.r_star = h_min;
    budget.h_min = h_min;
    budget.depth_ceiling = 40;
    budget.node_ceiling = node_ceiling;
    budget
}

// ---------------------------------------------------------------------------
// (a) The r* arithmetic on synthetic constants.
// ---------------------------------------------------------------------------

#[test]
fn certificate_radius_matches_the_known_constants() {
    // L_tau = 36 * J-hat^2 * L_1 = 36 * 0.25 * 4 = 36.
    // term_tau = 10 / (3 * 36) = 0.092592592...
    // term_sigma = 0.5 / (20 * 4) = 0.00625 -> r* = 0.00625.
    let constants = GateNetConstants {
        l0: 2.0,
        l1: 4.0,
        j_hat: 0.5,
    };
    let budget = gate_budgets_from_constants(&constants, 10.0, 0.5, 1.0);
    assert!((budget.l_tau - 36.0).abs() < 1.0e-12, "{budget:?}");
    assert!((budget.r_star - 0.00625).abs() < 1.0e-15, "{budget:?}");
    assert!((budget.h_min - 0.00625).abs() < 1.0e-15, "{budget:?}");
    // depth = 4 * ln(1/0.00625) / ln(4/3) ~ 70 -> the hard floor binds.
    assert_eq!(budget.depth_ceiling, GATE_BUDGET_MAX_DEPTH, "{budget:?}");
    assert_eq!(budget.node_ceiling, GATE_BUDGET_MAX_NODES, "{budget:?}");
    assert_eq!(budget.r_star_bits(), budget.r_star.to_bits());

    // The first term can bind instead.
    let tau_bound = gate_budgets_from_constants(&constants, 0.1, 100.0, 1.0);
    assert!(
        (tau_bound.r_star - 0.1 / (3.0 * 36.0)).abs() < 1.0e-15,
        "{tau_bound:?}"
    );

    // A zero net (an affine pair) has r* = +inf: the width floor is the box
    // width, the budget is depth 0.
    let affine = gate_budgets_from_constants(&GateNetConstants::default(), 0.0, 0.0, 1.0);
    assert!(affine.r_star.is_infinite(), "{affine:?}");
    assert_eq!(affine.depth_ceiling, 0, "{affine:?}");
    assert_eq!(affine.node_ceiling, 1, "{affine:?}");

    // A singular sample (tau_min = 0) floors at the hard depth cap.
    let singular = gate_budgets_from_constants(&constants, 0.0, 0.5, 1.0);
    assert_eq!(singular.r_star, 0.0, "{singular:?}");
    assert_eq!(
        singular.depth_ceiling, GATE_BUDGET_MAX_DEPTH,
        "{singular:?}"
    );
    assert_eq!(singular.node_ceiling, GATE_BUDGET_MAX_NODES, "{singular:?}");
}

// ---------------------------------------------------------------------------
// (b) The cleared-net read and the fallback.
// ---------------------------------------------------------------------------

#[test]
fn gate_budgets_read_the_cleared_control_net() {
    let mut pair = two_arc();
    assert!(
        gate_budgets(&pair, &unit()).is_none(),
        "a pair without a cleared net keeps the landed fixed budget"
    );
    pair.constants = Some(GateNetConstants {
        l0: 1.0,
        l1: 1.0,
        j_hat: 1.0,
    });
    let budget = gate_budgets(&pair, &unit()).expect("the net-owning pair answers");
    assert!(budget.l_tau > 0.0, "{budget:?}");
    assert!(budget.r_star >= 0.0, "{budget:?}");
    assert!(budget.h_min > 0.0, "{budget:?}");
}

// ---------------------------------------------------------------------------
// (c) The raised enclosing ceiling: descend past the landed 6 and resolve.
// ---------------------------------------------------------------------------

#[test]
fn depth_ceiling_subdivides_past_the_old_six_and_certifies() {
    assert!(
        SCT_SEED_SUBDIV_MAX_DEPTH > 6,
        "the packet raised the landed depth ceiling"
    );
    assert!(
        SCT_SEED_SUBDIV_MAX_CHILDREN > 16,
        "the packet rescaled the landed child ceiling"
    );
    let leaf = unit();
    // Certify only at depth 8: impossible under the landed ceiling of 6.
    let mut gate = |_b: &Box4, depth: u32| {
        if depth < 8 {
            (SeedGateVerdict::Subdivide, BoundaryOutcome::default())
        } else {
            (
                SeedGateVerdict::TraceReady { boundary_roots: 2 },
                BoundaryOutcome::default(),
            )
        }
    };
    let (outcome, census) = seed_subdivide_recursion(&leaf, &[], &mut gate);
    match outcome {
        SeedSubdivOutcome::Resolved { boundaries } => {
            assert!(
                !boundaries.is_empty(),
                "the resolving children are recorded"
            );
        }
        other => panic!("depth 8 must resolve under the raised ceiling: {other:?}"),
    }
    assert_eq!(census.depth_ceiling, 0, "the depth ceiling did not fire");
    assert!(
        census.subdivisions >= 8,
        "the chain descended past the landed 6: {census:?}"
    );
}

// ---------------------------------------------------------------------------
// (d) A spent cap is a typed residual, never a hang.
// ---------------------------------------------------------------------------

#[test]
fn budget_exhaustion_is_a_typed_residual() {
    let pair = two_arc();
    let budget = budget_with(1.0e-9, 1);
    let gate = recursive_certified_gate(&pair, &unit(), config(), adaptive(budget));
    assert!(
        gate.leaves
            .iter()
            .any(|leaf| leaf.verdict == GateVerdict::Residual),
        "the node ceiling routes the unresolved leaf to R: {:?}",
        gate.census
    );
    assert!(
        gate.census.residual_capped + gate.census.residual_nodes + gate.census.residual_width >= 1,
        "the typed cap refusal is counted: {:?}",
        gate.census
    );
    assert!(
        gate.census.budget_min_refusal_width_bits() != 0,
        "the refusal width is recorded: {:?}",
        gate.census
    );
    assert!(
        gate.census.nodes <= 2,
        "the cap bounds the recursion: {:?}",
        gate.census
    );
    assert!(
        gate.census.budget.is_some(),
        "the computed budget record rides the census"
    );
}

// ---------------------------------------------------------------------------
// (e) The Tangential -> h_T-only-R routing rule.
// ---------------------------------------------------------------------------

#[test]
fn tangential_routes_to_r_only_below_h_t() {
    // The pure rule.
    assert!(
        tangential_routes_to_residual(false, 1.0, 1.0e-9),
        "the landed fixed budget always routes Tangential to R"
    );
    assert!(
        !tangential_routes_to_residual(true, 1.0, 0.25),
        "adaptive above h_T subdivides"
    );
    assert!(
        tangential_routes_to_residual(true, 0.2, 0.25),
        "adaptive at or below h_T routes R"
    );

    // The integration on the tangential fixture: with h_T >= the box width the
    // Tangential face routes the root to R (the landed rule); with h_T < width
    // the amendment suppresses that route (the spec GATE subdivides above h_T).
    let pair = tangency();
    let above = recursive_certified_gate(
        &pair,
        &unit(),
        config(),
        adaptive(budget_with(1.0, 1 << 18)),
    );
    assert_eq!(
        above.census.nodes, 1,
        "h_T >= width keeps the root a single terminal leaf: {:?}",
        above.census
    );
    assert!(
        above.census.residual_tangential >= 1,
        "h_T >= width routes the Tangential leaf to R: {:?}",
        above.census
    );

    let below = recursive_certified_gate(
        &pair,
        &unit(),
        config(),
        adaptive(budget_with(0.3, 1 << 18)),
    );
    assert_eq!(
        below.census.residual_tangential, 0,
        "h_T < width suppresses the Tangential->R route: {:?}",
        below.census
    );
}
