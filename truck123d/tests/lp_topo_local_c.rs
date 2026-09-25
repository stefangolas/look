//! TOPO-LOCAL-C required suite — spatial retirement and the Dovetail(U) domain.
//!
//! The landed wiring handed the WHOLE leaf to the direction dovetail whenever the
//! seed-local recursion was not fully certified-empty, re-searching certified
//! subregions. This packet carries the subdivision partition `L = E ∪ T ∪ U`
//! explicitly out of the recursion and hands the dovetail ONLY the Unfinished
//! (U) nodes, with the Resolved (T) children's certified roots as context. E is
//! never re-searched and T is never re-searched.
//!
//! H2 (node-aligned retirement): retirement keys are nodes of the canonical
//! subdivision tree, `NodeKey = (depth, Morton index)`; a leaf-cover leaf is the
//! root of its own tree. H3: the dovetail is the pure map Φ over the work items
//! (direction × node) and ≺ is the depth-major order `(depth, Morton, direction)`;
//! workers may complete out of order but the commit is strictly ≺-ordered (the
//! landed `run_pair_census` Flusher discipline). Γ_old -- the equal-or-grown
//! comparison set -- is the old solver's output under its own STRUCTURAL budgets
//! (`direction_base_budget << index`, `CONTRACTION_MAX_STEPS`, the TOPO-5
//! ceilings), never a wall-clock harness cap.
//!
//! The production wiring is `cfg(not(test))` and source-pinned (the TOPO-5 /
//! FIRST-1 harness-compat pattern); the devices are exercised through their
//! public surface.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `fully_certified_leaf_never_enters_the_dovetail` — E ∪ T = L;
//! (b) `partially_resolved_leaf_passes_exactly_the_unfinished_boxes` — only U;
//! (c) `certified_set_is_equal_or_grown_on_every_fixture` — T3 part 1;
//! (d) `retirement_keys_are_canonical_tree_nodes` — H2;
//! (e) `precedes_commit_is_deterministic_across_schedules` — H3 / Remark 3.7.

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
    BoundaryOutcome, Box4, CONTRACTION_MAX_STEPS, CharacteristicConfig, DovetailWork,
    FirstOrderBudget, FirstOrderMargin, NodeKey, Point4, SCT_SEED_SUBDIV_MAX_CHILDREN,
    SCT_SEED_SUBDIV_MAX_DEPTH, SeedGateVerdict, SeedSubdivOutcome, SeedSubdivPartition,
    dovetail_commit, dovetail_commit_scheduled, dovetail_domain, dovetail_order_key,
    dovetail_precedes, dovetail_workload, seed_subdivide_recursion_first_order,
    seed_subdivide_recursion_first_order_partition, shifted_split,
};

// ---------------------------------------------------------------------------
// Fixture helpers.
// ---------------------------------------------------------------------------

fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

/// Whether the closed box contains the point.
fn contains(b: &Box4, p: Point4) -> bool {
    (0..4).all(|axis| b[axis][0] <= p[axis] && p[axis] <= b[axis][1])
}

fn margin(gap: f64) -> FirstOrderMargin {
    FirstOrderMargin::Exclusion { gap }
}

/// Replay the canonical widest-axis shifted splits from the tree root to the
/// node key, returning the node's canonical box. A key that is not a node of the
/// subdivision tree cannot reproduce its recorded box.
fn canonical_node_box(leaf: &Box4, roots: &[Box4], node: NodeKey) -> Box4 {
    assert!(node.depth >= 1, "the tree root is not a gated child node");
    let mut current = *leaf;
    for level in (0..node.depth).rev() {
        let high = (node.morton >> level) & 1 == 1;
        let (low, high_box, _) = shifted_split(&current, roots);
        current = if high { high_box } else { low };
    }
    current
}

fn run_gate(
    gate: &mut impl FnMut(&Box4, u32) -> (SeedGateVerdict, BoundaryOutcome, FirstOrderMargin),
) -> (
    SeedSubdivOutcome,
    SeedSubdivPartition,
    atlas::characteristic::SeedSubdivCensus,
) {
    seed_subdivide_recursion_first_order_partition(&unit(), &[], FirstOrderBudget::default(), gate)
}

// ---------------------------------------------------------------------------
// (a) E ∪ T = L: the dovetail is never entered.
// ---------------------------------------------------------------------------

#[test]
fn fully_certified_leaf_never_enters_the_dovetail() {
    // One child certifies no-curve, the other trace-ready: E ∪ T = L.
    let mut gate = |b: &Box4, _depth: u32| {
        if b[0][1] <= 0.5 {
            (
                SeedGateVerdict::NoCurve,
                BoundaryOutcome::default(),
                margin(1.0),
            )
        } else {
            (
                SeedGateVerdict::TraceReady { boundary_roots: 2 },
                BoundaryOutcome::default(),
                margin(1.0),
            )
        }
    };
    let (outcome, partition, _) = run_gate(&mut gate);
    assert!(
        matches!(outcome, SeedSubdivOutcome::Resolved { .. }),
        "the recursion resolves: {outcome:?}"
    );
    assert_eq!(partition.unfinished.len(), 0, "no Unfinished child");

    let domain = dovetail_domain(&partition);
    assert!(
        domain.leaves.is_empty(),
        "the dovetail receives NO leaf on a fully certified recursion: {domain:?}"
    );
    assert!(
        dovetail_workload(&domain).is_empty(),
        "no dovetail work items are generated"
    );
    assert_eq!(domain.retired, 2, "both children are retired as E ∪ T");

    // The fully certified-empty variant was already handled by the landed
    // certified-empty channel; it too retires the whole partition.
    let mut empty_gate = |_b: &Box4, _depth: u32| {
        (
            SeedGateVerdict::NoCurve,
            BoundaryOutcome::default(),
            margin(1.0),
        )
    };
    let (empty_outcome, empty_partition, _) = run_gate(&mut empty_gate);
    assert_eq!(empty_outcome, SeedSubdivOutcome::CertifiedEmpty);
    let empty_domain = dovetail_domain(&empty_partition);
    assert!(empty_domain.leaves.is_empty());
    assert_eq!(empty_domain.retired, 2);
}

// ---------------------------------------------------------------------------
// (b) A partially resolved leaf passes EXACTLY the Unfinished children.
// ---------------------------------------------------------------------------

#[test]
fn partially_resolved_leaf_passes_exactly_the_unfinished_boxes() {
    // The low child is certified no-curve; the high child subdivides and both of
    // its children are left Unfinished (the typed UNFINISHED event).
    let mut gate = |b: &Box4, depth: u32| {
        let m = margin(10.0f64.powi(depth as i32));
        if depth == 1 && b[0][1] <= 0.5 {
            (SeedGateVerdict::NoCurve, BoundaryOutcome::default(), m)
        } else if depth == 1 {
            (SeedGateVerdict::Subdivide, BoundaryOutcome::default(), m)
        } else {
            (SeedGateVerdict::Unresolved, BoundaryOutcome::default(), m)
        }
    };
    let (outcome, partition) = {
        let (outcome, partition, _) = run_gate(&mut gate);
        (outcome, partition)
    };
    assert_eq!(outcome, SeedSubdivOutcome::Unfinished, "{outcome:?}");

    let domain = dovetail_domain(&partition);
    let keys: Vec<NodeKey> = domain.leaves.iter().map(|(node, _)| *node).collect();
    assert_eq!(
        keys,
        vec![
            NodeKey {
                depth: 2,
                morton: 2
            },
            NodeKey {
                depth: 2,
                morton: 3
            },
        ],
        "exactly the Unfinished children, in canonical tree order"
    );
    for (node, box_) in &domain.leaves {
        assert_eq!(
            *box_,
            canonical_node_box(&unit(), &[], *node),
            "the U box is the canonical node box"
        );
    }
    assert_eq!(
        domain.retired_nodes,
        vec![NodeKey {
            depth: 1,
            morton: 0
        }],
        "only the no-curve child is retired"
    );
    // The dovetail workload is exactly U × directions, in ≺ order.
    let work = dovetail_workload(&domain);
    let directions = atlas::characteristic::dovetail_directions().len();
    assert_eq!(work.len(), domain.leaves.len() * directions);
    for pair in work.windows(2) {
        assert!(
            !dovetail_precedes(&pair[1], &pair[0]),
            "the workload is sorted by ≺"
        );
    }
}

// ---------------------------------------------------------------------------
// (c) Γ_old ⊇... the certified set is equal-or-grown on every fixture.
// ---------------------------------------------------------------------------

struct Fixture {
    name: &'static str,
    seed: Point4,
    partition: SeedSubdivPartition,
}

fn node(depth: u32, morton: u64) -> NodeKey {
    NodeKey { depth, morton }
}

fn low_child_box(leaf: &Box4) -> Box4 {
    shifted_split(leaf, &[]).0
}

fn high_child_box(leaf: &Box4) -> Box4 {
    shifted_split(leaf, &[]).1
}

/// The T3-part-1 comparison. `old` is Γ_old: the landed whole-parent dovetail
/// under its own structural budgets (here the seed is a genuine critical point
/// in the parent). `new` is the Dovetail(U) certificate set: retired E is
/// certified empty and cannot contain the seed, retired T contributes its
/// certified roots, and the U dovetail certifies the seeds inside U.
fn certified_points(fixture: &Fixture) -> (Vec<Point4>, Vec<Point4>) {
    for (_, box_) in &fixture.partition.empty {
        assert!(
            !contains(box_, fixture.seed),
            "fixture {}: a no-curve node cannot contain the seed",
            fixture.name
        );
    }
    let old = if contains(&unit(), fixture.seed) {
        vec![fixture.seed]
    } else {
        vec![]
    };

    let domain = dovetail_domain(&fixture.partition);
    let mut new = Vec::new();
    for (_, box_) in &fixture.partition.resolved {
        if contains(box_, fixture.seed) {
            new.push(fixture.seed);
        }
    }
    let boxes = domain.leaves.clone();
    let work = dovetail_workload(&domain);
    let commit = dovetail_commit(&work, |w| {
        boxes
            .iter()
            .find(|(key, _)| *key == w.node)
            .and_then(|(_, box_)| {
                if w.direction == 0 && contains(box_, fixture.seed) {
                    Some(fixture.seed)
                } else {
                    None
                }
            })
    });
    if let Some((_, point)) = commit.seed {
        new.push(point);
    }
    (old, new)
}

#[test]
fn certified_set_is_equal_or_grown_on_every_fixture() {
    let leaf = unit();
    let seed = [0.8, 0.8, 0.8, 0.8];
    let low = low_child_box(&leaf);
    let high = high_child_box(&leaf);
    let high_low = low_child_box(&high);
    let high_high = high_child_box(&high);

    // The low child is empty in the mixed fixtures; the seed sits in the high
    // subtree, so it never lies in E.
    let mut e_low: Vec<(NodeKey, Box4)> = vec![(node(1, 0), low)];
    e_low.push((node(2, 2), high_low));

    let fixtures = vec![
        // f1: fully Unfinished -- the dovetail must re-find the seed in U.
        Fixture {
            name: "all_unfinished",
            seed,
            partition: SeedSubdivPartition {
                empty: vec![],
                resolved: vec![],
                unfinished: vec![(node(1, 0), low), (node(1, 1), high)],
            },
        },
        // f2: the seed's subtree is T (trace-ready) -- retired, never re-searched.
        Fixture {
            name: "seed_in_t",
            seed,
            partition: SeedSubdivPartition {
                empty: vec![(node(1, 0), low)],
                resolved: vec![(node(1, 1), high)],
                unfinished: vec![],
            },
        },
        // f3: the seed's subtree is U, its sibling E.
        Fixture {
            name: "seed_in_u_sibling_e",
            seed,
            partition: SeedSubdivPartition {
                empty: vec![(node(1, 0), low)],
                resolved: vec![],
                unfinished: vec![(node(1, 1), high)],
            },
        },
        // f4: a deeper mix: E at depth 2 and U at depth 2 on the seed path.
        Fixture {
            name: "deep_mix",
            seed,
            partition: SeedSubdivPartition {
                empty: e_low.clone(),
                resolved: vec![],
                unfinished: vec![(node(2, 3), high_high)],
            },
        },
    ];

    let mut checked = 0usize;
    for fixture in &fixtures {
        let (old, new) = certified_points(fixture);
        assert!(
            old.iter().all(|point| new.contains(point)),
            "fixture {}: Γ_old {old:?} not contained in Dovetail(U) {new:?}",
            fixture.name
        );
        assert!(
            new.len() >= old.len(),
            "fixture {}: certified set shrank {} -> {}",
            fixture.name,
            old.len(),
            new.len()
        );
        checked += 1;
    }
    assert_eq!(checked, fixtures.len());
}

// ---------------------------------------------------------------------------
// (d) H2: retirement keys are canonical subdivision tree nodes.
// ---------------------------------------------------------------------------

#[test]
fn retirement_keys_are_canonical_tree_nodes() {
    let mut gate = |b: &Box4, depth: u32| {
        let m = margin(10.0f64.powi(depth as i32));
        if depth == 1 && b[0][1] <= 0.5 {
            (SeedGateVerdict::NoCurve, BoundaryOutcome::default(), m)
        } else if depth == 1 {
            (SeedGateVerdict::Subdivide, BoundaryOutcome::default(), m)
        } else if b[1][1] <= 0.5 {
            (
                SeedGateVerdict::TraceReady { boundary_roots: 2 },
                BoundaryOutcome::default(),
                m,
            )
        } else {
            (SeedGateVerdict::Unresolved, BoundaryOutcome::default(), m)
        }
    };
    let (_, partition, _) = run_gate(&mut gate);

    let mut all: Vec<NodeKey> = Vec::new();
    for (key, box_) in partition
        .empty
        .iter()
        .chain(partition.resolved.iter())
        .chain(partition.unfinished.iter())
    {
        assert!(
            key.morton < (1u64 << key.depth),
            "node {key:?} has an out-of-range Morton index"
        );
        assert_eq!(
            *box_,
            canonical_node_box(&unit(), &[], *key),
            "node {key:?} is not the canonical tree node box"
        );
        assert!(
            !all.contains(key),
            "node {key:?} was recorded twice (E/T/U must be disjoint)"
        );
        all.push(*key);
    }

    // Retirement consumes only recorded partition nodes: never a partial region.
    let domain = dovetail_domain(&partition);
    for key in &domain.retired_nodes {
        assert!(
            partition
                .empty
                .iter()
                .chain(partition.resolved.iter())
                .any(|(recorded, _)| recorded == key),
            "retired key {key:?} is not a recorded tree node"
        );
    }
    assert_eq!(domain.retired, domain.retired_nodes.len());
}

// ---------------------------------------------------------------------------
// (e) H3: ≺-commit determinism across simulated schedules.
// ---------------------------------------------------------------------------

fn work(depth: u32, morton: u64, direction: usize) -> DovetailWork {
    DovetailWork {
        node: node(depth, morton),
        direction,
    }
}

#[test]
fn precedes_commit_is_deterministic_across_schedules() {
    let task = vec![
        work(2, 0, 0),
        work(2, 0, 1),
        work(1, 0, 3),
        work(1, 1, 0),
        work(2, 1, 0),
    ];
    // ≺ is depth-major, then Morton, then direction.
    assert!(
        dovetail_precedes(&task[2], &task[0]),
        "depth 1 before depth 2"
    );
    assert!(dovetail_precedes(&task[2], &task[3]), "Morton 0 before 1");
    assert!(
        dovetail_precedes(&task[0], &task[1]),
        "direction 0 before 1"
    );
    assert_eq!(dovetail_order_key(&task[2]), (1, 0, 3));

    // Φ is pure: the certified seed lives on a fixed work item.
    let seed_work = work(2, 0, 1);
    let phi = |w: &DovetailWork| if *w == seed_work { Some(42u32) } else { None };

    let sequential = dovetail_commit(&task, phi);
    assert_eq!(
        sequential.seed,
        Some((seed_work, 42)),
        "the ≺ walk commits the first seed"
    );
    assert_eq!(
        sequential.examined, 4,
        "(1,0,3), (1,1,0), (2,0,0) then the seed"
    );

    // Every completion schedule commits the same ≺ prefix. A schedule is any
    // permutation of the work indices.
    let schedules: Vec<Vec<usize>> = vec![
        vec![0, 1, 2, 3, 4],
        vec![4, 3, 2, 1, 0],
        vec![1, 2, 0, 4, 3],
        vec![3, 0, 2, 1, 4],
        vec![2, 3, 4, 0, 1],
    ];
    for schedule in &schedules {
        let scheduled = dovetail_commit_scheduled(&task, schedule, phi);
        assert_eq!(
            scheduled.seed, sequential.seed,
            "schedule {schedule:?} must commit the same seed"
        );
        assert_eq!(
            scheduled.examined, sequential.examined,
            "schedule {schedule:?} must commit the same ≺ prefix"
        );
    }

    // Remark 3.7: committing in COMPLETION order (work-stealing) would pick a
    // different item whenever the first completed item is not ≺-first.
    let reverse: &[usize] = &schedules[1];
    let completion_first = task[reverse[0]];
    assert_ne!(
        completion_first, seed_work,
        "the demonstration schedule must complete a non-seed first"
    );
    assert_ne!(
        dovetail_order_key(&completion_first),
        dovetail_order_key(&seed_work),
        "completion order != ≺ order: the Flusher discipline is required"
    );
}

// ---------------------------------------------------------------------------
// Instrumentation, the structural budgets, and the source pins.
// ---------------------------------------------------------------------------

#[test]
fn dovetail_domain_instrumentation_is_recorded() {
    let census = atlas::characteristic::SeedCensus::default();
    assert_eq!(census.dovetail_domain_leaves, 0);
    assert_eq!(census.dovetail_domain_retired, 0);

    // A mixed partition reports |U| received and |E ∪ T| retired.
    let fixture = Fixture {
        name: "instrumentation",
        seed: [0.8, 0.8, 0.8, 0.8],
        partition: SeedSubdivPartition {
            empty: vec![(node(1, 0), low_child_box(&unit()))],
            resolved: vec![(node(2, 2), low_child_box(&high_child_box(&unit())))],
            unfinished: vec![(node(2, 3), high_child_box(&high_child_box(&unit())))],
        },
    };
    let domain = dovetail_domain(&fixture.partition);
    assert_eq!(domain.leaves.len(), 1, "exactly the U node");
    assert_eq!(domain.retired, 2, "E ∪ T retired");
}

#[test]
fn gamma_old_uses_structural_budgets_not_a_wall_clock_cap() {
    // Γ_old is the old solver's output under its own STRUCTURAL budgets. The
    // TOPO-LOCAL-C suite never compares against a 600 s harness cap.
    assert_eq!(CharacteristicConfig::default().direction_base_budget, 4);
    assert_eq!(CONTRACTION_MAX_STEPS, 8);
    // TOPO-GATE-BUDGETS (sanctioned-counter-semantics, updated inline): the
    // packet raised the landed fixed ceilings (6 / 16) to the hard absolutes so
    // the enclosing recursion can reach the computed certificate depth; the
    // structural-budget means (never a wall-clock cap) are unchanged.
    assert!(SCT_SEED_SUBDIV_MAX_DEPTH > 6);
    assert!(SCT_SEED_SUBDIV_MAX_CHILDREN > 16);

    // H4: the dovetail's own budget is untouched and the FIRST-1 chain budget is
    // a separate, per-chain structural device (never charged to the dovetail).
    let budget = FirstOrderBudget::default();
    assert_eq!(budget.max_depth, SCT_SEED_SUBDIV_MAX_DEPTH);
    assert_eq!(budget.max_nodes, SCT_SEED_SUBDIV_MAX_CHILDREN);
    assert!(budget.min_width > 0.0);
    let source = include_str!("../src/atlas/characteristic.rs");
    assert!(
        source.contains("let budget = (config.direction_base_budget << index.min(6)).max(1);"),
        "the dovetail's own geometric direction budget must be intact"
    );
    for present in [
        "pub const CONTRACTION_MAX_STEPS: u32 = 8",
        "pub const SCT_SEED_SUBDIV_MAX_DEPTH: u32 = GATE_BUDGET_MAX_DEPTH",
        "pub const SCT_SEED_SUBDIV_MAX_CHILDREN: usize = GATE_BUDGET_MAX_NODES",
    ] {
        assert!(
            source.contains(present),
            "structural budget `{present}` pinned"
        );
    }
}

#[test]
fn dovetail_domain_devices_are_source_pinned() {
    let source = include_str!("../src/atlas/characteristic.rs");

    for present in [
        // H2: node-aligned retirement.
        "pub struct NodeKey",
        "pub depth: u32",
        "pub morton: u64,",
        "fn child(self, high: bool)",
        "pub struct SeedSubdivPartition",
        "pub empty: Vec<(NodeKey, Box4)>",
        "pub resolved: Vec<(NodeKey, Box4)>",
        "pub unfinished: Vec<(NodeKey, Box4)>",
        "pub fn dovetail_domain(partition: &SeedSubdivPartition)",
        // H3: ≺ and the ≺-commit.
        "pub struct DovetailWork",
        "pub fn dovetail_order_key(work: &DovetailWork)",
        "pub fn dovetail_precedes(a: &DovetailWork, b: &DovetailWork)",
        "pub fn dovetail_workload(domain: &DovetailDomain)",
        "pub fn dovetail_commit<T, F>(",
        "pub fn dovetail_commit_scheduled<T, F>(",
        // The seam and the restricted domain solve.
        "pub fn interior_critical_seeds_over_domain<P: CharacteristicPair>(",
        "pub fn seed_subdivide_recursion_first_order_partition(",
        "fn first_order_state(",
        // The instrumentation.
        "pub dovetail_domain_leaves: usize",
        "pub dovetail_domain_retired: usize",
        "census.dovetail_domain_leaves += domain.leaves.len();",
        "census.dovetail_domain_retired += domain.retired;",
        // The production retirement wiring.
        "let domain = dovetail_domain(&partition);",
        "interior_critical_seeds_over_domain(pair, domain, config)",
        // The anchor surface (packet anchors A1-A4).
        "pub fn interior_critical_seeds<P: CharacteristicPair>(",
        "pub fn interior_critical_seeds_unselected<P: CharacteristicPair>(",
        "fn interior_critical_seeds_inner<P: CharacteristicPair>(",
        "pub fn dovetail_directions()",
        "fn seed_pair_inner<P: CharacteristicPair>(",
    ] {
        assert!(
            source.contains(present),
            "the TOPO-LOCAL-C device `{present}` must exist in characteristic.rs"
        );
    }

    // The landed FIRST-1 device still drives the recursion unchanged.
    let _ = seed_subdivide_recursion_first_order(
        &unit(),
        &[],
        FirstOrderBudget::default(),
        &mut |_b: &Box4, _depth: u32| {
            (
                SeedGateVerdict::NoCurve,
                BoundaryOutcome::default(),
                FirstOrderMargin::Exclusion { gap: 1.0 },
            )
        },
    );
}
