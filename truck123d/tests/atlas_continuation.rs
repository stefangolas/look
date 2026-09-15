//! CT-402B-CONTINUATION-CLOSURE required suite — T2 adjacency and T3 closure.
//!
//! The harness under test is `truck123d/src/atlas/continuation.rs`. The CT-000
//! spine (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this
//! Wave-4 leaf, and the packet's `write_allow` covers only the module and this
//! suite, so no module-registration edit is made (that would be a writeset
//! violation). The suite compiles `contract.rs`, `chart_inclusion.rs`, and
//! `continuation.rs` directly with `#[path]` and re-exports them under an
//! `atlas` module so the module's `crate::atlas::chart_inclusion` paths resolve
//! exactly as they will once a later integration packet registers it — the
//! landed `atlas_cosupport.rs` / `atlas_chart_inclusion.rs` pattern.
//!
//! The suite pins the packet's obligations: (a) a single straight-line contact
//! yields ONE component whose boxes chain end-to-end, with the adjacency pairs
//! verified; (b) two disjoint contact curves yield two components with zero
//! adjacency edges between them; (c) a figure-eight crossing refuses the
//! crossing box as `AmbiguousAdjacency` (the CT-406 handoff); and (d)
//! determinism: bit-identical component sets on repeated runs. A fifth case
//! pins the certified-single-point rule of pre-made judgement 2, and a sixth
//! pins the honest negative of pre-made judgement 1 (a shared face Krawczyk
//! refuses is not adjacent).

#[path = "../src/atlas/contract.rs"]
pub mod contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;

#[path = "../src/atlas/continuation.rs"]
pub mod continuation;

mod atlas {
    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the `contract.rs` symbols this suite pulls in.
    pub mod refusal {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
        }
    }
    pub use crate::{chart_inclusion, continuation, contract};
}

use atlas::chart_inclusion::{ContactBox, ContactJacobian, ContactSystem, Interval};
use atlas::continuation::{AdjacencyOutcome, SyntheticChartBox, adjacency, continuation_closure};
use atlas::contract::{interval_add, interval_scale};

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers for the analytic fixtures.
//
// `chart_inclusion`'s own multiplication helpers are private to the module; the
// fixtures re-derive the same outward-rounded product so the ground truth is
// independent of the harness.
// ---------------------------------------------------------------------------

/// The degenerate interval `[x, x]`.
fn iv(x: f64) -> [f64; 2] {
    [x, x]
}

/// The outward-rounded interval product `a * b`.
fn mul(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [lo.next_down(), hi.next_up()]
}

/// The outward-rounded square `a * a`.
fn sq(a: [f64; 2]) -> [f64; 2] {
    mul(a, a)
}

/// The exact dot product of a vector with a point.
fn dot(point: [f64; 3], normal: [f64; 3]) -> f64 {
    point[0] * normal[0] + point[1] * normal[1] + point[2] * normal[2]
}

// ---------------------------------------------------------------------------
// Fixture systems.
// ---------------------------------------------------------------------------

/// `F1 = n1 . p - d1`, `F2 = n2 . p - d2`: two planes. Their intersection is a
/// straight line, the cleanest straight-line contact.
struct PlanePlane {
    n1: [f64; 3],
    d1: f64,
    n2: [f64; 3],
    d2: f64,
}

impl ContactSystem for PlanePlane {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [dot(point, self.n1) - self.d1, dot(point, self.n2) - self.d2]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        let mut first = iv(-self.d1);
        let mut second = iv(-self.d2);
        for axis in 0..3 {
            first = interval_add(first, interval_scale(domain[axis], self.n1[axis]));
            second = interval_add(second, interval_scale(domain[axis], self.n2[axis]));
        }
        [first, second]
    }

    fn jacobian(&self, _domain: &ContactBox) -> ContactJacobian {
        [
            [iv(self.n1[0]), iv(self.n1[1]), iv(self.n1[2])],
            [iv(self.n2[0]), iv(self.n2[1]), iv(self.n2[2])],
        ]
    }
}

/// `F1 = x^2 + y^2 - 1` (a cylinder around `z`), `F2 = y` (a plane). The zero
/// set is the pair of parallel lines `x = +1, y = 0` and `x = -1, y = 0`: two
/// disjoint contact curves.
struct CylinderPlane;

impl ContactSystem for CylinderPlane {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [point[0] * point[0] + point[1] * point[1] - 1.0, point[1]]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        [
            interval_add(interval_add(iv(-1.0), sq(domain[0])), sq(domain[1])),
            domain[1],
        ]
    }

    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
        [
            [
                interval_scale(domain[0], 2.0),
                interval_scale(domain[1], 2.0),
                iv(0.0),
            ],
            [iv(0.0), iv(1.0), iv(0.0)],
        ]
    }
}

/// `F1 = z` (the plane `z = 0`), `F2 = x y`. The zero set is the union of the
/// two coordinate lines through the origin, crossing at the singular point
/// `(0, 0, 0)`: a figure-eight crossing.
struct Cross;

impl ContactSystem for Cross {
    fn residual(&self, point: [f64; 3]) -> [f64; 2] {
        [point[2], point[0] * point[1]]
    }

    fn residual_interval(&self, domain: &ContactBox) -> [Interval; 2] {
        [domain[2], mul(domain[0], domain[1])]
    }

    fn jacobian(&self, domain: &ContactBox) -> ContactJacobian {
        // dF2/dx = y, dF2/dy = x.
        [[iv(0.0), iv(0.0), iv(1.0)], [domain[1], domain[0], iv(0.0)]]
    }
}

// ---------------------------------------------------------------------------
// (a) A single straight-line contact yields ONE component chaining end-to-end.
// ---------------------------------------------------------------------------

#[test]
fn continuation_of_a_straight_line_is_one_component() {
    // Planes `x = 0` and `y = 0` meet in the `z` axis. Three boxes tile
    // `z in [0, 1.5]` and share the faces `z = 0.5` and `z = 1.0`.
    let system = PlanePlane {
        n1: [1.0, 0.0, 0.0],
        d1: 0.0,
        n2: [0.0, 1.0, 0.0],
        d2: 0.0,
    };
    let h = 1.0e-2;
    let boxes = vec![
        SyntheticChartBox::certify(&system, 0, [0.0, 0.0, 0.25], [[-h, h], [-h, h], [0.0, 0.5]]),
        SyntheticChartBox::certify(&system, 1, [0.0, 0.0, 0.75], [[-h, h], [-h, h], [0.5, 1.0]]),
        SyntheticChartBox::certify(&system, 2, [0.0, 0.0, 1.25], [[-h, h], [-h, h], [1.0, 1.5]]),
    ];
    for b in &boxes {
        assert!(b.is_certified(), "box {} must certify", b.id);
    }

    let closure = continuation_closure(&system, &boxes).expect("the chain must close");

    // One component, chaining end-to-end through the two verified pairs.
    assert_eq!(closure.components.len(), 1);
    assert_eq!(closure.components[0].representative, 0);
    assert_eq!(closure.components[0].members, vec![0, 1, 2]);
    assert_eq!(closure.edges.len(), 2);
    assert_eq!((closure.edges[0].left, closure.edges[0].right), (0, 1));
    assert_eq!((closure.edges[1].left, closure.edges[1].right), (1, 2));
    for edge in &closure.edges {
        // The shared face is degenerate on its normal axis only.
        let degenerate = (0..3)
            .filter(|&a| edge.face[a][0] == edge.face[a][1])
            .count();
        assert_eq!(
            degenerate,
            1,
            "edge {:?} is not a face",
            (edge.left, edge.right)
        );
    }
    assert!(closure.is_closed(&system, &boxes));
}

// ---------------------------------------------------------------------------
// (b) Two disjoint contact curves yield two components with zero cross edges.
// ---------------------------------------------------------------------------

#[test]
fn continuation_of_two_disjoint_curves_is_two_components() {
    // The cylinder/plane zero set is the pair of lines `x = 1` and `x = -1`.
    // Three boxes tile each line; no box of one line overlaps a box of the
    // other.
    let system = CylinderPlane;
    let h = 1.0e-2;
    let mut boxes = Vec::new();
    let mut id = 0_u64;
    for x in [1.0_f64, -1.0] {
        for tile in 0..3 {
            let z0 = tile as f64 * 0.5;
            let z1 = z0 + 0.5;
            let domain = [[x - h, x + h], [-h, h], [z0, z1]];
            boxes.push(SyntheticChartBox::certify(
                &system,
                id,
                [x, 0.0, 0.5 * (z0 + z1)],
                domain,
            ));
            id += 1;
        }
    }
    for b in &boxes {
        assert!(b.is_certified(), "box {} must certify", b.id);
    }

    let closure = continuation_closure(&system, &boxes).expect("both chains must close");

    assert_eq!(closure.components.len(), 2);
    assert_eq!(closure.components[0].representative, 0);
    assert_eq!(closure.components[0].members, vec![0, 1, 2]);
    assert_eq!(closure.components[1].representative, 3);
    assert_eq!(closure.components[1].members, vec![3, 4, 5]);
    assert_eq!(closure.edges.len(), 4);
    assert!(
        closure
            .edges
            .iter()
            .all(|edge| (edge.left < 3) == (edge.right < 3)),
        "no edge may cross the two curves: {:?}",
        closure.edges
    );
    assert!(closure.is_closed(&system, &boxes));
}

// ---------------------------------------------------------------------------
// (c) A figure-eight crossing refuses the crossing box as AmbiguousAdjacency.
// ---------------------------------------------------------------------------

#[test]
fn continuation_refuses_a_figure_eight_crossing() {
    // `z = 0` and `x y = 0` give the two coordinate lines crossing at the
    // singular origin. The crossing box is uncertifiable; the two branch boxes
    // certify and attach to it on certified faces.
    let system = Cross;
    let h = 2.0e-2;
    let boxes = vec![
        SyntheticChartBox::certify(&system, 0, [0.0, 0.0, 0.0], [[-h, h], [-h, h], [-h, h]]),
        SyntheticChartBox::certify(
            &system,
            1,
            [1.5 * h, 0.0, 0.0],
            [[h, 2.0 * h], [-h, h], [-h, h]],
        ),
        SyntheticChartBox::certify(
            &system,
            2,
            [0.0, 1.5 * h, 0.0],
            [[-h, h], [h, 2.0 * h], [-h, h]],
        ),
    ];
    assert!(!boxes[0].is_certified(), "the crossing box must refuse");
    assert!(boxes[1].is_certified(), "branch-x box must certify");
    assert!(boxes[2].is_certified(), "branch-y box must certify");

    let refusal = continuation_closure(&system, &boxes)
        .expect_err("the crossing must refuse the closure (CT-406 handoff)");
    assert_eq!(refusal.left, 0);
    assert_eq!(refusal.right, 1);
}

// ---------------------------------------------------------------------------
// (d) Determinism: bit-identical component sets on repeated runs.
// ---------------------------------------------------------------------------

#[test]
fn continuation_is_deterministic() {
    let system = CylinderPlane;
    let h = 1.0e-2;
    let mut boxes = Vec::new();
    let mut id = 0_u64;
    for x in [1.0_f64, -1.0] {
        for tile in 0..3 {
            let z0 = tile as f64 * 0.5;
            let z1 = z0 + 0.5;
            let domain = [[x - h, x + h], [-h, h], [z0, z1]];
            boxes.push(SyntheticChartBox::certify(
                &system,
                id,
                [x, 0.0, 0.5 * (z0 + z1)],
                domain,
            ));
            id += 1;
        }
    }

    let first = continuation_closure(&system, &boxes).expect("first run closes");
    let second = continuation_closure(&system, &boxes).expect("second run closes");

    assert_eq!(
        first.components, second.components,
        "components must be bit-identical"
    );
    assert_eq!(first.edges, second.edges, "edges must be bit-identical");
    let first_json = serde_json::to_string(&first.components).expect("components serialize");
    let second_json = serde_json::to_string(&second.components).expect("components serialize");
    assert_eq!(first_json, second_json);
}

// ---------------------------------------------------------------------------
// Pre-made judgement 2: a certified single-point contact is refused.
// ---------------------------------------------------------------------------

#[test]
fn continuation_refuses_a_certified_point_contact() {
    // Two diagonal boxes touch only at the origin, which is a certified
    // contact point of the crossing system (`F(0, 0, 0) = 0`).
    let system = Cross;
    let h = 2.0e-2;
    let a = SyntheticChartBox::certify(
        &system,
        0,
        [0.0, 0.0, 0.0],
        [[-h, 0.0], [-h, 0.0], [-h, 0.0]],
    );
    let b = SyntheticChartBox::certify(&system, 1, [0.0, 0.0, 0.0], [[0.0, h], [0.0, h], [0.0, h]]);

    match adjacency(&system, &a, &b) {
        AdjacencyOutcome::Ambiguous(ambiguous) => {
            assert_eq!(ambiguous.left, 0);
            assert_eq!(ambiguous.right, 1);
            assert_eq!(ambiguous.point, [0.0, 0.0, 0.0]);
        }
        other => panic!("a certified single-point contact must be ambiguous, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Pre-made judgement 1: a shared face Krawczyk refuses is NOT adjacent.
// ---------------------------------------------------------------------------

#[test]
fn continuation_does_not_join_a_face_that_krawczyk_refuses() {
    // The two boxes touch on the `x = h` face, which is parallel to the
    // `z`-axis branch: the branch does not cross the face, so the face's graph
    // coordinate on `x` is degenerate and the Krawczyk containment cannot hold.
    let system = PlanePlane {
        n1: [1.0, 0.0, 0.0],
        d1: 0.0,
        n2: [0.0, 1.0, 0.0],
        d2: 0.0,
    };
    let h = 1.0;
    let a = SyntheticChartBox::certify(&system, 0, [0.0, 0.0, 0.5], [[-h, h], [-h, h], [0.0, 1.0]]);
    let b = SyntheticChartBox::certify(
        &system,
        1,
        [2.0 * h, 0.0, 0.5],
        [[h, 3.0 * h], [-h, h], [0.0, 1.0]],
    );

    let outcome = adjacency(&system, &a, &b);
    assert!(
        matches!(outcome, AdjacencyOutcome::NotAdjacent),
        "a Krawczyk-refused shared face is not adjacent, got {outcome:?}"
    );
}
