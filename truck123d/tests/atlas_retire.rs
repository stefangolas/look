//! CT-201-HIERARCHY-CORE required suite — aggregate flux annotation and
//! whole-subtree retirement (P18, Theorem 8A).
//!
//! The harness under test is `truck123d/src/atlas/retire.rs`. The CT-000 spine
//! (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this Wave-2
//! leaf, and the packet's write_allow covers only the module and this suite, so
//! no module-registration edit is made (the CT-202 precedent). The suite
//! compiles the module directly with `#[path]`; the module is deliberately
//! std-only and depends on nothing in the crate, which keeps it buildable
//! against the CT-000 contracts and the (unlanded) CT-200 BVH without a
//! registration edit.
//!
//! The suite pins the frozen contracts: the outward-rounded bottom-up
//! aggregate flux `F(U)` matches the direct leaf sums (interval soundness),
//! the per-operation selector table matches Theorem 8A, retirement fires
//! exactly on the certified subtrees, and an `Unresolved` node descends and
//! never retires.

#[path = "../src/atlas/retire.rs"]
mod retire;

use std::collections::BTreeMap;

use retire::{
    FluxNode, HullBox, Membership, MembershipOracle, Operation, Role, interval, interval_add,
    interval_width, retire, selector,
};

/// A whole-patch leaf with a zero hull and the given flux bracket.
fn leaf(id: u64, flux: [f64; 2]) -> FluxNode {
    FluxNode::leaf(id, [0.0; 6], flux)
}

/// An internal node over `children` with a zero hull.
fn branch(id: u64, children: Vec<FluxNode>) -> FluxNode {
    FluxNode::branch(id, [0.0; 6], children)
}

/// A stub certificate provider: canonical id -> membership, default
/// `Unresolved` (no certificate).
struct StubCerts {
    table: BTreeMap<u64, Membership>,
}

impl StubCerts {
    fn new(entries: &[(u64, Membership)]) -> Self {
        StubCerts {
            table: entries.iter().copied().collect(),
        }
    }
}

impl MembershipOracle for StubCerts {
    fn membership(&self, node: &FluxNode) -> Membership {
        self.table
            .get(&node.canonical_id)
            .copied()
            .unwrap_or(Membership::Unresolved)
    }
}

/// A conservative hull-box-only oracle: it can prove `EntireOutside` from a
/// strict hull separation, but a hull that merely contains the node is never
/// sufficient to certify every descendant point, so it yields `Unresolved`.
struct HullBoxOnly {
    reference: HullBox,
}

impl MembershipOracle for HullBoxOnly {
    fn membership(&self, node: &FluxNode) -> Membership {
        if hull_disjoint(&node.hull, &self.reference) {
            Membership::EntireOutside
        } else {
            Membership::Unresolved
        }
    }
}

/// Strict axis separation of two hull boxes is a proof of disjointness.
fn hull_disjoint(a: &HullBox, b: &HullBox) -> bool {
    (0..3).any(|axis| a[axis + 3] < b[axis] || b[axis + 3] < a[axis])
}

#[test]
fn selector_tables_match_theorem_8a() {
    use Membership::{EntireInside as In, EntireOutside as Out, Unresolved};
    use Operation::{Difference, Intersection, Union};
    use Role::{Base, Other};

    // Union: A outside B -> +1, A inside -> 0.
    assert_eq!(selector(Union, Base, Out), 1);
    assert_eq!(selector(Union, Other, Out), 1);
    assert_eq!(selector(Union, Base, In), 0);
    assert_eq!(selector(Union, Other, In), 0);

    // Difference: A outside -> +1, A inside -> 0, B inside A -> -1,
    // B outside A -> 0.
    assert_eq!(selector(Difference, Base, Out), 1);
    assert_eq!(selector(Difference, Base, In), 0);
    assert_eq!(selector(Difference, Other, In), -1);
    assert_eq!(selector(Difference, Other, Out), 0);

    // Intersection: inside/inside -> +1 per operand, otherwise 0.
    assert_eq!(selector(Intersection, Base, In), 1);
    assert_eq!(selector(Intersection, Other, In), 1);
    assert_eq!(selector(Intersection, Base, Out), 0);
    assert_eq!(selector(Intersection, Other, Out), 0);

    // An unresolved node is never retirement-grade.
    assert_eq!(selector(Union, Base, Unresolved), 0);
    assert_eq!(selector(Difference, Other, Unresolved), 0);
    assert_eq!(selector(Intersection, Base, Unresolved), 0);
}

#[test]
fn flat_branch_aggregate_matches_the_direct_leaf_sum() {
    let node = branch(
        100,
        vec![
            leaf(1, interval(1.0, 2.0)),
            leaf(2, interval(3.0, 5.0)),
            leaf(3, interval(7.0, 11.0)),
        ],
    );
    let direct = interval_add(
        interval_add(
            interval_add([0.0, 0.0], interval(1.0, 2.0)),
            interval(3.0, 5.0),
        ),
        interval(7.0, 11.0),
    );
    assert_eq!(node.aggregate_flux(), direct);
    assert_eq!(node.leaf_count(), 3);
    // Deterministic rebuild.
    let rebuilt = branch(
        100,
        vec![
            leaf(1, interval(1.0, 2.0)),
            leaf(2, interval(3.0, 5.0)),
            leaf(3, interval(7.0, 11.0)),
        ],
    );
    assert_eq!(node.aggregate_flux(), rebuilt.aggregate_flux());
}

#[test]
fn aggregate_flux_is_outward_sound_for_nested_trees() {
    // Integer brackets whose exact sum is representable, so soundness is
    // checked without a tolerance: the exact sum is [14, 26].
    let node = branch(
        10,
        vec![
            branch(
                11,
                vec![leaf(1, interval(1.0, 2.0)), leaf(2, interval(3.0, 4.0))],
            ),
            leaf(3, interval(10.0, 20.0)),
        ],
    );
    let aggregate = node.aggregate_flux();
    let exact_lo = 1.0 + 3.0 + 10.0;
    let exact_hi = 2.0 + 4.0 + 20.0;

    // The bottom-up sum encloses the exact sum.
    assert!(aggregate[0] <= exact_lo);
    assert!(aggregate[1] >= exact_hi);

    // The flat direct leaf sum encloses it too (same leaves, other grouping).
    let flat = interval_add(
        interval_add(
            interval_add([0.0, 0.0], interval(1.0, 2.0)),
            interval(3.0, 4.0),
        ),
        interval(10.0, 20.0),
    );
    assert!(flat[0] <= exact_lo);
    assert!(flat[1] >= exact_hi);

    // The aggregate is at least as wide as the exact sum, and it is not
    // absurdly loose: both endpoints stay within a few ULPs of the exact sum.
    assert!(interval_width(aggregate) >= exact_hi - exact_lo);
    let scale = exact_hi.abs().max(exact_lo.abs());
    let slack = scale * f64::EPSILON * 64.0;
    assert!(aggregate[0] >= exact_lo - slack);
    assert!(aggregate[1] <= exact_hi + slack);
}

#[test]
fn certified_subtrees_retire_and_nothing_else() {
    // Pre-order: root 10 -> branch 11 (leaves 1, 2), branch 12 (leaves 3, 4).
    let tree = branch(
        10,
        vec![
            branch(
                11,
                vec![leaf(1, interval(1.0, 2.0)), leaf(2, interval(3.0, 4.0))],
            ),
            branch(
                12,
                vec![leaf(3, interval(5.0, 6.0)), leaf(4, interval(7.0, 8.0))],
            ),
        ],
    );
    // Certify node 11 EntireOutside (union) and leaf 3 EntireOutside.
    let oracle = StubCerts::new(&[
        (11, Membership::EntireOutside),
        (3, Membership::EntireOutside),
    ]);
    let report = retire(&tree, Operation::Union, Role::Base, &oracle);

    // Node 11 retires its whole subtree (children 1 and 2 are never visited);
    // leaf 3 retires; leaf 4 has no certificate and falls back.
    assert_eq!(report.retired_ids(), vec![11, 3]);
    assert_eq!(report.fallback, vec![4]);

    // Node 11 retires at sigma +1 with its own aggregate flux.
    let first = report.retired[0];
    assert_eq!(first.canonical_id, 11);
    assert_eq!(first.membership, Membership::EntireOutside);
    assert_eq!(first.sigma, 1);
    let flux_11 = interval_add(
        interval_add([0.0, 0.0], interval(1.0, 2.0)),
        interval(3.0, 4.0),
    );
    assert_eq!(first.flux, flux_11);
    assert_eq!(first.contribution, retire::interval_scale(flux_11, 1.0));

    // The report total encloses the sum of the retired contributions.
    let expected = interval_add(first.contribution, report.retired[1].contribution);
    assert!(report.contribution[0] <= expected[0] + f64::EPSILON);
    assert!(report.contribution[1] >= expected[1] - f64::EPSILON);
}

#[test]
fn unresolved_descends_and_never_retires() {
    let tree = branch(
        10,
        vec![leaf(1, interval(1.0, 2.0)), leaf(2, interval(3.0, 4.0))],
    );
    // The root has no certificate; the leaves do.
    let oracle = StubCerts::new(&[
        (1, Membership::EntireInside),
        (2, Membership::EntireOutside),
    ]);
    let report = retire(&tree, Operation::Union, Role::Base, &oracle);
    assert_eq!(report.retired_ids(), vec![1, 2]);
    assert!(!report.retired_ids().contains(&10));

    // With no certificates anywhere, nothing retires and every leaf falls back.
    let none = StubCerts::new(&[]);
    let report = retire(&tree, Operation::Union, Role::Base, &none);
    assert!(report.retired.is_empty());
    assert_eq!(report.fallback, vec![1, 2]);
    assert_eq!(report.contribution, [0.0, 0.0]);
}

#[test]
fn a_resolved_inside_union_retires_at_zero_contribution() {
    let tree = leaf(1, interval(1.0, 2.0));
    let oracle = StubCerts::new(&[(1, Membership::EntireInside)]);
    let report = retire(&tree, Operation::Union, Role::Base, &oracle);
    assert_eq!(report.retired_ids(), vec![1]);
    assert_eq!(report.retired[0].sigma, 0);
    // sigma = 0 contributes nothing: the total encloses zero.
    assert!(report.contribution[0] <= 0.0);
    assert!(report.contribution[1] >= 0.0);
}

#[test]
fn difference_selects_signed_contributions() {
    // Base A outside B -> +1: its whole flux is retained.
    let base = leaf(1, interval(2.0, 3.0));
    let oracle = StubCerts::new(&[(1, Membership::EntireOutside)]);
    let report = retire(&base, Operation::Difference, Role::Base, &oracle);
    assert_eq!(report.retired[0].sigma, 1);
    assert!(report.contribution[0] <= 2.0);
    assert!(report.contribution[1] >= 3.0);

    // Subtrahend B inside A -> -1: its whole flux is removed.
    let subtractor = leaf(2, interval(1.0, 4.0));
    let oracle = StubCerts::new(&[(2, Membership::EntireInside)]);
    let report = retire(&subtractor, Operation::Difference, Role::Other, &oracle);
    assert_eq!(report.retired[0].sigma, -1);
    assert!(report.contribution[0] <= -4.0);
    assert!(report.contribution[1] <= 0.0);

    // Subtrahend B outside A -> 0: it subtracts nothing.
    let oracle = StubCerts::new(&[(2, Membership::EntireOutside)]);
    let report = retire(&subtractor, Operation::Difference, Role::Other, &oracle);
    assert_eq!(report.retired[0].sigma, 0);
}

#[test]
fn intersection_retires_only_inside_inside() {
    let inside = leaf(1, interval(1.0, 2.0));
    let oracle = StubCerts::new(&[(1, Membership::EntireInside)]);
    let report = retire(&inside, Operation::Intersection, Role::Base, &oracle);
    assert_eq!(report.retired[0].sigma, 1);
    assert!(report.contribution[1] >= 2.0);

    let outside = leaf(2, interval(1.0, 2.0));
    let oracle = StubCerts::new(&[(2, Membership::EntireOutside)]);
    let report = retire(&outside, Operation::Intersection, Role::Base, &oracle);
    assert_eq!(report.retired[0].sigma, 0);
}

#[test]
fn hull_box_tests_alone_never_certify_membership() {
    // The other operand's hull is the unit cube.
    let oracle = HullBoxOnly {
        reference: [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
    };

    // A node hull strictly inside the reference hull is NOT a certificate:
    // the box test yields Unresolved and the node descends.
    let inside = FluxNode::leaf(1, [0.25, 0.25, 0.25, 0.75, 0.75, 0.75], interval(1.0, 2.0));
    assert_eq!(oracle.membership(&inside), Membership::Unresolved);
    let report = retire(&inside, Operation::Union, Role::Base, &oracle);
    assert!(report.retired.is_empty());
    assert_eq!(report.fallback, vec![1]);

    // A strictly disjoint hull IS a proof of EntireOutside.
    let disjoint = FluxNode::leaf(2, [2.0, 2.0, 2.0, 3.0, 3.0, 3.0], interval(1.0, 2.0));
    assert_eq!(oracle.membership(&disjoint), Membership::EntireOutside);
    let report = retire(&disjoint, Operation::Union, Role::Base, &oracle);
    assert_eq!(report.retired_ids(), vec![2]);
    assert_eq!(report.retired[0].membership, Membership::EntireOutside);
}
