//! CT-201-HIERARCHY-CORE — aggregate flux annotation and whole-subtree
//! retirement (P18, Theorem 8A).
//!
//! Build-spec Wave 2. The hierarchy-first clear-region fast path: a BVH node
//! carries the outward-rounded sum of its descendant leaf flux brackets
//! `F(U)`, and a certified whole-node membership result retires the entire
//! subtree at `sigma * F(U)` — no descendant patch classification, contact,
//! or fallback work (spec §6A, Theorem 8A). Pure interval bookkeeping over the
//! CT-200 BVH and the CT-000 contracts; dispatch integration is CT-210.
//!
//! The module is deliberately std-only. It names neither the CT-000 spine
//! (`atlas::contract`) nor the CT-200 BVH, so the required suite compiles this
//! leaf directly with `#[path]` (the CT-202 precedent) and the dispatch
//! integrator can map a real BVH node onto [`FluxNode`] unchanged. The caller
//! supplies the tree and the membership certificate provider; this module owns
//! the aggregate-flux arithmetic, the selector table, and the retirement rule.
//!
//! Frozen contracts (packet CT-201-HIERARCHY-CORE):
//!
//! 1. **Aggregate flux `F(U)`** is the bottom-up outward-rounded interval sum
//!    of the leaf whole-patch flux brackets. Leaf brackets are INPUTS — this
//!    module never recomputes a leaf flux.
//! 2. **Node membership** is [`Membership::EntireInside`] /
//!    [`Membership::EntireOutside`] / [`Membership::Unresolved`]. A
//!    retirement-grade result requires a certificate covering every
//!    descendant point; hull-level box tests alone yield `Unresolved` (a box
//!    test may be necessary but is never sufficient). The certificate
//!    provider is injected ([`MembershipOracle`]).
//! 3. **Retirement rule**: a resolved node retires its whole subtree with a
//!    contribution enclosed by `sigma * F(U)`, `sigma` from [`selector`];
//!    `Unresolved` descends.
//! 4. **Never hides contact**: an `Unresolved` node always reaches the
//!    co-support/contact machinery ([`RetirementReport::fallback`]); the fast
//!    path is additive and the fallback path is unchanged.
//!
//! No `dyn` dispatch appears in the traversal: the tree kinds are
//! data-carrying enum variants, matched exhaustively. Determinism outranks
//! extensibility.

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers (mirroring the CT-000 contract helpers).
//
// Every interval is `[lo, hi]` with `lo <= hi`. The arithmetic helpers round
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
pub fn interval(lo: f64, hi: f64) -> [f64; 2] {
    debug_assert!(lo <= hi, "interval endpoints out of order");
    [lo, hi]
}

/// The outward-rounded sum of two intervals.
pub fn interval_add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
}

/// The outward-rounded scaling of an interval by `s` (sign-aware).
pub fn interval_scale(a: [f64; 2], s: f64) -> [f64; 2] {
    let (lo, hi) = if s >= 0.0 {
        (a[0] * s, a[1] * s)
    } else {
        (a[1] * s, a[0] * s)
    };
    [next_down(lo), next_up(hi)]
}

/// The width `hi - lo` of an interval.
pub fn interval_width(a: [f64; 2]) -> f64 {
    a[1] - a[0]
}

// ---------------------------------------------------------------------------
// Contract 2 — node membership.
// ---------------------------------------------------------------------------

/// A node's certified membership relative to the operation's other operand(s).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Membership {
    /// Every descendant point is inside the other operand(s).
    EntireInside,
    /// Every descendant point is outside the other operand(s).
    EntireOutside,
    /// No certificate covering every descendant point exists.
    Unresolved,
}

impl Membership {
    /// Whether this membership is retirement-grade.
    pub fn is_resolved(self) -> bool {
        !matches!(self, Membership::Unresolved)
    }
}

// ---------------------------------------------------------------------------
// Contract 3 — the selector multiplier.
// ---------------------------------------------------------------------------

/// The flat Boolean operation whose clear-region selector is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operation {
    /// Union `A ∪ B`.
    Union,
    /// Difference `A \ B`.
    Difference,
    /// Intersection `A ∩ B`.
    Intersection,
}

/// The operand role of the tree being retired.
///
/// Union and intersection are symmetric, so the role is ignored there; a
/// difference scores its base `A` and each subtrahend `B` differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// The base operand `A` of a difference (either operand otherwise).
    Base,
    /// A subtrahend operand `B` of a difference.
    Other,
}

/// The Theorem 8A selector multiplier `sigma ∈ {-1, 0, +1}`.
///
/// Frozen per-operation table:
///
/// * union: `A` outside `B` ⇒ `+1`, `A` inside ⇒ `0`;
/// * difference: `A` outside ⇒ `+1`, `A` inside ⇒ `0`, `B` inside `A` ⇒ `-1`,
///   `B` outside ⇒ `0`;
/// * intersection: inside/inside ⇒ `+1` per operand, otherwise `0`.
///
/// `Unresolved` is not retirement-grade and always yields `0`; callers must
/// check [`Membership::is_resolved`] before retiring.
pub fn selector(op: Operation, role: Role, membership: Membership) -> i32 {
    match membership {
        Membership::Unresolved => 0,
        Membership::EntireOutside => match op {
            Operation::Union => 1,
            Operation::Difference => match role {
                Role::Base => 1,
                Role::Other => 0,
            },
            Operation::Intersection => 0,
        },
        Membership::EntireInside => match op {
            Operation::Union => 0,
            Operation::Difference => match role {
                Role::Base => 0,
                Role::Other => -1,
            },
            Operation::Intersection => 1,
        },
    }
}

// ---------------------------------------------------------------------------
// The BVH-shaped flux tree.
// ---------------------------------------------------------------------------

/// An axis-aligned hull box `[lo0, lo1, lo2, hi0, hi1, hi2]`.
pub type HullBox = [f64; 6];

/// A BVH-shaped flux node: a leaf whole-patch or an internal aggregate.
#[derive(Debug, Clone, PartialEq)]
pub struct FluxNode {
    /// Deterministic identity (matches the CT-200 node's canonical id).
    pub canonical_id: u64,
    /// The node's control-hull box; the certificate provider may consult it.
    pub hull: HullBox,
    /// The node's payload.
    pub kind: FluxKind,
}

/// The payload of a [`FluxNode`].
#[derive(Debug, Clone, PartialEq)]
pub enum FluxKind {
    /// A whole patch with its caller-supplied flux bracket.
    Leaf {
        /// The whole-patch flux bracket `[lo, hi]` (an INPUT).
        flux: [f64; 2],
    },
    /// An internal node with its children in construction order.
    Branch {
        /// The child nodes, in construction order.
        children: Vec<FluxNode>,
    },
}

impl FluxNode {
    /// Builds a whole-patch leaf carrying the caller's flux bracket.
    pub fn leaf(canonical_id: u64, hull: HullBox, flux: [f64; 2]) -> Self {
        debug_assert!(flux[0] <= flux[1], "leaf flux bracket out of order");
        FluxNode {
            canonical_id,
            hull,
            kind: FluxKind::Leaf { flux },
        }
    }

    /// Builds an internal node over `children` in construction order.
    pub fn branch(canonical_id: u64, hull: HullBox, children: Vec<FluxNode>) -> Self {
        FluxNode {
            canonical_id,
            hull,
            kind: FluxKind::Branch { children },
        }
    }

    /// The whole-subtree flux bracket `F(U)`: the bottom-up outward-rounded
    /// interval sum of the descendant leaf brackets. A leaf's bracket is
    /// returned unchanged (leaves are INPUTS).
    pub fn aggregate_flux(&self) -> [f64; 2] {
        match &self.kind {
            FluxKind::Leaf { flux } => *flux,
            FluxKind::Branch { children } => children.iter().fold([0.0, 0.0], |acc, child| {
                interval_add(acc, child.aggregate_flux())
            }),
        }
    }

    /// The number of leaves in this subtree.
    pub fn leaf_count(&self) -> usize {
        match &self.kind {
            FluxKind::Leaf { .. } => 1,
            FluxKind::Branch { children } => children.iter().map(FluxNode::leaf_count).sum(),
        }
    }
}

// ---------------------------------------------------------------------------
// The injected certificate provider.
// ---------------------------------------------------------------------------

/// The injected whole-node membership certificate provider.
///
/// An implementation certifies every descendant point of `node` as inside or
/// outside the operation's other operand(s), or returns `Unresolved`. A
/// hull-level box test alone must yield `Unresolved` (frozen contract 2); the
/// module never weakens that rule.
pub trait MembershipOracle {
    /// The certified membership of `node`'s whole subtree.
    fn membership(&self, node: &FluxNode) -> Membership;
}

// ---------------------------------------------------------------------------
// The retirement traversal.
// ---------------------------------------------------------------------------

/// One retired subtree: the maximal resolved node and its contribution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetiredSubtree {
    /// The retired node's canonical id.
    pub canonical_id: u64,
    /// The certificate that justified retirement.
    pub membership: Membership,
    /// The selector multiplier applied.
    pub sigma: i32,
    /// The subtree's aggregate flux `F(U)`.
    pub flux: [f64; 2],
    /// The enclosed contribution `sigma * F(U)` (interval scale, outward).
    pub contribution: [f64; 2],
}

/// The retirement of one operand tree.
#[derive(Debug, Clone, PartialEq)]
pub struct RetirementReport {
    /// The maximal resolved subtrees, in deterministic pre-order.
    pub retired: Vec<RetiredSubtree>,
    /// The canonical ids of unresolved leaves that must reach the fallback
    /// (co-support/contact) machinery, in deterministic pre-order.
    pub fallback: Vec<u64>,
    /// The outward interval sum of the retired contributions.
    pub contribution: [f64; 2],
}

impl RetirementReport {
    /// The canonical ids of the retired subtrees, in pre-order.
    pub fn retired_ids(&self) -> Vec<u64> {
        self.retired
            .iter()
            .map(|entry| entry.canonical_id)
            .collect()
    }
}

/// Retires one operand tree for a flat Boolean operation.
///
/// A resolved node retires its whole subtree at `sigma * F(U)`; an
/// `Unresolved` node descends, and an unresolved leaf is recorded in
/// [`RetirementReport::fallback`]. The traversal is deterministic pre-order,
/// and no descendant of a retired subtree is visited.
pub fn retire<O: MembershipOracle>(
    root: &FluxNode,
    op: Operation,
    role: Role,
    oracle: &O,
) -> RetirementReport {
    let mut report = RetirementReport {
        retired: Vec::new(),
        fallback: Vec::new(),
        contribution: [0.0, 0.0],
    };
    visit(root, op, role, oracle, &mut report);
    report
}

fn visit<O: MembershipOracle>(
    node: &FluxNode,
    op: Operation,
    role: Role,
    oracle: &O,
    report: &mut RetirementReport,
) {
    let membership = oracle.membership(node);
    if !membership.is_resolved() {
        match &node.kind {
            FluxKind::Leaf { .. } => report.fallback.push(node.canonical_id),
            FluxKind::Branch { children } => {
                for child in children {
                    visit(child, op, role, oracle, report);
                }
            }
        }
        return;
    }
    let sigma = selector(op, role, membership);
    let flux = node.aggregate_flux();
    let contribution = interval_scale(flux, f64::from(sigma));
    report.contribution = interval_add(report.contribution, contribution);
    report.retired.push(RetiredSubtree {
        canonical_id: node.canonical_id,
        membership,
        sigma,
        flux,
        contribution,
    });
}
