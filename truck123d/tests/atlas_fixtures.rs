//! CT-000-ATLAS-CONTRACT-SHIM — the shared Contact Atlas ground-truth fixture
//! kit and the frozen-contract acceptance suite.
//!
//! The fixture kit holds analytic compositions whose volumes are machine-checked
//! against closed forms: abutting boxes (a shared planar face), nested boxes, a
//! known parallel-cylinder overlap pair, and a nested group tree. Every later
//! Contact Atlas wave's tests consume these ground truths.
//!
//! The suite also pins the three frozen contracts: the scheduler's
//! deterministic best-first order and its three gates, and the refusal
//! vocabulary's constructor round-trip.

use std::collections::HashSet;
use std::f64::consts::PI;

use truck123d::atlas::contract::{
    CandidatePair, CoSupportAnswer, CoSupportOracle, ConstructionIdentity, ConstructionSubtree,
    FallbackCell, FallbackCellResidual, Orientation, PlacedConstruction, PrecisionTag,
    REFINE_FANOUT, Residual, RigidPlacement, SharedDecomposition, TraceSpanResidual, interval,
    interval_add, interval_hull, interval_scale, interval_width,
};
use truck123d::atlas::refusal::{AtlasRefusal, LandedBooleanVolumeRefusal};
use truck123d::atlas::scheduler::{
    AbsoluteWidthGate, BracketDecision, Candidate, DecisionGate, Gate, MixedWidthGate,
    ScheduleBudget, Scheduler, SchedulerRefusal, VolumeBracket,
};

// ---------------------------------------------------------------------------
// The fixture kit: analytic ground-truth compositions.
// ---------------------------------------------------------------------------

/// A closed axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixtureBox {
    /// The lower corner.
    pub lo: [f64; 3],
    /// The upper corner.
    pub hi: [f64; 3],
}

impl FixtureBox {
    /// Builds a box, asserting `lo <= hi` per axis.
    pub fn new(lo: [f64; 3], hi: [f64; 3]) -> Self {
        assert!(lo.iter().zip(hi.iter()).all(|(low, high)| low <= high));
        FixtureBox { lo, hi }
    }

    /// The exact volume.
    pub fn volume(&self) -> f64 {
        (self.hi[0] - self.lo[0]) * (self.hi[1] - self.lo[1]) * (self.hi[2] - self.lo[2])
    }

    /// The exact volume of the intersection with `other`.
    pub fn intersection_volume(&self, other: &FixtureBox) -> f64 {
        let mut volume = 1.0;
        for axis in 0..3 {
            let lo = self.lo[axis].max(other.lo[axis]);
            let hi = self.hi[axis].min(other.hi[axis]);
            volume *= (hi - lo).max(0.0);
        }
        volume
    }
}

/// A right circular cylinder with its axis parallel to `z`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixtureCylinder {
    /// The base radius.
    pub radius: f64,
    /// The height.
    pub height: f64,
    /// The axis position in the `xy` plane.
    pub center_xy: [f64; 2],
}

impl FixtureCylinder {
    /// The exact volume `pi r^2 h`.
    pub fn volume(&self) -> f64 {
        PI * self.radius * self.radius * self.height
    }
}

/// The analytic overlap area of two equal circles of radius `r` whose centers
/// are `d` apart.
pub fn circle_lens_area(r: f64, d: f64) -> f64 {
    if d >= 2.0 * r {
        return 0.0;
    }
    if d <= 0.0 {
        return PI * r * r;
    }
    2.0 * r * r * (d / (2.0 * r)).acos() - 0.5 * d * (4.0 * r * r - d * d).sqrt()
}

/// The exact overlap volume of two parallel cylinders.
pub fn parallel_cylinder_overlap(a: &FixtureCylinder, b: &FixtureCylinder) -> f64 {
    let dx = a.center_xy[0] - b.center_xy[0];
    let dy = a.center_xy[1] - b.center_xy[1];
    let distance = (dx * dx + dy * dy).sqrt();
    circle_lens_area(a.radius.min(b.radius), distance) * a.height.min(b.height)
}

/// An independent midpoint-rule check of the lens area `4 ∫_{d/2}^{r} sqrt(r^2
/// - x^2) dx`.
pub fn lens_area_quadrature(r: f64, d: f64, steps: usize) -> f64 {
    let lo = d * 0.5;
    let step = (r - lo) / steps as f64;
    let mut sum = 0.0;
    for index in 0..steps {
        let x = lo + (index as f64 + 0.5) * step;
        sum += (r * r - x * x).max(0.0).sqrt();
    }
    4.0 * sum * step
}

/// Fixture 1: two unit cubes sharing the planar face `x = 1`.
///
/// Exact: `V(A) = V(B) = 1`, `V(A ∩ B) = 0`, `V(A ∪ B) = 2`,
/// `V(A \ B) = 1`.
pub fn abutting_boxes() -> (FixtureBox, FixtureBox) {
    (
        FixtureBox::new([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        FixtureBox::new([1.0, 0.0, 0.0], [2.0, 1.0, 1.0]),
    )
}

/// Fixture 2: a unit cube nested inside a `3 x 3 x 3` cube.
///
/// Exact: `V(A) = 27`, `V(B) = 1`, `V(A ∩ B) = 1`, `V(A ∪ B) = 27`,
/// `V(A \ B) = 26`.
pub fn nested_boxes() -> (FixtureBox, FixtureBox) {
    (
        FixtureBox::new([0.0, 0.0, 0.0], [3.0, 3.0, 3.0]),
        FixtureBox::new([1.0, 1.0, 1.0], [2.0, 2.0, 2.0]),
    )
}

/// Fixture 3: two parallel unit-radius cylinders of height 2, centers 1 apart.
///
/// Exact: each volume `2π`, overlap `4π/3 - √3`, union `8π/3 + √3`,
/// difference `2π/3 + √3`.
pub fn cylinder_overlap_pair() -> (FixtureCylinder, FixtureCylinder) {
    (
        FixtureCylinder {
            radius: 1.0,
            height: 2.0,
            center_xy: [0.0, 0.0],
        },
        FixtureCylinder {
            radius: 1.0,
            height: 2.0,
            center_xy: [1.0, 0.0],
        },
    )
}

/// A nested group tree of solids.
#[derive(Debug, Clone, PartialEq)]
pub enum GroupNode {
    /// A solid leaf.
    Leaf(FixtureBox),
    /// An ordered group of children.
    Group(Vec<GroupNode>),
}

impl GroupNode {
    /// The total exact volume of the tree.
    pub fn total_volume(&self) -> f64 {
        match self {
            GroupNode::Leaf(box_) => box_.volume(),
            GroupNode::Group(children) => children.iter().map(GroupNode::total_volume).sum(),
        }
    }

    /// The number of solid leaves.
    pub fn leaf_count(&self) -> usize {
        match self {
            GroupNode::Leaf(_) => 1,
            GroupNode::Group(children) => children.iter().map(GroupNode::leaf_count).sum(),
        }
    }

    /// The leaves in deterministic depth-first order.
    pub fn leaves(&self) -> Vec<&FixtureBox> {
        let mut out = Vec::new();
        self.collect_leaves(&mut out);
        out
    }

    fn collect_leaves<'a>(&'a self, out: &mut Vec<&'a FixtureBox>) {
        match self {
            GroupNode::Leaf(box_) => out.push(box_),
            GroupNode::Group(children) => {
                for child in children {
                    child.collect_leaves(out);
                }
            }
        }
    }
}

/// Fixture 4: a nested group tree `root -> {group -> {box, box}, box}` with
/// three unit leaves (total volume 3).
pub fn nested_group_tree() -> GroupNode {
    GroupNode::Group(vec![
        GroupNode::Group(vec![
            GroupNode::Leaf(FixtureBox::new([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])),
            GroupNode::Leaf(FixtureBox::new([1.0, 0.0, 0.0], [2.0, 1.0, 1.0])),
        ]),
        GroupNode::Leaf(FixtureBox::new([0.0, 0.0, 1.0], [1.0, 1.0, 2.0])),
    ])
}

// ---------------------------------------------------------------------------
// Fixture ground-truth assertions.
// ---------------------------------------------------------------------------

#[test]
fn abutting_boxes_ground_truth() {
    let (a, b) = abutting_boxes();
    assert_eq!(a.volume(), 1.0);
    assert_eq!(b.volume(), 1.0);
    assert_eq!(a.intersection_volume(&b), 0.0);
    assert_eq!(a.volume() + b.volume() - a.intersection_volume(&b), 2.0);
    assert_eq!(a.volume() - a.intersection_volume(&b), 1.0);
}

#[test]
fn nested_boxes_ground_truth() {
    let (outer, inner) = nested_boxes();
    assert_eq!(outer.volume(), 27.0);
    assert_eq!(inner.volume(), 1.0);
    assert_eq!(outer.intersection_volume(&inner), 1.0);
    assert_eq!(
        outer.volume() + inner.volume() - outer.intersection_volume(&inner),
        27.0
    );
    assert_eq!(outer.volume() - outer.intersection_volume(&inner), 26.0);
}

#[test]
fn cylinder_overlap_ground_truth() {
    let (a, b) = cylinder_overlap_pair();
    assert!((a.volume() - 2.0 * PI).abs() < 1e-15);
    assert!((b.volume() - 2.0 * PI).abs() < 1e-15);

    let overlap = parallel_cylinder_overlap(&a, &b);
    let expected_overlap = 4.0 * PI / 3.0 - 3.0_f64.sqrt();
    assert!((overlap - expected_overlap).abs() < 1e-12);

    // Independent machine check: midpoint quadrature of the lens area.
    let quadrature = 2.0 * lens_area_quadrature(1.0, 1.0, 200_000);
    assert!((overlap - quadrature).abs() < 1e-6);

    let union = a.volume() + b.volume() - overlap;
    assert!((union - (8.0 * PI / 3.0 + 3.0_f64.sqrt())).abs() < 1e-12);
    let difference = a.volume() - overlap;
    assert!((difference - (2.0 * PI / 3.0 + 3.0_f64.sqrt())).abs() < 1e-12);
}

#[test]
fn nested_group_tree_ground_truth() {
    let tree = nested_group_tree();
    assert_eq!(tree.leaf_count(), 3);
    assert_eq!(tree.total_volume(), 3.0);

    match &tree {
        GroupNode::Group(children) => {
            assert_eq!(children.len(), 2);
            assert!(matches!(&children[0], GroupNode::Group(inner) if inner.len() == 2));
            assert!(matches!(&children[1], GroupNode::Leaf(_)));
        }
        GroupNode::Leaf(_) => panic!("expected a nested group root"),
    }

    let leaves = tree.leaves();
    assert_eq!(leaves.len(), 3);
    assert_eq!(leaves[0].lo, [0.0, 0.0, 0.0]);
    assert_eq!(leaves[1].lo, [1.0, 0.0, 0.0]);
    assert_eq!(leaves[2].lo, [0.0, 0.0, 1.0]);
}

// ---------------------------------------------------------------------------
// Contract 5: the refusal vocabulary.
// ---------------------------------------------------------------------------

#[test]
fn refusal_codes_round_trip() {
    let mut seen = HashSet::new();
    for refusal in AtlasRefusal::ALL {
        let code = refusal.code();
        assert!(seen.insert(code), "duplicate refusal code {code}");
        assert_eq!(AtlasRefusal::from_code(code), Some(refusal));
        let serialized = serde_json::to_value(refusal).expect("the refusal serializes");
        assert_eq!(serialized.as_str(), Some(code));
    }
    assert_eq!(seen.len(), 12);
    assert_eq!(AtlasRefusal::from_code("not_a_code"), None);
    assert!(AtlasRefusal::RefinementBudgetExceeded.is_budget());
    assert!(!AtlasRefusal::ArrangementUncertified.is_budget());
}

#[test]
fn landed_transversality_code_is_aliased() {
    let landed = serde_json::to_value(LandedBooleanVolumeRefusal::TransversalityUncertified)
        .expect("the landed refusal serializes");
    assert_eq!(
        landed.as_str(),
        Some(AtlasRefusal::TransversalityUncertified.code())
    );
}

// ---------------------------------------------------------------------------
// Contract 1: the residual object model.
// ---------------------------------------------------------------------------

#[test]
fn residual_refine_encloses_and_shrinks() {
    let parent = Residual::TraceSpan(TraceSpanResidual::new(0.0, 1.0, 42, 7));
    let children = parent.refine();
    assert_eq!(children.len(), REFINE_FANOUT);
    for child in &children {
        let phi = child.phi();
        assert!(phi[0] >= 0.0 && phi[1] <= 1.0);
        assert!(interval_width(phi) < interval_width(parent.phi()));
        assert_ne!(child.canonical_id(), parent.canonical_id());
    }
    // The children cover the parent with no gap.
    let lower = children[0].phi();
    let upper = children[1].phi();
    assert!(lower[1] >= 0.5 && upper[0] <= 0.5);
    // Deterministic identity.
    assert_eq!(parent.refine(), children);
    // A zero-width support is a leaf.
    let leaf = Residual::TraceSpan(TraceSpanResidual::new(1.0, 1.0, 1, 0));
    assert!(leaf.refine().is_empty());
}

#[test]
fn fallback_cell_refines_along_longest_axis() {
    let cell = FallbackCell::new([0.0, 0.0, 0.0], [4.0, 2.0, 1.0]);
    let parent = Residual::FallbackCell(FallbackCellResidual::new(0.0, 4.0, 11, cell));
    let children = parent.refine();
    assert_eq!(children.len(), REFINE_FANOUT);
    for child in &children {
        match child {
            Residual::FallbackCell(child) => {
                assert!(child.cell.hi[0] - child.cell.lo[0] < 4.0);
                assert_eq!(child.cell.hi[1] - child.cell.lo[1], 2.0);
                assert_eq!(child.cell.hi[2] - child.cell.lo[2], 1.0);
            }
            Residual::TraceSpan(_) => panic!("expected a fallback cell child"),
        }
    }
}

#[test]
fn interval_helpers_round_outward() {
    let sum = interval_add(interval(0.1, 0.1), interval(0.2, 0.2));
    let exact = 0.1_f64 + 0.2_f64;
    assert!(sum[0] <= exact && exact <= sum[1]);

    let hull = interval_hull(interval(0.0, 1.0), interval(-1.0, 0.5));
    assert!(hull[0] < -1.0);
    assert!(hull[1] > 1.0);

    let scaled = interval_scale(interval(-1.0, 2.0), -2.0);
    assert!(scaled[0] <= -4.0 && -4.0 <= scaled[1]);
    assert!(scaled[0] < -4.0 || scaled[1] > 2.0);

    assert_eq!(interval_width(interval(0.0, 3.0)), 3.0);
}

// ---------------------------------------------------------------------------
// Contract 3: the co-support oracle contract.
// ---------------------------------------------------------------------------

struct FixedOracle;

impl CoSupportOracle for FixedOracle {
    fn answer(&self, pair: CandidatePair) -> CoSupportAnswer {
        if pair.left == pair.right {
            CoSupportAnswer::Resolved {
                decomposition: SharedDecomposition {
                    cells: vec![pair.left],
                },
                orientations: vec![Orientation::Same],
            }
        } else {
            CoSupportAnswer::UnknownPositiveAreaOverlap
        }
    }
}

#[test]
fn cosupport_unknown_maps_to_refusal() {
    let oracle = FixedOracle;
    assert_eq!(
        oracle.answer(CandidatePair { left: 1, right: 1 }).refusal(),
        None
    );
    assert_eq!(
        oracle.answer(CandidatePair { left: 1, right: 2 }).refusal(),
        Some(AtlasRefusal::CoincidentSupportUncertified)
    );
    match oracle.answer(CandidatePair { left: 2, right: 2 }) {
        CoSupportAnswer::Resolved {
            decomposition,
            orientations,
        } => {
            assert_eq!(decomposition.cells, vec![2]);
            assert_eq!(orientations, vec![Orientation::Same]);
        }
        other => panic!("expected a resolved answer, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Contract 4: ConstructionIdentity.
// ---------------------------------------------------------------------------

#[test]
fn construction_identity_is_content_addressed_and_placement_invariant() {
    let subtree = ConstructionSubtree::group(
        "union",
        vec![
            ConstructionSubtree::leaf("box", vec![0, 1, 1, 1]),
            ConstructionSubtree::leaf("box", vec![1, 1, 1, 1]),
        ],
    );
    let same = subtree.clone();
    let identity = ConstructionIdentity::of(&subtree, PrecisionTag(24));
    assert_eq!(identity, ConstructionIdentity::of(&same, PrecisionTag(24)));
    assert_eq!(identity.cache_key(), identity.content_hash);

    let different_content = ConstructionSubtree::leaf("box", vec![2, 1, 1, 1]);
    assert_ne!(
        ConstructionIdentity::of(&different_content, PrecisionTag(24)).content_hash,
        identity.content_hash
    );

    let different_precision = ConstructionIdentity::of(&subtree, PrecisionTag(32));
    assert_ne!(different_precision.content_hash, identity.content_hash);

    // Rigid placement must not change the identity (Theorem 8C).
    let placed = PlacedConstruction::new(
        identity.clone(),
        RigidPlacement {
            translation: [3.0, 4.0, 5.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
        },
    );
    assert_eq!(placed.identity, identity);
    assert_eq!(placed.identity.cache_key(), identity.content_hash);
}

// ---------------------------------------------------------------------------
// Contract 2: the scheduler and its three gates.
// ---------------------------------------------------------------------------

fn candidate(width: f64, id: u64, volume: VolumeBracket) -> Candidate {
    Candidate::new(
        Residual::TraceSpan(TraceSpanResidual::new(0.0, width, id, 0)),
        volume,
    )
}

#[test]
fn scheduler_orders_by_width_then_id() {
    let mut scheduler = Scheduler::new(AbsoluteWidthGate { tau: 0.0 }, ScheduleBudget::new(0));
    scheduler.push(candidate(2.0, 5, VolumeBracket::new(0.0, 0.0)));
    scheduler.push(candidate(2.0, 3, VolumeBracket::new(0.0, 0.0)));
    scheduler.push(candidate(1.0, 9, VolumeBracket::new(0.0, 0.0)));

    assert_eq!(scheduler.len(), 3);
    assert_eq!(scheduler.pop().expect("a candidate").canonical_id(), 3);
    assert_eq!(scheduler.pop().expect("a candidate").canonical_id(), 5);
    assert_eq!(scheduler.pop().expect("a candidate").canonical_id(), 9);
    assert!(scheduler.is_empty());
    assert_eq!(scheduler.pop(), None);
}

#[test]
fn absolute_gate_respects_tau() {
    let gate = AbsoluteWidthGate { tau: 1.0 };
    assert!(gate.accepts(&candidate(0.5, 1, VolumeBracket::new(0.0, 0.0))));
    assert!(gate.accepts(&candidate(1.0, 1, VolumeBracket::new(0.0, 0.0))));
    assert!(!gate.accepts(&candidate(1.5, 1, VolumeBracket::new(0.0, 0.0))));
}

#[test]
fn mixed_gate_respects_relative_term() {
    let gate = MixedWidthGate {
        eps_abs: 0.1,
        eps_rel: 0.01,
    };
    // threshold = 0.1 + 0.01 * 100 = 1.1
    assert!(gate.accepts(&candidate(1.0, 1, VolumeBracket::new(100.0, 200.0))));
    assert!(!gate.accepts(&candidate(1.2, 1, VolumeBracket::new(100.0, 200.0))));
    // A negative V_lo clamps to 0: threshold = 0.1
    assert!(!gate.accepts(&candidate(0.5, 1, VolumeBracket::new(-50.0, -40.0))));
    assert!(gate.accepts(&candidate(0.05, 1, VolumeBracket::new(-50.0, -40.0))));
}

#[test]
fn decision_gate_resolves_or_abstains() {
    let gate = DecisionGate { x: 5.0 };
    assert_eq!(
        gate.decide(&candidate(1.0, 1, VolumeBracket::new(6.0, 7.0))),
        BracketDecision::Above
    );
    assert_eq!(
        gate.decide(&candidate(1.0, 1, VolumeBracket::new(3.0, 4.0))),
        BracketDecision::AtOrBelow
    );
    assert_eq!(
        gate.decide(&candidate(1.0, 1, VolumeBracket::new(4.0, 6.0))),
        BracketDecision::Undecided
    );
    assert!(gate.accepts(&candidate(1.0, 1, VolumeBracket::new(6.0, 7.0))));
    assert!(gate.accepts(&candidate(1.0, 1, VolumeBracket::new(3.0, 4.0))));
    assert!(!gate.accepts(&candidate(1.0, 1, VolumeBracket::new(4.0, 6.0))));
}

#[test]
fn scheduler_run_accepts_when_gate_holds() {
    let mut scheduler = Scheduler::new(AbsoluteWidthGate { tau: 0.75 }, ScheduleBudget::new(4));
    scheduler.push(candidate(0.5, 1, VolumeBracket::new(10.0, 11.0)));
    let accepted = scheduler.run().expect("the gate accepts immediately");
    assert_eq!(accepted.canonical_id(), 1);
    assert_eq!(scheduler.spent(), 0);
}

#[test]
fn scheduler_run_refines_until_acceptance() {
    let mut scheduler = Scheduler::new(AbsoluteWidthGate { tau: 0.3 }, ScheduleBudget::new(4));
    scheduler.push(candidate(1.0, 1, VolumeBracket::new(0.0, 0.0)));
    let accepted = scheduler.run().expect("refinement reaches the gate");
    assert!(accepted.width() <= 0.3);
    assert!(scheduler.spent() >= 1);
}

#[test]
fn scheduler_run_refuses_when_budget_exhausted() {
    let mut scheduler = Scheduler::new(AbsoluteWidthGate { tau: -1.0 }, ScheduleBudget::new(3));
    scheduler.push(candidate(1.0, 1, VolumeBracket::new(4.0, 5.0)));
    let refusal = scheduler.run().expect_err("the gate never accepts");
    match refusal {
        SchedulerRefusal::BudgetExhausted { bracket } => {
            assert_eq!(bracket, VolumeBracket::new(4.0, 5.0));
        }
        SchedulerRefusal::EmptyQueue { .. } => panic!("expected budget exhaustion"),
    }
    assert_eq!(scheduler.spent(), 3);
    assert_eq!(refusal.bracket(), VolumeBracket::new(4.0, 5.0));
}

#[test]
fn scheduler_run_refuses_on_empty_queue() {
    let mut scheduler = Scheduler::new(AbsoluteWidthGate { tau: 1.0 }, ScheduleBudget::new(3));
    let refusal = scheduler.run().expect_err("an empty queue refuses");
    assert_eq!(
        refusal,
        SchedulerRefusal::EmptyQueue {
            bracket: VolumeBracket::new(0.0, 0.0)
        }
    );
    assert_eq!(refusal.bracket(), VolumeBracket::new(0.0, 0.0));
}
