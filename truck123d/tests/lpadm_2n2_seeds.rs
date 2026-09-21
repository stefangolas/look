//! LP-ADM-2N2-CHARACTERISTIC-SEEDS required suite — the square seed systems:
//! boundary faces, height-critical interiors, the direction dovetail, the
//! loop-free per-cell skip, and the rank-floor detector.
//!
//! The `contract`, `chart_inclusion`, and `characteristic` leaves are compiled
//! here directly with `#[path]` and re-exported under an `atlas` module, so the
//! modules' `crate::atlas::...` paths resolve exactly as they do in the crate
//! (the CT-404 / LP-ADM-1A / 2B / 2C / 2H / 2I / 2J / 2K / 2L precedent).
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `boundary_seeds_*` — a synthetic pair whose contact arc meets the domain
//!     face transversally yields a certified face root; an edge/corner case
//!     admits per §5.1.3(2); a tangential arrival refuses
//!     `boundary_nontransverse`.
//! (b) `closed_interior_loop_yields_a_certified_critical_seed_via_the_dovetail`
//!     — the 2N1 bump pair (a closed interior loop with no boundary seed)
//!     yields a certified critical seed through the dovetail.
//! (c) `loop_free_early_exit_prunes_and_face_solves_remain_seed_complete` — the
//!     anti-separated planar fixture records `cells_loop_free_pruned` and stays
//!     seed-complete by its face solves.
//! (d) `rank_floor_detector_emits_a_witness_after_three_directions` — a
//!     constructed rank-2 contact emits `pair_rank_floor_failed` with a witness
//!     box after `k = 3` directions.
//! (e) determinism across repeated runs.
//!
//! The §18.4 measurement (`psi_route_box_counts_are_recorded`) prints BOTH
//! `psi_a` routes' candidate-box counts.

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
    BoundaryOutcome, Box4, CharacteristicConfig, CharacteristicPair, CriticalOutcome, Point4,
    SeedRefusal, boundary_seeds, interior_critical_seeds, measure_psi_route_boxes, seed_pair,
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

/// `P(u,v) = (u, v, 0.3)`, `Q(s,t) = (s + 0.7, t + 0.5, s + t - 0.5)`: the
/// contact set is the isolated point `(u,v,s,t) = (1, 1, 0.3, 0.5)`, an edge
/// root admitted through regularity on both incident faces.
fn edge() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    p[2].c[0][0] = 0.3;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[0][0] = 0.7;
    q[0].c[1][0] = 1.0;
    q[1].c[0][0] = 0.5;
    q[1].c[0][1] = 1.0;
    q[2].c[0][0] = -0.5;
    q[2].c[1][0] = 1.0;
    q[2].c[0][1] = 1.0;
    PolyPair { p, q }
}

/// `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, (t - 0.5)^2 - s)`: the contact arc
/// `u = (v - 0.5)^2` arrives tangentially at the face `u = 0` (the face's free
/// `3 x 3` minor is singular at the root).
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

/// The 2N1 bump pair: `P(u,v) = (u, v, eps (r^2 - (u - 0.5)^2 - (v - 0.5)^2))`,
/// `Q(s,t) = (s, t, 0)`. The contact set is the closed circle of radius `r`
/// centred at `(0.5, 0.5)`, strictly interior — no boundary seed exists.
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

/// Two perpendicular facing planes `P(u,v) = (u, v, 0.3)`,
/// `Q(s,t) = (0.5, t, s)`: the normal cross product has a sign-definite
/// component, so the loop-free early exit fires; the contact arc crosses the
/// faces `v = 0/1` and `t = 0/1` at edges.
fn anti_separated() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    p[2].c[0][0] = 0.3;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[0][0] = 0.5;
    q[1].c[0][1] = 1.0;
    q[2].c[1][0] = 1.0;
    PolyPair { p, q }
}

/// The rank-2 contact `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, 0)`: the cofactor
/// tangent vanishes identically, so every dovetail direction fails on the same
/// box — the §5.7 rank floor.
fn rank_two() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    PolyPair { p, q }
}

// ---------------------------------------------------------------------------
// (a) Boundary seeds.
// ---------------------------------------------------------------------------

#[test]
fn boundary_face_transversal_arrival_certifies_a_face_root() {
    let outcome: BoundaryOutcome = boundary_seeds(&transversal(), &unit(), config());
    assert!(
        outcome.nontransverse.is_none(),
        "the transversal arrival must not refuse"
    );
    assert_eq!(outcome.faces_solved, 8);
    assert!(
        outcome
            .seeds
            .iter()
            .any(|seed| seed.face == 2 || seed.face == 3),
        "a certified face root on v = 0 or v = 1 is required: {:?}",
        outcome.seeds
    );
    assert!(
        outcome.seeds.iter().all(|seed| !seed.edge_corner),
        "the face roots are interior to their faces"
    );
}

#[test]
fn boundary_edge_corner_admits_through_incident_face_regularity() {
    let outcome = boundary_seeds(&edge(), &unit(), config());
    assert!(
        outcome.nontransverse.is_none(),
        "a regular edge root must be admitted, not refused"
    );
    assert!(
        outcome.edge_corner_admitted >= 1,
        "the edge root must be admitted through §5.1.3(2): {:?}",
        outcome.seeds
    );
}

#[test]
fn boundary_tangential_arrival_refuses_boundary_nontransverse() {
    let outcome = boundary_seeds(&tangency(), &unit(), config());
    assert_eq!(
        outcome.nontransverse,
        Some(0),
        "the tangential arrival at u = 0 must refuse with the offending face"
    );

    let failure = seed_pair(&tangency(), &unit(), config()).expect_err("the pair must refuse");
    assert_eq!(
        failure.refusal,
        SeedRefusal::BoundaryNontransverse { face: 0 }
    );
    assert_eq!(failure.refusal.code(), "boundary_nontransverse");
    assert_eq!(failure.census.boundary_nontransverse, 1);
}

// ---------------------------------------------------------------------------
// (b) The closed interior loop and the dovetail.
// ---------------------------------------------------------------------------

#[test]
fn closed_interior_loop_yields_a_certified_critical_seed_via_the_dovetail() {
    // No boundary seed exists on the strictly interior closed circle.
    let boundary = boundary_seeds(&bump(), &unit(), config());
    assert!(
        boundary.seeds.is_empty(),
        "the interior loop must have no boundary seed: {:?}",
        boundary.seeds
    );
    assert!(boundary.nontransverse.is_none());

    // The dovetail reaches a critical seed (Lemma 5.4's guarantee).
    let outcome: CriticalOutcome = interior_critical_seeds(&bump(), &unit(), config());
    assert!(
        !outcome.seeds.is_empty(),
        "the dovetail must certify a critical seed on the loop"
    );
    assert!(outcome.directions_tried >= 1);
    // LP-W1-MECHANICAL-EVAL judgement 4: the route reorder checks the Minors
    // result BEFORE computing Expanded, so production counters count routes
    // actually computed - on first-success Minors certification,
    // boxes_expanded is legitimately 0. Both routes are still exercised by
    // the direction-exhaustive measure_psi_route_boxes measurement below.
    assert!(
        outcome.boxes_minors > 0,
        "the minors route must be measured"
    );

    // The full cell stage is seed-complete through the critical seed.
    let set = seed_pair(&bump(), &unit(), config()).expect("the closed loop seeds");
    assert!(set.boundary.is_empty());
    assert!(!set.critical.is_empty());
    assert_eq!(set.census.cells_loop_free_pruned, 0);
    assert!(set.census.critical_seeds >= 1);
}

// ---------------------------------------------------------------------------
// (c) The loop-free early exit.
// ---------------------------------------------------------------------------

#[test]
fn loop_free_early_exit_prunes_and_face_solves_remain_seed_complete() {
    let set =
        seed_pair(&anti_separated(), &unit(), config()).expect("the anti-separated pair seeds");
    assert_eq!(
        set.census.cells_loop_free_pruned, 1,
        "the constant-sign characteristic hull must prune the cell"
    );
    assert!(
        set.critical.is_empty(),
        "the pruned cell must skip the critical solve"
    );
    assert!(
        !set.boundary.is_empty(),
        "the face solves must still run on the pruned cell and seed it"
    );
}

// ---------------------------------------------------------------------------
// (d) The rank-floor detector.
// ---------------------------------------------------------------------------

#[test]
fn rank_floor_detector_emits_a_witness_after_three_directions() {
    let outcome = interior_critical_seeds(&rank_two(), &unit(), config());
    assert!(
        outcome.seeds.is_empty(),
        "a rank-2 contact has no regular critical seed"
    );
    assert!(
        outcome.rank_floor_witness.is_some(),
        "the rank floor must be detected with a witness box"
    );
    assert!(
        outcome.directions_tried >= 3,
        "the detector must fire after k = 3 directions"
    );
    assert_eq!(outcome.directions_tried, 3, "the detector stops at k = 3");

    // The refusal vocabulary is the negative detector, never a rank proof.
    let refusal = SeedRefusal::PairRankFloorFailed {
        witness: outcome.rank_floor_witness.unwrap(),
    };
    assert_eq!(refusal.code(), "pair_rank_floor_failed");
}

// ---------------------------------------------------------------------------
// (e) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn characteristic_seeding_is_deterministic_across_repeated_runs() {
    let first_boundary = boundary_seeds(&anti_separated(), &unit(), config());
    let second_boundary = boundary_seeds(&anti_separated(), &unit(), config());
    assert_eq!(first_boundary, second_boundary);

    let first_critical = interior_critical_seeds(&bump(), &unit(), config());
    let second_critical = interior_critical_seeds(&bump(), &unit(), config());
    assert_eq!(first_critical, second_critical);

    let first_set = seed_pair(&bump(), &unit(), config()).expect("seeds");
    let second_set = seed_pair(&bump(), &unit(), config()).expect("seeds");
    assert_eq!(first_set, second_set);
}

// ---------------------------------------------------------------------------
// §18.4 measurement: BOTH psi_a routes' candidate-box counts.
// ---------------------------------------------------------------------------

#[test]
fn psi_route_box_counts_are_recorded() {
    let outcome = interior_critical_seeds(&bump(), &unit(), config());
    assert!(!outcome.seeds.is_empty());
    assert!(
        outcome.boxes_minors > 0,
        "the minors route must be measured"
    );
    // LP-W1-MECHANICAL-EVAL judgement 4: boxes_expanded now counts Expanded
    // routes actually computed (Minors-first reorder); the production path
    // legitimately skips Expanded on first-success Minors. The full-dovetail
    // measurement below still asserts both routes.
    // The production counters (first-success dovetail) and the reproducible
    // full-dovetail measurement of both routes.
    let measurement = CharacteristicConfig {
        samples: 5,
        direction_base_budget: 1,
        ..CharacteristicConfig::default()
    };
    let (minors, expanded) = measure_psi_route_boxes(&bump(), &unit(), measurement);
    assert!(minors > 0, "the minors route must be measured");
    assert!(expanded > 0, "the expanded route must be measured");
    println!(
        "PSI_ROUTE_BOXES production_minors={} production_expanded={} directions={} full_minors={} full_expanded={}",
        outcome.boxes_minors, outcome.boxes_expanded, outcome.directions_tried, minors, expanded
    );
}
