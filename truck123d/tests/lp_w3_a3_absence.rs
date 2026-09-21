//! LP-W3-A3-ABSENCE required suite — the applied absence certificate: a leaf
//! whose census satisfies the A3 premises finishes as CERTIFIED NO-CURVE
//! without entering the direction dovetail.
//!
//! Wave III.1. The frozen S1 predicate (`absence_certificate`) is combined with
//! the LP-WAVE2-SIGMA-MIN regularity record through the applied predicate
//! `absence_certificate_applies(census, regularity)`, and the per-leaf seed path
//! exits on it BEFORE `interior_critical_seeds`' direction dovetail. The dovetail
//! stays reachable, unchanged, as the completeness backstop.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the characteristic leaf directly with `#[path]` under an `atlas`
//! alias (the LP-WAVE2-SIGMA-MIN / LP-ADM-2N2 precedent). The production
//! regularity device is `#[cfg(not(test))]` (the established `#[path]` spine
//! harnesses do not compile `atlas::margin`), so the end-to-end tests drive the
//! census-derived premises and the suite source-pins the production application
//! site — exactly the SIGMA-MIN coverage pattern.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) a fixture leaf satisfying every premise completes as certified no-curve
//!     WITHOUT the dovetail (`directions_tried == 0`), and its census satisfies
//!     `absence_certificate_applies(_, true)`;
//! (b) each premise broken in isolation makes the applied predicate false, and
//!     the NLT-broken fixture falls through to the dovetail (the backstop);
//! (c) the fixture verdicts are deterministic (equal-or-grown);
//! (d) the `a3_absence_exits` counter is additive through the leaf fold and the
//!     trace key is appended at the END of the `trace_projection` line.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

#[path = "../src/atlas/characteristic.rs"]
pub mod characteristic;

mod atlas {
    pub use crate::{characteristic, chart_inclusion, contract};

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract` module's `AtlasRefusal` mapping.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
        }
    }
}

use atlas::characteristic::{
    Box4, CharacteristicConfig, CharacteristicPair, FaceSolveCensus, Point4, SeedCensus, SeedSet,
    absence_certificate, absence_certificate_applies, seed_census_exhaustive, seed_pair,
    seed_pair_over_leaves,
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

fn jacobian3x4(rows: [[f64; 4]; 3]) -> [[Interval; 4]; 3] {
    rows.map(|row| row.map(deg))
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

fn unit_box() -> Box4 {
    [[0.0, 1.0]; 4]
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// A pair whose residual `F(x) = x - 2` has NO zero in `[0, 1]^4` (so every
/// face's B&B is certified-empty at depth 0 and no boundary root is admitted),
/// whose constant Jacobian is the regular identity, and whose normals are
/// non-parallel (`(0,0,1) x (1,0,0) = (0,1,0)`), so the loop-free (NLT) prune
/// certifies. It satisfies EVERY census-derived A3 premise.
struct NoCurvePair;

impl CharacteristicPair for NoCurvePair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - 2.0, x[1] - 2.0, x[2] - 2.0]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [
            iv_sub(b[0], deg(2.0)),
            iv_sub(b[1], deg(2.0)),
            iv_sub(b[2], deg(2.0)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        jacobian3x4([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ])
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(1.0), deg(0.0), deg(0.0)]
    }
}

/// The LP-WAVE2-SIGMA-MIN regular affine fixture with PARALLEL normals
/// (`(0,0,1) x (0,0,1) = 0`): every cross component contains zero, so the
/// NLT/loop-free prune FAILS and the leaf must fall through to the direction
/// dovetail.
const EPS: f64 = 0.5;

struct ParallelNormalsPair;

impl CharacteristicPair for ParallelNormalsPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let shift = EPS * (x[3] - 0.5);
        [x[0] - 0.5 + shift, x[1] - 0.5 + shift, x[2] - 0.5 + shift]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let shift = iv_mul(deg(EPS), iv_sub(b[3], deg(0.5)));
        [
            iv_add(iv_sub(b[0], deg(0.5)), shift),
            iv_add(iv_sub(b[1], deg(0.5)), shift),
            iv_add(iv_sub(b[2], deg(0.5)), shift),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        jacobian3x4([
            [1.0, 0.0, 0.0, EPS],
            [0.0, 1.0, 0.0, EPS],
            [0.0, 0.0, 1.0, EPS],
        ])
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.0), deg(1.0)]
    }
}

/// A census that satisfies every counter-derived A3 premise.
fn certificate_census() -> SeedCensus {
    SeedCensus {
        face_interval_capped: 0,
        face_nodes_dropped_at_floor: 0,
        boundary_nontransverse: 0,
        boundary_roots_certified: 0,
        nlt_consults: 1,
        nlt_passed: 1,
        ..SeedCensus::default()
    }
}

// ---------------------------------------------------------------------------
// (a) The frozen predicate, the applied predicate, and the exhaustiveness flag.
// ---------------------------------------------------------------------------

#[test]
fn absence_certificate_holds_when_every_premise_holds() {
    let census = certificate_census();
    assert!(
        seed_census_exhaustive(&census),
        "the certificate census is exhaustive"
    );
    assert!(
        absence_certificate(&census),
        "all S1 premises hold: {census:?}"
    );
    assert!(
        absence_certificate_applies(&census, true),
        "regularity is the only additional A3(i) premise"
    );
}

#[test]
fn each_premise_broken_in_isolation_refutes_the_certificate() {
    // (iii) a node dropped at the resolution floor: not exhaustive.
    let mut dropped = certificate_census();
    dropped.face_nodes_dropped_at_floor = 1;
    assert!(!seed_census_exhaustive(&dropped));
    assert!(!absence_certificate(&dropped));

    // (iii) a face B&B hit its node cap: not exhaustive.
    let mut capped = certificate_census();
    capped.face_interval_capped = 1;
    assert!(!absence_certificate(&capped));

    // a non-transverse boundary: not exhaustive.
    let mut nontransverse = certificate_census();
    nontransverse.boundary_nontransverse = 1;
    assert!(!absence_certificate(&nontransverse));

    // a certified boundary root survives.
    let mut rooted = certificate_census();
    rooted.boundary_roots_certified = 1;
    assert!(!absence_certificate(&rooted));

    // the NLT gate was never consulted: the premise cannot be claimed.
    let mut unconsulted = certificate_census();
    unconsulted.nlt_consults = 0;
    unconsulted.nlt_passed = 0;
    assert!(!absence_certificate(&unconsulted));

    // the NLT gate was consulted and failed.
    let mut failed = certificate_census();
    failed.nlt_passed = 0;
    assert!(!absence_certificate(&failed));

    // (i) regularity uncertified: the applied predicate refuses even when every
    // S1 premise holds.
    assert!(!absence_certificate_applies(&certificate_census(), false));
}

#[test]
fn face_solve_census_exhaustiveness_is_derived() {
    let exhaustive = FaceSolveCensus {
        interval_capped: 0,
        nodes_dropped_at_floor: 0,
        ..FaceSolveCensus::default()
    };
    assert!(exhaustive.exhaustive());

    let capped = FaceSolveCensus {
        interval_capped: 1,
        ..FaceSolveCensus::default()
    };
    assert!(!capped.exhaustive());

    let dropped = FaceSolveCensus {
        nodes_dropped_at_floor: 1,
        ..FaceSolveCensus::default()
    };
    assert!(!dropped.exhaustive());
}

// ---------------------------------------------------------------------------
// (a) End-to-end: a fully-certified leaf skips the dovetail.
// ---------------------------------------------------------------------------

#[test]
fn certified_leaf_completes_without_entering_the_dovetail() {
    let pair = NoCurvePair;
    let cell = unit_box();
    let set = seed_pair(&pair, &cell, config()).expect("the certified leaf completes");
    assert!(
        set.boundary.is_empty() && set.critical.is_empty(),
        "a certified no-curve leaf carries no geometry"
    );
    assert_eq!(
        set.census.directions_tried, 0,
        "the direction dovetail must not be entered"
    );
    assert_eq!(set.census.nlt_consults, 1);
    assert_eq!(set.census.nlt_passed, 1);
    assert_eq!(set.census.boundary_roots_certified, 0);
    assert_eq!(set.census.face_nodes_dropped_at_floor, 0);
    assert_eq!(set.census.face_interval_capped, 0);
    assert!(
        absence_certificate(&set.census),
        "every census-derived premise holds: {:?}",
        set.census
    );
    assert!(
        absence_certificate_applies(&set.census, true),
        "with regularity the leaf is an A3 certified no-curve leaf"
    );
}

// ---------------------------------------------------------------------------
// (b) The backstop: a broken NLT premise falls through to the dovetail.
// ---------------------------------------------------------------------------

#[test]
fn broken_nlt_premise_falls_through_to_the_dovetail() {
    let pair = ParallelNormalsPair;
    let cell = [[0.2, 0.8]; 4];
    let result = seed_pair(&pair, &cell, config());
    let census = match result {
        Ok(set) => set.census,
        Err(failure) => failure.census,
    };
    assert_eq!(census.nlt_consults, 1, "the NLT gate is consulted");
    assert_eq!(census.nlt_passed, 0, "the NLT premise is broken");
    assert!(
        census.directions_tried > 0,
        "the dovetail backstop must fire when the NLT premise fails: {census:?}"
    );
    assert!(
        !absence_certificate(&census),
        "absence must never be claimed with a broken NLT premise"
    );
}

#[test]
fn no_absence_is_claimed_for_a_seed_bearing_fixture() {
    let pair = ParallelNormalsPair;
    let cell = [[0.2, 0.8]; 4];
    let first = seed_pair(&pair, &cell, config());
    let second = seed_pair(&pair, &cell, config());
    assert_eq!(first, second, "the seed stage must stay deterministic");
    let census = match &first {
        Ok(set) => set.census,
        Err(failure) => failure.census,
    };
    assert_eq!(
        census.a3_absence_exits, 0,
        "the A3 exit must not fire for a fixture the old path seeds"
    );
}

// ---------------------------------------------------------------------------
// (d) The `a3_absence_exits` counter is additive through the leaf fold.
// ---------------------------------------------------------------------------

fn empty_set(exits: usize) -> SeedSet {
    SeedSet {
        boundary: Vec::new(),
        critical: Vec::new(),
        census: SeedCensus {
            a3_absence_exits: exits,
            leaf_excluded_certified: usize::from(exits > 0),
            ..SeedCensus::default()
        },
    }
}

#[test]
fn a3_absence_exits_accumulate_additively_over_leaves() {
    let leaves = [unit_box(), unit_box(), unit_box()];
    let mut plan = [1usize, 2, 3].into_iter();
    let failure = seed_pair_over_leaves(&leaves, |_leaf| {
        Ok(empty_set(plan.next().expect("one plan entry per leaf")))
    })
    .expect_err("all-certified-empty leaves resolve as no-curve");
    assert_eq!(failure.census.seed_leaf_boxes, 3);
    assert_eq!(failure.census.seed_leaf_excluded_certified, 3);
    assert_eq!(
        failure.census.seeds.a3_absence_exits, 6,
        "the A3 exits must sum across the leaves"
    );
}

#[test]
fn a3_absence_exits_accumulate_on_the_certified_path_too() {
    let leaves = [unit_box(), unit_box()];
    let mut index = 0usize;
    let (set, census) = seed_pair_over_leaves(&leaves, |_leaf| {
        let this = index;
        index += 1;
        if this == 0 {
            Ok(SeedSet {
                boundary: Vec::new(),
                critical: vec![atlas::characteristic::CriticalSeed {
                    point: [0.5; 4],
                    domain: unit_box(),
                    direction: [1.0, 0.0, 0.0, 0.0],
                    route: atlas::characteristic::SeedRoute::Minors,
                }],
                census: SeedCensus {
                    a3_absence_exits: 1,
                    ..SeedCensus::default()
                },
            })
        } else {
            Ok(empty_set(2))
        }
    })
    .expect("one certifying leaf certifies the pair");
    assert!(!set.critical.is_empty());
    assert_eq!(census.seeds.a3_absence_exits, 3);
}

// ---------------------------------------------------------------------------
// (d) The applied predicate is wired into the leaf path, and the trace key is
// appended at the END (source pinning — the SIGMA-MIN pattern for the
// `#[cfg(not(test))]` production arm).
// ---------------------------------------------------------------------------

#[test]
fn a3_application_precedes_the_dovetail_in_source() {
    let source = include_str!("../src/atlas/characteristic.rs");
    assert!(
        source.contains("pub fn absence_certificate("),
        "the frozen S1 predicate must exist"
    );
    assert!(
        source.contains("pub fn absence_certificate_applies("),
        "the applied predicate must exist"
    );
    let exit = source
        .find("absence_certificate_applies(&census, regularity)")
        .expect("the application site must consult the applied predicate");
    let dovetail = source
        .find("interior_critical_seeds(pair, cell, config)")
        .expect("the dovetail call");
    assert!(
        exit < dovetail,
        "the A3 exit must precede the direction dovetail"
    );
    assert!(
        source.contains("census.a3_absence_exits += 1"),
        "the A3 exit must be counted"
    );
    assert!(
        source.contains("target.a3_absence_exits += source.a3_absence_exits"),
        "the leaf fold must sum the A3 exits"
    );

    // The A3 key appends at the END of the SeedCensus key list.
    let certified = source
        .find("pub boundary_roots_certified: usize")
        .expect("the last S1 key");
    let a3 = source
        .find("pub a3_absence_exits: usize")
        .expect("the appended A3 key");
    assert!(
        certified < a3,
        "the A3 key must append after the landed keys"
    );
}

#[test]
fn a3_absence_exits_trace_key_is_appended_last() {
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("pub a3_absence_exits: usize"),
        "the pair census must mirror the A3 counter"
    );
    assert!(
        source.contains("acc.a3_absence_exits += delta.a3_absence_exits"),
        "the pair merge must sum the A3 counter"
    );
    let roots = source
        .find("boundary_roots_certified={}")
        .expect("the last frozen S1 trace key");
    let a3 = source
        .find("a3_absence_exits={}")
        .expect("the appended A3 trace key");
    assert!(
        roots < a3,
        "a3_absence_exits must be appended at the END of trace_projection"
    );
    let key = "a3_absence_exits={}";
    let after = &source[a3 + key.len()..];
    assert!(
        after.trim_start().starts_with('"'),
        "a3_absence_exits must be the final key on the line: {after:?}"
    );
}
