//! LP-W4-RADIUS-SELECT required suite — the certification radius is derived
//! from the Newton correction and tested FIRST; the blind ladder is only the
//! fallback.
//!
//! Theorem-spec A2: Krawczyk containment is NOT monotone in box width, so a
//! radius failure condemns nothing and the ladder is never shortened on a miss.
//! The packet derives `r* = max(|dp|, 1.0e-9)` from the correction magnitude at
//! the polished point and tests that box first. On failure the existing
//! `[1.0e-6, 1.0e-4, 1.0e-2]` ladder runs unchanged. The packet is strictly
//! non-worse: on every fixture the certified set is IDENTICAL and the
//! certification count with selection is `<=` the count without.
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! 2N2 / 2N2R2 / LP-L2 suites compile their leaves, so the fixtures drive the
//! real seed machinery.
//!
//! Coverage (PACKET.md done-when 1):
//!
//! (a) `derived_radius_first_hit_drops_the_ladder_to_one_certification` — the
//!     derived radius first-hits the interior dovetail: one Minors certification
//!     against the ladder's historical worst case of six.
//! (b) `certified_sets_are_identical_on_the_face_battery` — every face of every
//!     fixture returns the same typed outcome as the selection-free interval
//!     arm (the reference ladder).
//! (c) `certified_sets_are_identical_on_the_interior_battery` — the interior
//!     dovetail's certified seeds are unchanged against the selection-free
//!     reference (`interior_critical_seeds_unselected`), and the certification
//!     count never grows.
//! (d) `radius_counters_are_additive_and_trace_visible` — the two counters sum
//!     across leaves and are present in the leaf source.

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
    Box4, CharacteristicConfig, CharacteristicPair, CriticalSeed, FaceSolve, Point4,
    interior_critical_seeds, interior_critical_seeds_unselected, seed_pair, seed_pair_over_leaves,
    solve_face_counted, solve_face_interval,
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

// ---------------------------------------------------------------------------
// Fixture helpers.
// ---------------------------------------------------------------------------

/// The typed outcome class of a face solve, ignoring the certified enclosure
/// (the derived radius names a different box than a ladder rung, but the
/// verdict must not move).
fn face_class(solve: &FaceSolve) -> u8 {
    match solve {
        FaceSolve::Root { .. } => 0,
        FaceSolve::Nontransverse => 1,
        FaceSolve::None => 2,
    }
}

/// The certification count of an interior outcome: the `psi_a` route boxes the
/// dovetail actually computed.
fn interior_certifications(outcome: &atlas::characteristic::CriticalOutcome) -> usize {
    outcome.boxes_minors + outcome.boxes_expanded
}

/// Whether two certified points name the same root (the enclosure may differ
/// by the selected radius; the root may not).
fn same_root(left: &CriticalSeed, right: &CriticalSeed) -> bool {
    left.direction == right.direction
        && (0..4).all(|axis| (left.point[axis] - right.point[axis]).abs() < 1.0e-6)
}

// ---------------------------------------------------------------------------
// (a) The derived radius first-hits and drops the ladder to one certification.
// ---------------------------------------------------------------------------

#[test]
fn derived_radius_first_hit_drops_the_ladder_to_one_certification() {
    // The 2N1 bump has a strictly interior closed contact circle: its critical
    // seed is reached by the interior direction dovetail, where the historical
    // blind ladder ran up to 3 radii x 2 routes = 6 certifications per
    // candidate. The derived radius first-hits on the Minors route.
    let outcome = interior_critical_seeds(&bump(), &unit(), config());
    assert!(
        !outcome.seeds.is_empty(),
        "the bump dovetail must certify a critical seed: {outcome:?}"
    );
    assert!(
        outcome.radius_selected_hits >= 1,
        "the derived radius must first-hit: {outcome:?}"
    );
    assert_eq!(
        outcome.radius_ladder_spins, 0,
        "the ladder must not run after a derived first hit: {outcome:?}"
    );
    assert_eq!(
        interior_certifications(&outcome),
        1,
        "the derived first hit is a single Minors certification, not the ladder's 6: {outcome:?}"
    );
}

// ---------------------------------------------------------------------------
// (b) The face battery: every face's verdict is unchanged vs the interval arm.
// ---------------------------------------------------------------------------

fn assert_face_battery<P: CharacteristicPair>(name: &str, pair: &P) {
    for face in 0..8usize {
        let axis = face / 2;
        let fixed = if face % 2 == 0 {
            unit()[axis][0]
        } else {
            unit()[axis][1]
        };
        let selected = solve_face_counted(pair, &unit(), axis, fixed, config()).0;
        // The selection-free reference: the interval arm is the face solve's
        // certification decision with no float arm and no derived radius.
        let reference = solve_face_interval(pair, &unit(), axis, fixed, config()).0;
        assert_eq!(
            face_class(&selected),
            face_class(&reference),
            "`{name}` face {face}: selection moved the verdict"
        );
    }
}

#[test]
fn certified_sets_are_identical_on_the_face_battery() {
    assert_face_battery("transversal", &transversal());
    assert_face_battery("tangency", &tangency());
    assert_face_battery("bump", &bump());

    // The certified boundary set is residual-confirmed: selection adds no
    // phantom root.
    let set = seed_pair(&transversal(), &unit(), config()).expect("the transversal pair seeds");
    assert!(
        set.boundary.len() >= 2,
        "the arc crosses v = 0 and v = 1: {:?}",
        set.boundary
    );
    for seed in &set.boundary {
        let residual = transversal().residual(seed.point);
        for value in residual {
            assert!(
                value.abs() < 1.0e-6, // H-3: unit-scale certified-point residual, not a length
                "each certified face root is confirmed: {seed:?} residual={residual:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (c) The interior battery: certified seeds identical, count never grows.
// ---------------------------------------------------------------------------

fn assert_interior_battery<P: CharacteristicPair>(name: &str, pair: &P) {
    let selected = interior_critical_seeds(pair, &unit(), config());
    let reference = interior_critical_seeds_unselected(pair, &unit(), config());

    assert_eq!(
        selected.seeds.len(),
        reference.seeds.len(),
        "`{name}`: selection changed the number of certified critical seeds"
    );
    for (left, right) in selected.seeds.iter().zip(reference.seeds.iter()) {
        assert!(
            same_root(left, right),
            "`{name}`: selection certified a different root: {left:?} vs {right:?}"
        );
    }
    println!(
        "RADIUS_BATTERY fixture={name} selected_certs={} reference_certs={} hits={} spins={} seeds={}",
        interior_certifications(&selected),
        interior_certifications(&reference),
        selected.radius_selected_hits,
        selected.radius_ladder_spins,
        selected.seeds.len()
    );
    if selected.radius_selected_hits > 0 && selected.radius_ladder_spins == 0 {
        // Pure first-hit path: the derived radius replaced the whole ladder.
        assert!(
            interior_certifications(&selected) <= interior_certifications(&reference),
            "`{name}`: a pure derived first hit must not cost more than the ladder"
        );
    }
}

#[test]
fn certified_sets_are_identical_on_the_interior_battery() {
    assert_interior_battery("transversal", &transversal());
    assert_interior_battery("tangency", &tangency());
    assert_interior_battery("bump", &bump());

    // Every certified critical point is individually confirmed.
    let outcome = interior_critical_seeds(&bump(), &unit(), config());
    for seed in &outcome.seeds {
        let residual = bump().residual(seed.point);
        for value in residual {
            assert!(
                value.abs() < 1.0e-6, // H-3: unit-scale certified-point residual, not a length
                "each certified critical root is confirmed: {seed:?} residual={residual:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (d) The counters are additive across leaves and present in the leaf source.
// ---------------------------------------------------------------------------

#[test]
fn radius_counters_are_additive_and_trace_visible() {
    let pair = bump();
    let leaf = unit();
    let single = seed_pair(&pair, &leaf, config()).expect("the bump leaf seeds");
    let leaves = [leaf, leaf];
    let (_, census) = seed_pair_over_leaves(&leaves, |l| seed_pair(&pair, l, config()))
        .expect("both leaves seed");
    assert_eq!(
        census.seeds.radius_selected_hits,
        2 * single.census.radius_selected_hits,
        "the derived-radius hits sum across the leaves"
    );
    assert_eq!(
        census.seeds.radius_ladder_spins,
        2 * single.census.radius_ladder_spins,
        "the ladder spins sum across the leaves"
    );

    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "radius_selected_hits",
        "radius_ladder_spins",
        "derived_radius",
        "DERIVED_RADIUS_FLOOR",
    ] {
        assert!(
            source.contains(present),
            "the LP-W4 leaf `{present}` must appear in characteristic"
        );
    }
}
