//! CT-200-BVH-CORE required suite — the certified bounding-hull BVH and the
//! node-pair lower-bound contract (P5 core, spec §6 / Theorem 8).
//!
//! The harness under test is `truck123d/src/atlas/bvh.rs`. The CT-000 spine
//! (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this Wave-2
//! leaf, and the packet's `write_allow` covers only the module and this suite,
//! so no module-registration edit is made (the CT-201 / CT-202 precedent). The
//! suite compiles the module directly with `#[path]`; the module is
//! deliberately std-only, so it builds with no other crate items.
//!
//! The suite pins the frozen contracts:
//!
//! * the build is deterministic and insertion-order independent (the same
//!   hull set built twice, and built from a reversed list, yields an identical
//!   tree);
//! * the tree is balanced and its depth obeys the median-split bound;
//! * the pair search is exact against an independent brute-force all-pairs
//!   scan on the same inputs — no false prunes and no missed pairs — for both
//!   the two-tree and the self-pair traversals;
//! * the [`lb_gap`] lower bound is one-sided: its per-axis lower endpoint never
//!   exceeds the true axis gap of any contained leaf pair, so a prune is always
//!   certified by strict separation.
//!
//! Geometry expectations are independent closed forms (an exact box-gap
//! predicate), never re-derived through the tree under test.

#[path = "../src/atlas/bvh.rs"]
mod bvh;

use bvh::{
    Bvh, HullBox, LeafHull, Node, candidate_pairs, candidate_pairs_self, lb_gap, prune, separated,
};

// ---------------------------------------------------------------------------
// Independent brute-force oracle.
//
// The exact, un-rounded separation predicate on the caller's boxes. The suite
// fixtures use integer-coordinate boxes, so outward rounding by one ulp never
// changes a strict-separation decision and the brute-force set is exactly the
// tree's candidate set.
// ---------------------------------------------------------------------------

/// Whether two boxes are strictly separated on some axis (exact test).
fn box_separated(a: &HullBox, b: &HullBox) -> bool {
    (0..3).any(|axis| a.hi[axis] < b.lo[axis] || b.hi[axis] < a.lo[axis])
}

/// The exact gap between two boxes on `axis` (`0` when they overlap or touch).
fn box_gap(a: &HullBox, b: &HullBox, axis: usize) -> f64 {
    if a.hi[axis] < b.lo[axis] {
        b.lo[axis] - a.hi[axis]
    } else if b.hi[axis] < a.lo[axis] {
        a.lo[axis] - b.hi[axis]
    } else {
        0.0
    }
}

/// The brute-force self-pair set: every unordered pair of distinct leaves that
/// is not strictly separated, canonically ordered and sorted.
fn brute_self(leaves: &[LeafHull]) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    for i in 0..leaves.len() {
        for j in (i + 1)..leaves.len() {
            if !box_separated(&leaves[i].hull, &leaves[j].hull) {
                let (a, b) = (leaves[i].canonical_id, leaves[j].canonical_id);
                out.push(if a <= b { (a, b) } else { (b, a) });
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The brute-force cross-pair set between two leaf lists.
fn brute_cross(a: &[LeafHull], b: &[LeafHull]) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    for left in a {
        for right in b {
            if !box_separated(&left.hull, &right.hull) {
                out.push((left.canonical_id, right.canonical_id));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// A deterministic grid of `n` size-3 boxes at even integer coordinates.
///
/// Coordinates repeat, so the set mixes genuinely overlapping, face-touching,
/// and strictly separated configurations — a stress test for the prune.
fn grid_leaves(n: usize) -> Vec<LeafHull> {
    (0..n)
        .map(|i| {
            let x = ((i * 7) % 13) as f64 * 2.0;
            let y = ((i * 5) % 13) as f64 * 2.0;
            let z = ((i * 3) % 13) as f64 * 2.0;
            LeafHull::new(
                i as u64,
                HullBox::new([x, y, z], [x + 3.0, y + 3.0, z + 3.0]),
            )
        })
        .collect()
}

/// A leaf list translated by `offset`, keeping the canonical ids.
fn shifted(leaves: &[LeafHull], offset: [f64; 3]) -> Vec<LeafHull> {
    leaves
        .iter()
        .map(|leaf| {
            LeafHull::new(
                leaf.canonical_id,
                HullBox::new(
                    [
                        leaf.hull.lo[0] + offset[0],
                        leaf.hull.lo[1] + offset[1],
                        leaf.hull.lo[2] + offset[2],
                    ],
                    [
                        leaf.hull.hi[0] + offset[0],
                        leaf.hull.hi[1] + offset[1],
                        leaf.hull.hi[2] + offset[2],
                    ],
                ),
            )
        })
        .collect()
}

fn ceil_log2(n: usize) -> usize {
    debug_assert!(n >= 1);
    (usize::BITS - (n - 1).leading_zeros()) as usize
}

fn floor_log2(n: usize) -> usize {
    debug_assert!(n >= 1);
    (usize::BITS - 1 - n.leading_zeros()) as usize
}

// ---------------------------------------------------------------------------
// Degenerate trees.
// ---------------------------------------------------------------------------

#[test]
fn empty_tree_is_inert() {
    let tree = Bvh::build(&[]);
    assert!(tree.is_empty());
    assert_eq!(tree.root(), None);
    assert_eq!(tree.node_count(), 0);
    assert_eq!(tree.leaf_count(), 0);
    assert_eq!(tree.height(), 0);
    assert!(candidate_pairs_self(&tree).is_empty());
    assert!(candidate_pairs(&tree, &tree).is_empty());
}

#[test]
fn single_leaf_tree_is_a_leaf() {
    let tree = Bvh::build(&grid_leaves(1));
    assert!(!tree.is_empty());
    assert_eq!(tree.node_count(), 1);
    assert_eq!(tree.leaf_count(), 1);
    assert_eq!(tree.height(), 1);
    assert_eq!(tree.leaf_ids(), vec![0]);
    assert!(candidate_pairs_self(&tree).is_empty());
    let root = tree.root().expect("non-empty tree has a root");
    assert!(tree.node(root).is_leaf());
    assert!(tree.node(root).canonical_id().is_some());
}

// ---------------------------------------------------------------------------
// Known overlap / disjoint configurations.
// ---------------------------------------------------------------------------

#[test]
fn overlapping_leaves_are_candidates() {
    let leaves = vec![
        LeafHull::new(0, HullBox::new([0.0; 3], [1.0; 3])),
        LeafHull::new(1, HullBox::new([0.5, 0.5, 0.5], [1.5, 1.5, 1.5])),
    ];
    let tree = Bvh::build(&leaves);
    assert_eq!(candidate_pairs_self(&tree), vec![(0, 1)]);
    assert!(!box_separated(&leaves[0].hull, &leaves[1].hull));
}

#[test]
fn disjoint_leaves_are_pruned() {
    let leaves = vec![
        LeafHull::new(0, HullBox::new([0.0; 3], [1.0; 3])),
        LeafHull::new(1, HullBox::new([5.0; 3], [6.0; 3])),
    ];
    let tree = Bvh::build(&leaves);
    assert!(candidate_pairs_self(&tree).is_empty());
    let root = tree.root().expect("non-empty tree has a root");
    let left = tree.node(root);
    let _ = left;
    // The two leaves are the root's children; the root itself is not a leaf.
    assert!(!tree.node(root).is_leaf());
    assert!(box_separated(&leaves[0].hull, &leaves[1].hull));
}

#[test]
fn touching_leaves_are_not_pruned() {
    // Face contact (`a.hi == b.lo`) is not strict separation: it must be
    // reported as a candidate, exactly as the exact box test does.
    let leaves = vec![
        LeafHull::new(0, HullBox::new([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])),
        LeafHull::new(1, HullBox::new([1.0, 0.0, 0.0], [2.0, 1.0, 1.0])),
    ];
    let tree = Bvh::build(&leaves);
    assert_eq!(candidate_pairs_self(&tree), vec![(0, 1)]);
}

// ---------------------------------------------------------------------------
// Exactness against the brute-force all-pairs scan.
// ---------------------------------------------------------------------------

#[test]
fn self_pairs_match_brute_force() {
    for n in [0usize, 1, 2, 3, 5, 8, 16, 33, 64] {
        let leaves = grid_leaves(n);
        let tree = Bvh::build(&leaves);
        assert_eq!(
            candidate_pairs_self(&tree),
            brute_self(&leaves),
            "self-pair mismatch at n = {n}"
        );
    }
}

#[test]
fn cross_pairs_match_brute_force() {
    let base = grid_leaves(24);
    for offset in [
        [0.0, 0.0, 0.0],
        [0.0, 20.0, 0.0],
        [13.0, 0.0, 0.0],
        [26.0, 26.0, 26.0],
    ] {
        let other = shifted(&base, offset);
        let tree_a = Bvh::build(&base);
        let tree_b = Bvh::build(&other);
        assert_eq!(
            candidate_pairs(&tree_a, &tree_b),
            brute_cross(&base, &other),
            "cross-pair mismatch at offset {offset:?}"
        );
    }
}

#[test]
fn candidate_pairs_never_include_separated_leaves() {
    let leaves = grid_leaves(32);
    let tree = Bvh::build(&leaves);
    for (a, b) in candidate_pairs_self(&tree) {
        let left = leaves
            .iter()
            .find(|leaf| leaf.canonical_id == a)
            .expect("candidate id is a leaf");
        let right = leaves
            .iter()
            .find(|leaf| leaf.canonical_id == b)
            .expect("candidate id is a leaf");
        assert!(!box_separated(&left.hull, &right.hull));
    }
}

// ---------------------------------------------------------------------------
// Determinism, balance, and structure.
// ---------------------------------------------------------------------------

#[test]
fn build_is_deterministic() {
    let leaves = grid_leaves(40);
    assert_eq!(Bvh::build(&leaves), Bvh::build(&leaves));
}

#[test]
fn build_is_insertion_order_independent() {
    let leaves = grid_leaves(40);
    let mut reversed = leaves.clone();
    reversed.reverse();
    assert_eq!(Bvh::build(&leaves), Bvh::build(&reversed));

    // A different permutation: swap each adjacent pair.
    let mut swapped = leaves.clone();
    let mut i = 0;
    while i + 1 < swapped.len() {
        swapped.swap(i, i + 1);
        i += 2;
    }
    assert_eq!(Bvh::build(&leaves), Bvh::build(&swapped));
}

#[test]
fn tree_is_balanced_and_has_the_expected_shape() {
    for n in 1usize..=64 {
        let leaves = grid_leaves(n);
        let tree = Bvh::build(&leaves);
        assert_eq!(tree.leaf_count(), n, "leaf count at n = {n}");
        assert_eq!(tree.node_count(), 2 * n - 1, "node count at n = {n}");

        let mut ids = tree.leaf_ids();
        assert_eq!(ids.len(), n);
        ids.sort_unstable();
        assert_eq!(
            ids,
            (0..n as u64).collect::<Vec<_>>(),
            "leaf ids at n = {n}"
        );

        let height = tree.height();
        assert!(
            height > floor_log2(n),
            "height {height} below floor bound at n = {n}"
        );
        assert!(
            height <= ceil_log2(n) + 1,
            "height {height} above ceil bound at n = {n}"
        );
    }
}

// ---------------------------------------------------------------------------
// The lower-bound contract.
// ---------------------------------------------------------------------------

#[test]
fn leaf_hull_outward_encloses_its_box() {
    let leaves = grid_leaves(16);
    let tree = Bvh::build(&leaves);
    for leaf in &leaves {
        let node = leaf_node(&tree, leaf.canonical_id);
        let hull = node.hull();
        for axis in 0..3 {
            assert!(
                hull[axis][0] <= leaf.hull.lo[axis],
                "hull lower endpoint is inside the box on axis {axis}"
            );
            assert!(
                hull[axis][1] >= leaf.hull.hi[axis],
                "hull upper endpoint is inside the box on axis {axis}"
            );
        }
    }
}

#[test]
fn lb_gap_lower_endpoint_never_overestimates() {
    let leaves = grid_leaves(16);
    let tree = Bvh::build(&leaves);
    let root = tree.root().expect("non-empty tree has a root");
    assert!(!tree.node(root).is_leaf());

    // Every leaf pair's true axis gap dominates the reported lower endpoint.
    for i in 0..leaves.len() {
        for j in (i + 1)..leaves.len() {
            let node_i = leaf_node(&tree, leaves[i].canonical_id);
            let node_j = leaf_node(&tree, leaves[j].canonical_id);
            let gap = lb_gap(node_i, node_j);
            for axis in 0..3 {
                let true_gap = box_gap(&leaves[i].hull, &leaves[j].hull, axis);
                assert!(
                    gap[axis][0] <= true_gap,
                    "axis {axis} lower endpoint {} overestimates true gap {true_gap}",
                    gap[axis][0]
                );
                assert!(gap[axis][0] <= gap[axis][1], "gap interval out of order");
            }
        }
    }
}

#[test]
fn prune_is_exactly_strict_separation() {
    let leaves = grid_leaves(16);
    let tree = Bvh::build(&leaves);
    for i in 0..leaves.len() {
        for j in (i + 1)..leaves.len() {
            let node_i = leaf_node(&tree, leaves[i].canonical_id);
            let node_j = leaf_node(&tree, leaves[j].canonical_id);
            assert_eq!(
                prune(node_i, node_j),
                box_separated(&leaves[i].hull, &leaves[j].hull)
            );
            assert_eq!(separated(node_i, node_j), prune(node_i, node_j));
        }
    }
}

#[test]
fn separated_nodes_have_a_positive_axis() {
    let left = Bvh::build(&grid_leaves(8));
    let right = Bvh::build(&shifted(&grid_leaves(8), [100.0, 0.0, 0.0]));
    let (Some(root_a), Some(root_b)) = (left.root(), right.root()) else {
        panic!("fixtures are non-empty");
    };
    let gap = lb_gap(left.node(root_a), right.node(root_b));
    assert!(gap[0][0] > 0.0, "x axis must separate the distant clusters");
    assert!(prune(left.node(root_a), right.node(root_b)));
}

/// The leaf node carrying `canonical_id`.
fn leaf_node(tree: &Bvh, canonical_id: u64) -> &Node {
    let mut stack = vec![tree.root().expect("non-empty tree")];
    while let Some(index) = stack.pop() {
        let node = tree.node(index);
        match node.kind() {
            bvh::NodeKind::Leaf {
                canonical_id: found,
            } => {
                if *found == canonical_id {
                    return node;
                }
            }
            bvh::NodeKind::Internal { left, right } => {
                stack.push(*left);
                stack.push(*right);
            }
        }
    }
    panic!("leaf id {canonical_id} not found");
}
