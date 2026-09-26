//! CT-200-BVH-CORE — the certified bounding-hull BVH and the node-pair
//! lower-bound contract (P5 core).
//!
//! Build-spec Wave 2 (`docs/CONTACT_ATLAS_SPEC.md` §6, Theorem 8). This module
//! owns the spatial index that makes the pair search sub-quadratic in the
//! common case: a deterministic binary tree over the caller's per-patch
//! control-hull boxes, plus the certified gap lower bound CT-210 dispatches
//! on. It is pure geometry/bookkeeping over intervals and boxes — no kernel
//! coupling; the integration into dispatch is CT-210.
//!
//! The CT-000 spine (`truck123d/src/atlas/mod.rs`) is frozen and does not
//! declare this Wave-2 leaf, and the packet's `write_allow` covers only this
//! module and its suite, so no module-registration edit is made (the CT-201 /
//! CT-202 precedent). This module is therefore deliberately std-only: it names
//! nothing else in the crate, so its suite compiles it directly with
//! `#[path]` and a later integration packet can register it unchanged.
//!
//! Frozen contracts (packet CT-200-BVH-CORE):
//!
//! 1. **Hull representation**: a node's hull is one outward-rounded interval
//!    box per axis, built from the leaf control-hull boxes by outward hull
//!    composition. Leaf input is the caller's per-patch control-hull box
//!    ([`LeafHull`]); this module never recomputes a control hull.
//! 2. **Build**: `O(N log N)`, deterministic — split at the median of the
//!    widest axis, tie-break by canonical leaf id. No randomness, no
//!    insertion-order dependence.
//! 3. **Lower-bound contract (P5)**: for two nodes, [`lb_gap`] is a certified
//!    lower bound on the axis gap of `dist(p, q)` for every leaf pair
//!    `p ∈ U, q ∈ W` — one-sided error toward refusal (overestimating the gap
//!    is forbidden; the proof is the convex-hull property plus outward
//!    rounding). Pairs prune only when the gap is strictly positive on some
//!    axis ([`prune`]); that is the predicate CT-210 dispatches on.
//! 4. **Transversality is NOT this type's job**: the bound is metric
//!    separation only; angular/rank margins are CT-400's. The spec's warning
//!    holds — a box gap is never reused as an angle bound.
//!
//! No `dyn` dispatch appears in the traversal: nodes are a data-carrying
//! enum matched exhaustively, and every tie is broken by canonical id, so
//! determinism outranks extensibility.

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers (mirroring the CT-000 contract helpers).
//
// Every interval is `[lo, hi]` with `lo <= hi`. The constructors round
// outward so the result encloses the exact value. No fast-math anywhere.
// ---------------------------------------------------------------------------

/// The next representable `f64` above `x` (`x` itself for `+inf` / NaN).
fn next_up(x: f64) -> f64 {
    x.next_up()
}

/// The next representable `f64` below `x` (`x` itself for `-inf` / NaN).
fn next_down(x: f64) -> f64 {
    x.next_down()
}

/// Builds the interval `[lo, hi]`. Asserts `lo <= hi` in debug builds.
fn interval(lo: f64, hi: f64) -> [f64; 2] {
    debug_assert!(lo <= hi, "interval endpoints out of order");
    [lo, hi]
}

/// The outward-rounded hull of two intervals.
fn interval_hull(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0].min(b[0]).next_down(), a[1].max(b[1]).next_up()]
}

/// A one-dimensional outward-rounded interval `[lo, hi]`, `lo <= hi`.
pub type Interval = [f64; 2];

/// A node's hull: one outward-rounded interval box per axis.
pub type IntervalBox = [Interval; 3];

// ---------------------------------------------------------------------------
// Leaf input — the caller's per-patch control-hull boxes.
// ---------------------------------------------------------------------------

/// An axis-aligned control-hull box: the conservative world-space enclosure
/// of one patch's control hull, supplied by the caller.
///
/// The box is a plain value. This module never refines or recomputes it; it
/// only rounds it outward into the tree's [`IntervalBox`] hulls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullBox {
    /// The lower corner.
    pub lo: [f64; 3],
    /// The upper corner.
    pub hi: [f64; 3],
}

impl HullBox {
    /// Builds a hull box, asserting `lo <= hi` per axis in debug builds.
    pub fn new(lo: [f64; 3], hi: [f64; 3]) -> Self {
        debug_assert!(
            lo.iter().zip(hi.iter()).all(|(low, high)| low <= high),
            "hull box corners out of order"
        );
        HullBox { lo, hi }
    }

    /// The box's exact midpoint on `axis`.
    pub fn center(&self, axis: usize) -> f64 {
        self.lo[axis] + (self.hi[axis] - self.lo[axis]) * 0.5
    }

    /// The box's outward-rounded interval enclosure per axis.
    pub fn to_intervals(self) -> IntervalBox {
        [
            interval(next_down(self.lo[0]), next_up(self.hi[0])),
            interval(next_down(self.lo[1]), next_up(self.hi[1])),
            interval(next_down(self.lo[2]), next_up(self.hi[2])),
        ]
    }
}

/// One leaf of the tree: the caller's control-hull box plus its canonical id.
///
/// The canonical id is the deterministic identity used for the median
/// tie-break and for the pair output. Callers should supply unique ids; the
/// build is independent of the input order regardless.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeafHull {
    /// The deterministic identity of the patch.
    pub canonical_id: u64,
    /// The caller's control-hull box for the patch.
    pub hull: HullBox,
}

impl LeafHull {
    /// Pairs a canonical id with its control-hull box.
    pub fn new(canonical_id: u64, hull: HullBox) -> Self {
        LeafHull { canonical_id, hull }
    }
}

// ---------------------------------------------------------------------------
// The tree.
// ---------------------------------------------------------------------------

/// The payload of one BVH node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// A leaf patch, addressed by its canonical id.
    Leaf {
        /// The deterministic identity of the patch.
        canonical_id: u64,
    },
    /// An internal node with two children, addressed by node index.
    Internal {
        /// The left child's node index.
        left: usize,
        /// The right child's node index.
        right: usize,
    },
}

/// One BVH node: its outward-rounded hull and its kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    /// The node's hull: one outward-rounded interval box per axis.
    hull: IntervalBox,
    /// The node's payload.
    kind: NodeKind,
}

impl Node {
    /// The node's outward-rounded interval hull.
    pub fn hull(&self) -> &IntervalBox {
        &self.hull
    }

    /// The node's payload.
    pub fn kind(&self) -> &NodeKind {
        &self.kind
    }

    /// Whether this node is a leaf.
    pub fn is_leaf(&self) -> bool {
        matches!(self.kind, NodeKind::Leaf { .. })
    }

    /// The leaf's canonical id, if this node is a leaf.
    pub fn canonical_id(&self) -> Option<u64> {
        match self.kind {
            NodeKind::Leaf { canonical_id } => Some(canonical_id),
            NodeKind::Internal { .. } => None,
        }
    }
}

/// A deterministic bounding-volume hierarchy over patch control hulls.
///
/// Built once from the caller's [`LeafHull`] list. The nodes live in a flat
/// vector; the root index is exposed so CT-210 can drive the pair search.
#[derive(Debug, Clone, PartialEq)]
pub struct Bvh {
    nodes: Vec<Node>,
    root: Option<usize>,
    leaf_count: usize,
}

impl Bvh {
    /// Builds the tree from the caller's control-hull boxes.
    ///
    /// The build is `O(N log N)` and deterministic: the input is first put in
    /// canonical leaf-id order, each node splits at the median of its widest
    /// axis (ties to the lowest axis index), and equal split coordinates are
    /// tie-broken by canonical leaf id. The resulting tree is independent of
    /// the input order.
    pub fn build(leaves: &[LeafHull]) -> Self {
        let mut order: Vec<usize> = (0..leaves.len()).collect();
        order.sort_by(|&a, &b| {
            leaves[a]
                .canonical_id
                .cmp(&leaves[b].canonical_id)
                .then_with(|| a.cmp(&b))
        });

        let mut nodes: Vec<Node> = Vec::with_capacity(leaves.len().saturating_mul(2));
        let root = if order.is_empty() {
            None
        } else {
            Some(build_range(leaves, &mut order, &mut nodes))
        };

        Bvh {
            nodes,
            root,
            leaf_count: leaves.len(),
        }
    }

    /// The root node index, or `None` for an empty tree.
    pub fn root(&self) -> Option<usize> {
        self.root
    }

    /// The node at `index`.
    ///
    /// # Panics
    ///
    /// Panics when `index` is out of range.
    pub fn node(&self, index: usize) -> &Node {
        &self.nodes[index]
    }

    /// The total node count (`2 * leaves - 1` for a non-empty tree).
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// The leaf count.
    pub fn leaf_count(&self) -> usize {
        self.leaf_count
    }

    /// Whether the tree has no leaves.
    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    /// The tree height in nodes: `0` for empty, `1` for a single leaf.
    pub fn height(&self) -> usize {
        match self.root {
            None => 0,
            Some(root) => height_at(&self.nodes, root),
        }
    }

    /// The canonical leaf ids in in-order traversal order.
    pub fn leaf_ids(&self) -> Vec<u64> {
        let mut out = Vec::with_capacity(self.leaf_count);
        if let Some(root) = self.root {
            collect_leaves(&self.nodes, root, &mut out);
        }
        out
    }

    /// The canonical leaf ids whose hull is not strictly separated from the
    /// query interval box `region` on any axis, in ascending id order.
    ///
    /// This is the containment test the projected-hull line query descends:
    /// when the query region is the outward-rounded projection of a ray origin
    /// onto the plane orthogonal to the ray direction, a leaf absent from the
    /// result is strictly separated from that origin on some axis, so every
    /// control hull it encloses misses the whole line through the origin along
    /// the dropped axis (Theorem 5). The test is one-sided toward "may hit":
    /// only a certified positive gap removes a leaf.
    pub fn region_candidates(&self, region: IntervalBox) -> Vec<u64> {
        let Some(root) = self.root else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            if separated_from_region(node, &region) {
                continue;
            }
            match node.kind {
                NodeKind::Leaf { canonical_id } => out.push(canonical_id),
                NodeKind::Internal { left, right } => {
                    stack.push(left);
                    stack.push(right);
                }
            }
        }
        out.sort_unstable();
        out
    }
}

/// Recursively builds the subtree over `order` and returns its node index.
fn build_range(leaves: &[LeafHull], order: &mut [usize], nodes: &mut Vec<Node>) -> usize {
    if order.len() == 1 {
        let leaf = &leaves[order[0]];
        nodes.push(Node {
            hull: leaf.hull.to_intervals(),
            kind: NodeKind::Leaf {
                canonical_id: leaf.canonical_id,
            },
        });
        return nodes.len() - 1;
    }

    let (lo, hi) = axis_bounds(leaves, order);
    let axis = widest_axis(&lo, &hi);
    order.sort_by(|&a, &b| {
        leaves[a]
            .hull
            .center(axis)
            .total_cmp(&leaves[b].hull.center(axis))
            .then_with(|| leaves[a].canonical_id.cmp(&leaves[b].canonical_id))
    });

    let mid = order.len() / 2;
    let (left_order, right_order) = order.split_at_mut(mid);
    let left = build_range(leaves, left_order, nodes);
    let right = build_range(leaves, right_order, nodes);

    // The internal hull is the outward hull composition of the two children.
    let hull = compose(&nodes[left].hull, &nodes[right].hull);
    nodes.push(Node {
        hull,
        kind: NodeKind::Internal { left, right },
    });
    nodes.len() - 1
}

/// The exact per-axis bounds of the leaf boxes addressed by `order`.
fn axis_bounds(leaves: &[LeafHull], order: &[usize]) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &index in order {
        let box_lo = leaves[index].hull.lo;
        let box_hi = leaves[index].hull.hi;
        for axis in 0..3 {
            lo[axis] = lo[axis].min(box_lo[axis]);
            hi[axis] = hi[axis].max(box_hi[axis]);
        }
    }
    (lo, hi)
}

/// The index of the widest axis (ties resolve to the lowest index).
fn widest_axis(lo: &[f64; 3], hi: &[f64; 3]) -> usize {
    let mut axis = 0usize;
    let mut best = f64::NEG_INFINITY;
    for index in 0..3 {
        let width = hi[index] - lo[index];
        if width > best {
            best = width;
            axis = index;
        }
    }
    axis
}

/// The outward hull composition of two interval boxes.
fn compose(a: &IntervalBox, b: &IntervalBox) -> IntervalBox {
    [
        interval_hull(a[0], b[0]),
        interval_hull(a[1], b[1]),
        interval_hull(a[2], b[2]),
    ]
}

/// The height in nodes of the subtree rooted at `index`.
fn height_at(nodes: &[Node], index: usize) -> usize {
    match nodes[index].kind {
        NodeKind::Leaf { .. } => 1,
        NodeKind::Internal { left, right } => {
            1 + height_at(nodes, left).max(height_at(nodes, right))
        }
    }
}

/// Collects the canonical leaf ids of the subtree at `index` in in-order.
fn collect_leaves(nodes: &[Node], index: usize, out: &mut Vec<u64>) {
    match nodes[index].kind {
        NodeKind::Leaf { canonical_id } => out.push(canonical_id),
        NodeKind::Internal { left, right } => {
            collect_leaves(nodes, left, out);
            collect_leaves(nodes, right, out);
        }
    }
}

// ---------------------------------------------------------------------------
// The certified lower-bound contract (P5, spec §6 / Theorem 8).
// ---------------------------------------------------------------------------

/// The one-dimensional outward-rounded gap interval between two intervals.
///
/// When the intervals are disjoint the exact gap `g >= 0` is enclosed by
/// `[g.next_down(), g.next_up()]`; when they overlap or touch the exact gap
/// is `0` and the enclosure is `[0, 0]`. The lower endpoint is the certified
/// lower bound: it never overestimates the gap.
fn axis_gap(a: Interval, b: Interval) -> Interval {
    if a[1] < b[0] {
        let gap = b[0] - a[1];
        interval(next_down(gap), next_up(gap))
    } else if b[1] < a[0] {
        let gap = a[0] - b[1];
        interval(next_down(gap), next_up(gap))
    } else {
        interval(0.0, 0.0)
    }
}

/// The certified per-axis gap lower bound between two nodes.
///
/// Component `k` encloses the gap between the two node hulls on axis `k`, and
/// its lower endpoint is a certified lower bound on `|p_k - q_k|` for every
/// leaf pair `p ∈ U, q ∈ W`. Because a node hull is an outward enclosure of
/// its descendant leaf boxes, the node-hull gap never exceeds the true leaf
/// gap; the one-sided error is toward refusal.
pub fn lb_gap(u: &Node, w: &Node) -> IntervalBox {
    [
        axis_gap(u.hull[0], w.hull[0]),
        axis_gap(u.hull[1], w.hull[1]),
        axis_gap(u.hull[2], w.hull[2]),
    ]
}

/// Whether two nodes are strictly separated on some axis.
///
/// Strict separation on any axis certifies `dist(p, q) > 0` for every leaf
/// pair, which is exactly the prune condition. An overlapping or merely
/// touching pair is conservatively reported as not separated.
pub fn separated(u: &Node, w: &Node) -> bool {
    (0..3).any(|axis| axis_gap(u.hull[axis], w.hull[axis])[0] > 0.0)
}

/// Whether a node is strictly separated from an interval query region on some
/// axis. Used by [`Bvh::region_candidates`]: separation certifies that the
/// region cannot meet the node hull (and therefore no enclosed leaf hull).
fn separated_from_region(node: &Node, region: &IntervalBox) -> bool {
    (0..3).any(|axis| axis_gap(node.hull[axis], region[axis])[0] > 0.0)
}

/// The prune predicate CT-210 dispatches on: `lb_gap > 0` on some axis.
///
/// Pruning is sound because a positive axis gap certifies strict separation
/// of every contained leaf pair (spec §6, Theorem 8).
pub fn prune(u: &Node, w: &Node) -> bool {
    separated(u, w)
}

// ---------------------------------------------------------------------------
// Pair search.
// ---------------------------------------------------------------------------

/// Enumerates the candidate leaf pairs between two trees.
///
/// A pair `(a, b)` is emitted iff the two leaves are not strictly separated,
/// i.e. iff [`prune`] is false on every node pair on the descent path. When a
/// node pair is separated every contained leaf pair is separated too, so the
/// output is exactly the set of non-separated leaf pairs — no false prunes
/// and no missed pairs. The result is sorted and deduplicated.
pub fn candidate_pairs(a: &Bvh, b: &Bvh) -> Vec<(u64, u64)> {
    let (Some(root_a), Some(root_b)) = (a.root, b.root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = vec![(root_a, root_b)];
    while let Some((index_a, index_b)) = stack.pop() {
        let node_a = a.node(index_a);
        let node_b = b.node(index_b);
        if prune(node_a, node_b) {
            continue;
        }
        match (node_a.kind, node_b.kind) {
            (
                NodeKind::Leaf {
                    canonical_id: leaf_a,
                },
                NodeKind::Leaf {
                    canonical_id: leaf_b,
                },
            ) => out.push((leaf_a, leaf_b)),
            (NodeKind::Internal { left, right }, _) => {
                stack.push((left, index_b));
                stack.push((right, index_b));
            }
            (_, NodeKind::Internal { left, right }) => {
                stack.push((index_a, left));
                stack.push((index_a, right));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Enumerates the candidate leaf pairs within one tree.
///
/// Each unordered pair of distinct leaves is emitted once, as
/// `(min_id, max_id)`, iff the leaves are not strictly separated. The result
/// is sorted and deduplicated.
pub fn candidate_pairs_self(a: &Bvh) -> Vec<(u64, u64)> {
    let Some(root) = a.root else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = vec![(root, root)];
    while let Some((index_a, index_b)) = stack.pop() {
        if index_a == index_b {
            match a.node(index_a).kind {
                NodeKind::Leaf { .. } => {}
                NodeKind::Internal { left, right } => {
                    stack.push((left, left));
                    stack.push((left, right));
                    stack.push((right, right));
                }
            }
            continue;
        }
        let node_a = a.node(index_a);
        let node_b = a.node(index_b);
        if prune(node_a, node_b) {
            continue;
        }
        match (node_a.kind, node_b.kind) {
            (
                NodeKind::Leaf {
                    canonical_id: leaf_a,
                },
                NodeKind::Leaf {
                    canonical_id: leaf_b,
                },
            ) => {
                let pair = if leaf_a <= leaf_b {
                    (leaf_a, leaf_b)
                } else {
                    (leaf_b, leaf_a)
                };
                out.push(pair);
            }
            (NodeKind::Internal { left, right }, _) => {
                stack.push((left, index_b));
                stack.push((right, index_b));
            }
            (_, NodeKind::Internal { left, right }) => {
                stack.push((index_a, left));
                stack.push((index_a, right));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}
