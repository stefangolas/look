//! LP-TOPO-5-SUBDIV required suite — bounded seed-local subdivision feeding the
//! TOPO-3 component ledger.
//!
//! The B4 gate at a seed leaf could only answer `NoCurve` / `TraceReady` /
//! `Subdivide`; the landed routing sent every `Subdivide` leaf straight to the
//! direction dovetail. This suite drives the new seed-local subdivision
//! recursion directly (the TOPO-1 harness-compat pattern: the production wiring
//! is `cfg(not(test))` and source-pinned; the device is exercised through its
//! public surface): a `Subdivide` leaf is split by the canonical widest-axis
//! dyadic rule and the gate is re-consulted on the children, up to the
//! pre-decided depth and child-count ceilings. A fully certified-empty
//! recursion returns the landed certified-empty channel; anything left
//! unfinished is the typed UNFINISHED event feeding the unchanged dovetail.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `near_tangential_gate_resolves_after_subdivision` — a gate that certifies
//!     only after one or two subdivisions resolves (never UNFINISHED, so the
//!     caller never needs the dovetail);
//! (b) `depth_ceiling_routes_to_the_dovetail` — a chain gate hits the depth
//!     ceiling and returns the typed UNFINISHED, counted;
//! (c) `split_shift_keeps_root_boxes_whole` — the 3/8 / 5/8 shift off a
//!     manufactured straddling root box;
//! (d) `recursion_budget_is_bounded` — the always-subdivide gate is capped by
//!     the child-count ceiling (no unbounded census);
//! (e) `children_roots_join_the_pair_union_find` — the resolving children's
//!     certified face roots feed the TOPO-3 union-find;
//! (f) `recursion_on_and_off_are_certified_set_consistent` — the differential
//!     identity: the recursion reproduces the landed boundary roots;
//! (g) `subdivision_wiring_is_pinned_in_source` — the production wiring pins.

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
    BoundaryOutcome, BoundarySeed, Box4, CharacteristicConfig, CharacteristicPair, ComponentLedger,
    Point4, SCT_SEED_SUBDIV_MAX_CHILDREN, SCT_SEED_SUBDIV_MAX_DEPTH, SeedGateVerdict,
    SeedSubdivOutcome, boundary_seeds, seed_subdivide_recursion, shifted_split,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the leaf's private outward-rounded operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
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

// ---------------------------------------------------------------------------
// The affine rational pair substrate (the LP-TOPO-3 fixture).
// ---------------------------------------------------------------------------

/// `P(u,v) = (u, 0, 0.1 - 0.3 v)`, `Q(s,t) = (0.5, 0.3 - s, 0.6 - t)` with
/// constant positive rational weights. The contact curve is `u = 0.5`,
/// `s = 0.3`, `t = 0.3 v + 0.5`; the system is affine, so the certificate is
/// exact. The curve crosses the unit leaf on the `v = 0` and `v = 1` faces, so
/// the landed parent boundary solve yields two certified roots.
struct WeightedPair;

impl CharacteristicPair for WeightedPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        [u - 0.5, s - 0.3, t - 0.3 * v - 0.5]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        [
            iv_sub(u, deg(0.5)),
            iv_sub(s, deg(0.3)),
            iv_sub(iv_sub(t, iv_mul(deg(0.3), v)), deg(0.5)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(0.0), deg(1.0), deg(0.0)],
            [deg(0.0), deg(-0.3), deg(0.0), deg(1.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0), deg(0.3), deg(0.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(1.0), deg(0.0), deg(0.0)]
    }

    fn weights_interval(&self, _b: &Box4) -> (Interval, Interval) {
        (deg(0.5), deg(0.5))
    }

    fn unit_weight(&self) -> bool {
        false
    }
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

// ---------------------------------------------------------------------------
// Fixture helpers.
// ---------------------------------------------------------------------------

fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

/// The widest side of a 4-box.
fn widest_width4(b: &Box4) -> f64 {
    (0..4)
        .map(|axis| b[axis][1] - b[axis][0])
        .fold(0.0, f64::max)
}

/// Whether the closed box contains the point.
fn contains_point(b: &Box4, p: Point4) -> bool {
    (0..4).all(|axis| b[axis][0] <= p[axis] && p[axis] <= b[axis][1])
}

/// Whether `outer` contains `inner` on every axis (the root box is whole).
fn contains_box(outer: &Box4, inner: &Box4) -> bool {
    (0..4).all(|axis| outer[axis][0] <= inner[axis][0] && inner[axis][1] <= outer[axis][1])
}

/// A root seed on `face` of `cell`, with a degenerate domain (the Krawczyk
/// enclosure collapsed to the certified point).
fn root_seed(face: usize, cell: &Box4, point: Point4) -> BoundarySeed {
    let axis = face / 2;
    let side = face % 2;
    let fixed = cell[axis][side];
    let mut domain = [deg(0.0); 4];
    for a in 0..4 {
        domain[a] = deg(if a == axis { fixed } else { point[a] });
    }
    BoundarySeed {
        face,
        point,
        domain,
        edge_corner: false,
    }
}

/// A gate that subdivides every box: the pure budget probe.
fn always_subdivide() -> impl FnMut(&Box4, u32) -> (SeedGateVerdict, BoundaryOutcome) {
    |_b: &Box4, _depth: u32| (SeedGateVerdict::Subdivide, BoundaryOutcome::default())
}

// ---------------------------------------------------------------------------
// (a) The near-tangential resolution after one or two subdivisions.
// ---------------------------------------------------------------------------

#[test]
fn near_tangential_gate_resolves_after_subdivision() {
    let leaf = unit();
    // The gate can only decide after two levels of subdivision: the depth-1
    // children are SUBDIVIDE, the depth-2 grandchildren certify. This is the
    // point-like-defect shape the recursion is for.
    let mut gate = |_b: &Box4, depth: u32| {
        if depth < 2 {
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
        other => panic!("the recursion must resolve without the dovetail: {other:?}"),
    }
    assert!(
        census.subdivisions >= 1,
        "the leaf was subdivided: {census:?}"
    );
    assert!(
        census.resolved >= 1,
        "a child certified trace-ready: {census:?}"
    );
    assert_eq!(census.depth_ceiling, 0, "no ceiling was hit: {census:?}");
    assert_eq!(census.child_ceiling, 0, "no ceiling was hit: {census:?}");
    assert_eq!(
        census.gate_calls, census.children,
        "every gate call is one child"
    );
}

// ---------------------------------------------------------------------------
// (b) The depth ceiling: the typed UNFINISHED that feeds the dovetail.
// ---------------------------------------------------------------------------

#[test]
fn depth_ceiling_routes_to_the_dovetail() {
    let leaf = unit();
    // The chain gate subdivides only the child that contains the defect point,
    // so exactly one branch descends and the depth ceiling binds (not the
    // child-count ceiling).
    let target: Point4 = [0.99, 0.99, 0.99, 0.99];
    let mut gate = |b: &Box4, _depth: u32| {
        if contains_point(b, target) {
            (SeedGateVerdict::Subdivide, BoundaryOutcome::default())
        } else {
            (SeedGateVerdict::NoCurve, BoundaryOutcome::default())
        }
    };
    let (outcome, census) = seed_subdivide_recursion(&leaf, &[], &mut gate);
    assert_eq!(
        outcome,
        SeedSubdivOutcome::Unfinished,
        "a still-Subdivide child at the depth ceiling is UNFINISHED"
    );
    assert!(
        census.depth_ceiling >= 1,
        "the depth ceiling fired: {census:?}"
    );
    assert!(census.unfinished >= 1, "the event is counted: {census:?}");
    assert_eq!(census.child_ceiling, 0, "the child ceiling did not fire");
    assert!(
        census.children <= SCT_SEED_SUBDIV_MAX_CHILDREN,
        "the census stays bounded: {census:?}"
    );
    assert!(
        census.subdivisions <= SCT_SEED_SUBDIV_MAX_DEPTH as usize,
        "the chain descends at most one split per level: {census:?}"
    );
}

// ---------------------------------------------------------------------------
// (c) The split shift keeps certified root boxes whole.
// ---------------------------------------------------------------------------

#[test]
fn split_shift_keeps_root_boxes_whole() {
    let domain = unit();

    // A root box straddling the midpoint on the widest axis forces a shift.
    let straddling: Box4 = [[0.4, 0.6], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let (low, high, shifted) = shifted_split(&domain, &[straddling]);
    assert!(shifted, "the straddling root forces a shifted split");
    assert!(
        contains_box(&low, &straddling) ^ contains_box(&high, &straddling),
        "the root box stays whole in exactly one child"
    );

    // A root box clear of the midpoint does not shift.
    let clear: Box4 = [[0.1, 0.2], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let (_, _, shifted) = shifted_split(&domain, &[clear]);
    assert!(!shifted, "a clear root needs no shift");

    // A root box straddling 3/8 as well as 1/2 shifts up to 5/8.
    let lower: Box4 = [[0.3, 0.55], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let (low2, high2, shifted2) = shifted_split(&domain, &[lower]);
    assert!(shifted2, "the 3/8 straddle forces the 5/8 shift");
    assert!(
        contains_box(&low2, &lower) ^ contains_box(&high2, &lower),
        "the root box stays whole at 5/8"
    );
}

// ---------------------------------------------------------------------------
// (d) The recursion budget: no unbounded census.
// ---------------------------------------------------------------------------

#[test]
fn recursion_budget_is_bounded() {
    let leaf = unit();
    assert_eq!(widest_width4(&leaf), 1.0, "the fixture is the unit 4-box");
    let (outcome, census) = seed_subdivide_recursion(&leaf, &[], &mut always_subdivide());
    assert_eq!(outcome, SeedSubdivOutcome::Unfinished);
    assert_eq!(
        census.gate_calls, census.children,
        "every gate call is one child"
    );
    assert!(
        census.children <= SCT_SEED_SUBDIV_MAX_CHILDREN,
        "the child-count ceiling caps the census: {census:?}"
    );
    assert!(
        census.child_ceiling >= 1,
        "the always-subdivide gate hits the child ceiling: {census:?}"
    );
    assert!(
        census.subdivisions <= SCT_SEED_SUBDIV_MAX_CHILDREN,
        "the split count is bounded too: {census:?}"
    );
}

// ---------------------------------------------------------------------------
// (e) Ledger integration: the children's roots join the pair's union-find.
// ---------------------------------------------------------------------------

#[test]
fn children_roots_join_the_pair_union_find() {
    let cell = unit();
    // The low child resolves with two certified face roots; the high child is
    // certified empty. The two roots form one b=2 arc in the pair's ledger.
    let mut gate = |b: &Box4, _depth: u32| {
        if b[0][1] <= 0.5 + 1.0e-12 {
            let outcome = BoundaryOutcome {
                seeds: vec![
                    root_seed(0, b, [0.0, 0.2, 0.5, 0.5]),
                    root_seed(0, b, [0.0, 0.8, 0.5, 0.5]),
                ],
                faces_solved: 8,
                boundary_roots_certified: 2,
                ..BoundaryOutcome::default()
            };
            (SeedGateVerdict::TraceReady { boundary_roots: 2 }, outcome)
        } else {
            (SeedGateVerdict::NoCurve, BoundaryOutcome::default())
        }
    };
    let (outcome, _census) = seed_subdivide_recursion(&cell, &[], &mut gate);
    let boundaries = match outcome {
        SeedSubdivOutcome::Resolved { boundaries } => boundaries,
        other => panic!("the low child resolves: {other:?}"),
    };

    let mut ledger = ComponentLedger::new();
    for (child, child_outcome) in &boundaries {
        ledger.observe_leaf(child, child_outcome);
    }
    assert!(
        ledger.vertex_count() >= 2,
        "the children's certified roots are union-find vertices"
    );
    assert!(ledger.arc_count() >= 1, "a b=2 leaf adds an edge");
    assert_eq!(
        ledger.class_count(),
        1,
        "the children's arc joins the pair's union-find"
    );
}

// ---------------------------------------------------------------------------
// (f) The differential identity: recursion-on reproduces the landed roots.
// ---------------------------------------------------------------------------

#[test]
fn recursion_on_and_off_are_certified_set_consistent() {
    let pair = WeightedPair;
    let leaf = unit();

    // Off: the landed parent boundary solve.
    let parent = boundary_seeds(&pair, &leaf, config());
    assert!(
        parent.seeds.len() >= 2,
        "the fixture must carry boundary roots: {parent:?}"
    );

    // On: the recursion with a gate that resolves every child and returns its
    // real boundary outcome. The split shift keeps the parent's roots whole, so
    // the children reproduce them (the certified-set equal-or-grown rule).
    let roots: Vec<Box4> = parent.seeds.iter().map(|seed| seed.domain).collect();
    let mut gate = |b: &Box4, _depth: u32| {
        let outcome = boundary_seeds(&pair, b, config());
        (
            SeedGateVerdict::TraceReady {
                boundary_roots: outcome.boundary_roots_certified,
            },
            outcome,
        )
    };
    let (outcome, _census) = seed_subdivide_recursion(&leaf, &roots, &mut gate);
    let children = match outcome {
        SeedSubdivOutcome::Resolved { boundaries } => boundaries,
        other => panic!("the children resolve: {other:?}"),
    };

    let union: Vec<Point4> = children
        .iter()
        .flat_map(|(_, child_outcome)| child_outcome.seeds.iter().map(|seed| seed.point))
        .collect();
    assert!(!union.is_empty(), "the children certify roots");
    for seed in &parent.seeds {
        let reproduced = union
            .iter()
            .any(|point| (0..4).all(|axis| (point[axis] - seed.point[axis]).abs() <= 1.0e-6));
        assert!(
            reproduced,
            "the parent root {:?} is reproduced by the recursion",
            seed.point
        );
    }
}

// ---------------------------------------------------------------------------
// (g) The production wiring pins.
// ---------------------------------------------------------------------------

#[test]
fn subdivision_wiring_is_pinned_in_source() {
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "pub const SCT_SEED_SUBDIV_MAX_DEPTH: u32",
        "pub const SCT_SEED_SUBDIV_MAX_CHILDREN: usize",
        "pub enum SeedGateVerdict",
        "pub enum SeedSubdivOutcome",
        "pub struct SeedSubdivCensus",
        "pub fn shifted_split(",
        "pub fn seed_subdivide_recursion(",
        "fn subdivide_recurse(",
        "fn accumulate_seed_subdiv_census(",
        "ledger_observe_leaf(cell, &boundary)",
        "seed_subdivide_recursion(cell, &roots",
        "accumulate_seed_subdiv_census(&mut census, &subdiv_census)",
        "SeedSubdivOutcome::CertifiedEmpty",
        "pub subdiv_gate_calls: usize",
        "pub subdiv_children: usize",
        "pub subdiv_subdivisions: usize",
        "pub subdiv_depth_ceiling: usize",
        "pub subdiv_child_ceiling: usize",
        "pub subdiv_split_shifts: usize",
        "pub subdiv_resolved: usize",
        "pub subdiv_certified_empty: usize",
        "pub subdiv_unfinished: usize",
    ] {
        assert!(
            characteristic.contains(present),
            "the subdivision wiring `{present}` must exist in characteristic.rs"
        );
    }
}
