//! LP-ADM-2N3-TANGENT-TUBE-WIRING required suite — primitive E: the slab
//! certificate, the tangent-tube continuation, the dual-plane projection, and
//! the §20.4 census counters.
//!
//! The `contract`, `chart_inclusion`, `tangent_tube` (which carries
//! `characteristic`), `margin`, and `arrangement` leaves are compiled here
//! directly with `#[path]` and re-exported under an `atlas` module, so the
//! modules' `crate::atlas::...` paths resolve exactly as they do in the crate
//! (the CT-404 / LP-ADM-2C / 2N2 precedent).
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `transversal_pair_seeds_chain_project_and_stitch_end_to_end` — the 2N2
//!     seeds feed the slab chain, the dual-plane projection, the fragments and
//!     the landed 2C stitch.
//! (b) `acceptance_quadratic_*` / `c_tube_componentwise_failure_refuses_typed`
//!     — the three typed marginal outcomes (`l0 >= 1`, `Disc <= 0`, the
//!     componentwise C-TUBE failure).
//! (c) `closed_loop_traces_from_one_seed_and_closes_by_slab_containment` — the
//!     bump loop traced from one critical seed closes by slab containment.
//! (d) `superseded_census_hooks_are_gone_and_new_counters_appear` — the
//!     superseded 2I/2L hooks are removed from the production path and the new
//!     §20.4 counters appear.
//! (e) `tangent_tube_is_deterministic_across_repeated_runs`.

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

#[path = "../src/atlas/margin.rs"]
pub mod atlas_margin;

#[path = "../src/atlas/arrangement.rs"]
pub mod atlas_arrangement;

mod atlas {
    pub use crate::atlas_arrangement as arrangement;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_margin as margin;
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

use atlas::arrangement::{ArrEdge, Enclosure, FragmentEndpoint, PairFragment, StitchFragment};
use atlas::characteristic::{CharacteristicConfig, CharacteristicPair, Point4, seed_pair};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::tangent_tube::{
    PairTubeConfig, SeedKind, SlabConfig, SlabRejection, TubeFragment, acceptance_radius,
    certify_slab, certify_slab_with_radius, cofactor_tangent, continue_trace, project_pair_tubes,
    seed_and_project,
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
// The synthetic polynomial pair fixtures (the 2N2 substrate).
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

fn tube_config() -> PairTubeConfig {
    PairTubeConfig::default()
}

/// `P(u,v) = (u, 0, 0.1 - 0.3 v)`, `Q(s,t) = (0.5, 0.3 - s, 0.6 - t)`: the
/// contact arc `u = 0.5`, `s = 0.3`, `t = 0.5 + 0.3 v` meets the faces `v = 0`
/// and `v = 1` transversally at interior face points. The system is affine, so
/// the slab chain is exact.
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

// ---------------------------------------------------------------------------
// (a) The end-to-end transversal chain.
// ---------------------------------------------------------------------------

#[test]
fn transversal_pair_seeds_chain_project_and_stitch_end_to_end() {
    let pair = transversal();
    let seeds = seed_pair(&pair, &unit(), seed_config()).expect("the transversal pair seeds");
    assert!(
        seeds.boundary.len() >= 2,
        "the two domain-face arrivals must seed: {:?}",
        seeds.boundary
    );
    assert!(seeds.critical.is_empty());

    let projection =
        project_pair_tubes(&pair, &seeds, &tube_config()).expect("the transversal chain projects");
    assert!(projection.traces >= 1, "at least one certified trace");
    assert_eq!(
        projection.census.uncovered_seed_count, 0,
        "a successful pair leaves no seed uncovered"
    );
    assert!(projection.census.slabs_certified >= 2);
    assert!(
        projection.fragments.len() == 2 * projection.traces,
        "both planes are projected for every trace"
    );
    assert!(
        projection.fragments.iter().all(|f| f.vertices.len() >= 2),
        "every fragment carries a polyline"
    );
    assert!(
        projection.fragments.iter().all(|f| f.radius >= 0.0),
        "every fragment carries a certified tube radius"
    );

    // The landed 2C stitcher consumes the fragments (distinct certified
    // construction provenance per fragment, so no joins are fabricated).
    let records: Vec<StitchFragment> = projection
        .fragments
        .iter()
        .enumerate()
        .map(|(index, fragment)| stitch_record(fragment, index as u64))
        .collect();
    let graph = atlas::arrangement::stitch(&records).expect("the landed 2C stitch accepts");
    assert_eq!(graph.component_count(), records.len());
    assert!(graph.segment_count() >= records.len());
}

fn enclosure(point: [f64; 2], half: f64) -> Enclosure {
    [
        [point[0] - half, point[0] + half],
        [point[1] - half, point[1] + half],
    ]
}

fn stitch_record(fragment: &TubeFragment, id: u64) -> StitchFragment {
    let edges: Vec<ArrEdge> = (0..fragment.vertices.len().saturating_sub(1))
        .map(|segment| ArrEdge {
            from: segment,
            to: segment + 1,
            trace: id,
            segment,
        })
        .collect();
    let pair = PairFragment {
        crossings: Vec::new(),
        edges,
        vertices: fragment.vertices.clone(),
        fingerprint: 0,
    };
    let half = fragment.radius.max(1.0e-12);
    let start = fragment.vertices.first().copied().unwrap_or([0.0, 0.0]);
    let end = fragment.vertices.last().copied().unwrap_or([0.0, 0.0]);
    StitchFragment {
        fragment: pair,
        start: FragmentEndpoint::on_seam(enclosure(start, half), id),
        end: FragmentEndpoint::on_seam(enclosure(end, half), id),
    }
}

// ---------------------------------------------------------------------------
// (b) The C-TUBE marginal cases.
// ---------------------------------------------------------------------------

#[test]
fn acceptance_quadratic_rejects_contraction_failure_marginal_case() {
    // e = 1, c = 1: l0 = 2 c e = 2 >= 1.
    let rejection = acceptance_radius(1.0, 1.0, 2.0).expect_err("l0 >= 1 must refuse");
    assert_eq!(rejection.code(), "slab_contraction_failed");
    assert!(matches!(
        rejection,
        SlabRejection::ContractionFailed { l0 } if l0 >= 1.0
    ));
}

#[test]
fn acceptance_quadratic_rejects_nonpositive_discriminant_marginal_case() {
    // e = 1, c = 0.4: l0 = 0.8, Disc = 1 - 1.6 = -0.6 <= 0.
    let rejection = acceptance_radius(1.0, 0.4, 2.0).expect_err("Disc <= 0 must refuse");
    assert_eq!(rejection.code(), "slab_discriminant_nonpositive");
    assert!(matches!(
        rejection,
        SlabRejection::DiscriminantNonpositive { disc } if disc <= 0.0
    ));

    // A well-conditioned marginal case accepts and selects near 2 r_-.
    let accepted = acceptance_radius(1.0, 0.1, 2.0).expect("a healthy margin accepts");
    assert!(accepted.l0 < 1.0 && accepted.disc > 0.0);
    assert!(accepted.r_selected >= accepted.r_minus);
    assert!(accepted.r_selected <= accepted.r_plus);
}

#[test]
fn c_tube_componentwise_failure_refuses_typed() {
    let pair = bump();
    let seeds = seed_pair(&pair, &unit(), seed_config()).expect("the bump seeds");
    let seed = seeds
        .critical
        .first()
        .map(|seed| seed.point)
        .or_else(|| seeds.boundary.first().map(|seed| seed.point))
        .expect("a certified seed point");
    let tangent = cofactor_tangent(&pair, seed).expect("a regular tangent");

    // A healthy slab accepts.
    let healthy = SlabConfig::default();
    certify_slab(&pair, seed, tangent, 0.02, &healthy).expect("a small slab certifies");

    // An explicit oversized radius makes the interval C-TUBE verification fail
    // componentwise (the constructed marginal case the spec names).
    let rejection = certify_slab_with_radius(&pair, seed, tangent, 0.02, 1.0, &healthy)
        .expect_err("the oversized slab must refuse");
    assert_eq!(rejection.code(), "slab_componentwise_uncertified");
    assert!(matches!(
        rejection,
        SlabRejection::ComponentwiseUncertified { .. }
    ));
}

// ---------------------------------------------------------------------------
// (c) The closed loop.
// ---------------------------------------------------------------------------

#[test]
fn closed_loop_traces_from_one_seed_and_closes_by_slab_containment() {
    let pair = bump();
    let seeds = seed_pair(&pair, &unit(), seed_config()).expect("the bump seeds");
    assert!(seeds.boundary.is_empty(), "the loop is strictly interior");
    let seed = seeds.critical.first().expect("a critical seed").point;

    let outcome = continue_trace(&pair, seed, SeedKind::Interior, &tube_config().continuation);
    assert!(
        outcome.slabs.len() >= 4,
        "the loop must be traced with several slabs: {}",
        outcome.slabs.len()
    );
    assert!(outcome.closed, "the loop must close by slab containment");
    assert!(!outcome.ambiguous, "the bump loop is unambiguous");
    assert!(
        outcome.anchors.len() == outcome.slabs.len() + 1,
        "anchors and slabs are in step"
    );
    assert!(
        outcome.slabs.iter().any(|slab| (0..4)
            .all(|k| { seed[k] >= slab.reach[k][0] - 0.05 && seed[k] <= slab.reach[k][1] + 0.05 })),
        "the closing slab's reach contains the certified seed (no final-step clipping)"
    );
}

// ---------------------------------------------------------------------------
// (d) The census switch.
// ---------------------------------------------------------------------------

#[test]
fn superseded_census_hooks_are_gone_and_new_counters_appear() {
    let source = include_str!("../src/bd_bridge.rs");
    for gone in [
        "project_candidate_pair4",
        "coverage4::",
        "accumulate_chart4_census",
    ] {
        assert!(
            !source.contains(gone),
            "the superseded census hook `{gone}` must be gone from the production path"
        );
    }
    for present in [
        "seed_and_project",
        "cells_loop_free_pruned",
        "r_selected_over_r_minus",
        "rank_floor_minimum",
        "uncovered_seed_count",
    ] {
        assert!(
            source.contains(present),
            "the new §20.4 counter `{present}` must appear in bd_bridge"
        );
    }
}

// ---------------------------------------------------------------------------
// (e) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn tangent_tube_is_deterministic_across_repeated_runs() {
    let pair = transversal();
    let seeds = seed_pair(&pair, &unit(), seed_config()).expect("the transversal pair seeds");
    let first = project_pair_tubes(&pair, &seeds, &tube_config()).expect("first projection");
    let second = project_pair_tubes(&pair, &seeds, &tube_config()).expect("second projection");
    assert_eq!(first, second);

    let bump_pair = bump();
    let bump_seeds = seed_pair(&bump_pair, &unit(), seed_config()).expect("the bump seeds");
    let seed = bump_seeds.critical.first().expect("a critical seed").point;
    let a = continue_trace(
        &bump_pair,
        seed,
        SeedKind::Interior,
        &tube_config().continuation,
    );
    let b = continue_trace(
        &bump_pair,
        seed,
        SeedKind::Interior,
        &tube_config().continuation,
    );
    assert_eq!(a, b);

    let c = seed_and_project(&pair, &unit(), seed_config(), &tube_config())
        .expect("the seed-and-project convenience chain");
    assert_eq!(c.traces, first.traces);
}
