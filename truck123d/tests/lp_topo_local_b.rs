//! TOPO-LOCAL-B required suite — FIRST-1: the deterministic bounded first-order
//! exit of the seed-local subdivision recursion.
//!
//! The TOPO-5 recursion refined to fixed depth/child ceilings even when the
//! certification margin μ had stopped improving; on structurally indecisive
//! geometry that is the measured 4.0-8.8x regression. FIRST-1 replaces
//! depth-driven persistence with a per-chain budget (spec §2-B, theory §5 A2 /
//! Proposition 5.1) whose typed `FirstOrderUnresolved` exit asserts NO topology:
//! the leaf falls through to the byte-identical dovetail exactly as `Unfinished`
//! does today. This suite drives the device and the recursion through their
//! public surface (the TOPO-5 harness-compat pattern: the production wiring is
//! `cfg(not(test))` and source-pinned).
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `stall_chain_exits_first_order_before_the_depth_ceiling` — a stall chain
//!     exits `FirstOrderUnresolved` within budget while the landed path would
//!     have hit the depth ceiling (the μ-improvement exit fires FIRST);
//! (b) `improving_margin_chain_still_resolves` — margins improving ⇒ continue;
//! (c) `first_order_verdicts_are_deterministic_across_runs_and_interleave` —
//!     bitwise-identical verdicts across runs and across a simulated different
//!     leaf-interleave order (per-chain budgets only);
//! (d) `first_order_unresolved_falls_through_like_unfinished` — the dovetail
//!     fall-through is the landed `Unfinished` route;
//! (e) `first_order_budget_is_source_pinned` — the budget tuple defaults, the
//!     routing census, and the Remark 3.6 parent-Jacobian pin.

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
    BoundaryOutcome, Box4, FirstOrderBudget, FirstOrderChain, FirstOrderMargin, FirstOrderOutcome,
    Point4, SCT_SEED_SUBDIV_MAX_CHILDREN, SCT_SEED_SUBDIV_MAX_DEPTH, SeedGateVerdict,
    SeedSubdivOutcome, seed_subdivide_recursion, seed_subdivide_recursion_first_order,
};

// ---------------------------------------------------------------------------
// Fixture helpers.
// ---------------------------------------------------------------------------

fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

/// Whether the closed box contains the point.
fn contains_point(b: &Box4, p: Point4) -> bool {
    (0..4).all(|axis| b[axis][0] <= p[axis] && p[axis] <= b[axis][1])
}

// ---------------------------------------------------------------------------
// (a) The stall chain: μ exits before the fixed depth ceiling.
// ---------------------------------------------------------------------------

#[test]
fn stall_chain_exits_first_order_before_the_depth_ceiling() {
    let leaf = unit();
    let target: Point4 = [0.99, 0.99, 0.99, 0.99];

    // The landed TOPO-5 path: only the defect branch descends, so exactly one
    // chain grinds to the fixed depth ceiling.
    let mut landed = |b: &Box4, _depth: u32| {
        if contains_point(b, target) {
            (SeedGateVerdict::Subdivide, BoundaryOutcome::default())
        } else {
            (SeedGateVerdict::NoCurve, BoundaryOutcome::default())
        }
    };
    let (landed_outcome, landed_census) = seed_subdivide_recursion(&leaf, &[], &mut landed);
    assert_eq!(
        landed_outcome,
        SeedSubdivOutcome::Unfinished,
        "the landed path grinds to the depth ceiling"
    );
    assert!(
        landed_census.depth_ceiling >= 1,
        "the landed path's depth ceiling fired: {landed_census:?}"
    );
    assert!(
        landed_census.subdivisions <= SCT_SEED_SUBDIV_MAX_DEPTH as usize,
        "the landed chain descends one split per level: {landed_census:?}"
    );

    // FIRST-1: a constant margin cannot improve, so the μ exit fires FIRST.
    let mut stalling = |b: &Box4, _depth: u32| {
        let margin = FirstOrderMargin::Exclusion { gap: 1.0 };
        if contains_point(b, target) {
            (
                SeedGateVerdict::Subdivide,
                BoundaryOutcome::default(),
                margin,
            )
        } else {
            (SeedGateVerdict::NoCurve, BoundaryOutcome::default(), margin)
        }
    };
    let (outcome, census) = seed_subdivide_recursion_first_order(
        &leaf,
        &[],
        FirstOrderBudget::default(),
        &mut stalling,
    );
    assert_eq!(
        outcome,
        SeedSubdivOutcome::FirstOrderUnresolved,
        "the μ improvement exit is the typed first-order outcome"
    );
    assert!(
        census.first_order_unresolved >= 1,
        "the μ stall is counted: {census:?}"
    );
    assert_eq!(
        census.depth_ceiling, 0,
        "the μ exit fires before the depth ceiling: {census:?}"
    );
    assert!(
        census.children < SCT_SEED_SUBDIV_MAX_CHILDREN,
        "the chain stays within the node budget: {census:?}"
    );
    assert!(census.first_order_consults >= 1, "the budget was consulted");
}

// ---------------------------------------------------------------------------
// (b) A resolving chain: improving margins ⇒ continue (no premature exit).
// ---------------------------------------------------------------------------

#[test]
fn improving_margin_chain_still_resolves() {
    let leaf = unit();
    let mut gate = |_b: &Box4, depth: u32| {
        let gap = 100.0f64.powi(depth as i32);
        let margin = FirstOrderMargin::Exclusion { gap };
        if depth < 3 {
            (
                SeedGateVerdict::Subdivide,
                BoundaryOutcome::default(),
                margin,
            )
        } else {
            (
                SeedGateVerdict::TraceReady { boundary_roots: 2 },
                BoundaryOutcome::default(),
                margin,
            )
        }
    };
    let (outcome, census) =
        seed_subdivide_recursion_first_order(&leaf, &[], FirstOrderBudget::default(), &mut gate);
    assert!(
        matches!(outcome, SeedSubdivOutcome::Resolved { .. }),
        "an improving chain resolves without the dovetail: {outcome:?}"
    );
    assert_eq!(
        census.first_order_unresolved, 0,
        "improving margins never trip the stall exit: {census:?}"
    );
    assert!(census.resolved >= 1, "a child certified trace-ready");
}

// ---------------------------------------------------------------------------
// (c) Determinism: same process, same run; and leaf-interleave independence.
// ---------------------------------------------------------------------------

#[test]
fn first_order_verdicts_are_deterministic_across_runs_and_interleave() {
    let leaf = unit();

    // Two identical runs in the same process are bitwise-identical.
    let mut gate_a = |_b: &Box4, depth: u32| {
        let margin = FirstOrderMargin::Exclusion { gap: 1.0 };
        if depth < 2 {
            (
                SeedGateVerdict::Subdivide,
                BoundaryOutcome::default(),
                margin,
            )
        } else {
            (
                SeedGateVerdict::TraceReady { boundary_roots: 2 },
                BoundaryOutcome::default(),
                margin,
            )
        }
    };
    let mut gate_b = |_b: &Box4, depth: u32| {
        let margin = FirstOrderMargin::Exclusion { gap: 1.0 };
        if depth < 2 {
            (
                SeedGateVerdict::Subdivide,
                BoundaryOutcome::default(),
                margin,
            )
        } else {
            (
                SeedGateVerdict::TraceReady { boundary_roots: 2 },
                BoundaryOutcome::default(),
                margin,
            )
        }
    };
    let first =
        seed_subdivide_recursion_first_order(&leaf, &[], FirstOrderBudget::default(), &mut gate_a);
    let second =
        seed_subdivide_recursion_first_order(&leaf, &[], FirstOrderBudget::default(), &mut gate_b);
    assert_eq!(first, second, "two runs are bitwise-identical");

    // Per-chain budgets only: interleaving two independent chains cannot change
    // either chain's verdict sequence (no shared counters, no atomics).
    let budget = FirstOrderBudget::default();
    let margins = [
        FirstOrderMargin::Exclusion { gap: 1.0 },
        FirstOrderMargin::Exclusion { gap: 1.0 },
        FirstOrderMargin::Exclusion { gap: 1.0 },
    ];
    let mut interleaved_a = FirstOrderChain::default();
    let mut interleaved_b = FirstOrderChain::default();
    let mut seq_a = Vec::new();
    let mut seq_b = Vec::new();
    for (index, margin) in margins.iter().enumerate() {
        let depth = (index + 1) as u32;
        seq_a.push(interleaved_a.observe(depth, 1.0, *margin, budget));
        seq_b.push(interleaved_b.observe(depth, 1.0, *margin, budget));
    }

    let mut solo_a = FirstOrderChain::default();
    let mut solo_b = FirstOrderChain::default();
    let solo_seq_a: Vec<FirstOrderOutcome> = margins
        .iter()
        .enumerate()
        .map(|(index, margin)| solo_a.observe((index + 1) as u32, 1.0, *margin, budget))
        .collect();
    let solo_seq_b: Vec<FirstOrderOutcome> = margins
        .iter()
        .enumerate()
        .map(|(index, margin)| solo_b.observe((index + 1) as u32, 1.0, *margin, budget))
        .collect();
    assert_eq!(seq_a, solo_seq_a, "chain A is interleave-independent");
    assert_eq!(seq_b, solo_seq_b, "chain B is interleave-independent");
    assert!(
        seq_a.contains(&FirstOrderOutcome::FirstOrderUnresolved),
        "the stalling chain reaches the typed exit: {seq_a:?}"
    );
}

// ---------------------------------------------------------------------------
// (d) The dovetail fall-through: FirstOrderUnresolved == Unfinished routing.
// ---------------------------------------------------------------------------

#[test]
fn first_order_unresolved_falls_through_like_unfinished() {
    let leaf = unit();

    // The landed typed-UNFINISHED route.
    let mut landed_unfinished =
        |_b: &Box4, _depth: u32| (SeedGateVerdict::Unresolved, BoundaryOutcome::default());
    let (landed, _) = seed_subdivide_recursion(&leaf, &[], &mut landed_unfinished);
    assert_eq!(landed, SeedSubdivOutcome::Unfinished);

    // The FIRST-1 stall route.
    let mut stalling = |_b: &Box4, _depth: u32| {
        (
            SeedGateVerdict::Subdivide,
            BoundaryOutcome::default(),
            FirstOrderMargin::Exclusion { gap: 1.0 },
        )
    };
    let (first_order, census) = seed_subdivide_recursion_first_order(
        &leaf,
        &[],
        FirstOrderBudget::default(),
        &mut stalling,
    );
    assert_eq!(first_order, SeedSubdivOutcome::FirstOrderUnresolved);

    // Both are non-certified-empty, so production routes BOTH to the same
    // byte-identical dovetail with the same (empty) certified boundary set; the
    // exit only re-routes work the old path would have spent.
    assert!(!matches!(landed, SeedSubdivOutcome::CertifiedEmpty));
    assert!(!matches!(first_order, SeedSubdivOutcome::CertifiedEmpty));
    assert_eq!(
        census.resolved, 0,
        "no certified seed is emitted on the unresolved exit: {census:?}"
    );
}

// ---------------------------------------------------------------------------
// (e) Source pins: the budget tuple, the routing census, and Remark 3.6.
// ---------------------------------------------------------------------------

#[test]
fn first_order_budget_is_source_pinned() {
    let source = include_str!("../src/atlas/characteristic.rs");

    // The budget tuple (defaults) and the deterministic device.
    for present in [
        "pub struct FirstOrderBudget",
        "pub max_depth: u32",
        "pub max_nodes: usize",
        "pub min_width: f64",
        "pub margin_factor: f64",
        "pub stall_rounds: u32",
        "pub const FIRST_ORDER_MAX_DEPTH: u32",
        "pub const FIRST_ORDER_MAX_NODES: usize",
        "pub const FIRST_ORDER_MIN_WIDTH: f64",
        "pub const FIRST_ORDER_MARGIN_FACTOR: f64",
        "pub const FIRST_ORDER_STALL_ROUNDS: u32",
        "pub enum FirstOrderOutcome",
        "FirstOrderOutcome::FirstOrderUnresolved",
        "pub struct FirstOrderChain",
        "pub fn observe(",
        "pub fn seed_subdivide_recursion_first_order(",
        "fn first_order_recurse(",
        "fn first_order_margin<P: CharacteristicPair>(",
        // The per-chain budget is COPIED into children (no shared state).
        "let mut low_chain = *chain;",
        "let mut high_chain = *chain;",
    ] {
        assert!(
            source.contains(present),
            "the FIRST-1 device `{present}` must exist in characteristic.rs"
        );
    }

    // The append-only routing census and the consumed SctCensus.
    for present in [
        "pub first_order_consults: usize",
        "pub first_order_unresolved: usize",
        "pub first_order_node_ceiling: usize",
        "pub first_order_width_ceiling: usize",
        "pub sct_boxes: usize",
        "fn fold_sct_census(",
        "tangent_cone::SctCensus",
        "sct_census.record(root_verdict)",
        "sct_census.record(raw)",
        "seed_subdivide_recursion_first_order(",
    ] {
        assert!(
            source.contains(present),
            "the FIRST-1 wiring `{present}` must exist in characteristic.rs"
        );
    }

    // Remark 3.6 monotonicity pin: the child gates reuse the PARENT's Jacobian
    // enclosure, and that inheritance is verdict-preserving exactly because the
    // decisive-ancestor flag is the rank margin.
    for present in [
        "tangent_cone::SctEvidence::from_jacobian(",
        "sct_jacobian,",
        "FactKind::DerivativeBounds",
        "certify_characteristic_regularity(&jacobian).is_transversal()",
    ] {
        assert!(
            source.contains(present),
            "the Remark 3.6 parent-Jacobian pin `{present}` must exist"
        );
    }
}
