//! CT-202-GRAPH-CORE required suite — the certified interaction graph for
//! multi-solid folds (Theorem 8B).
//!
//! The harness under test is `truck123d/src/atlas/graph.rs`. The CT-000 spine
//! (`truck123d/src/atlas/mod.rs`) is frozen and does not declare this leaf, so
//! the suite compiles the module directly with `#[path]`. The module is pure
//! bookkeeping and depends on nothing in the crate, which keeps it buildable
//! against the CT-000 contracts without a module-registration edit.
//!
//! The suite pins the frozen contracts: the conservative may-overlap edge
//! semantics, the operation-specific decomposition (union components,
//! intersection early-empty, difference discard), the smallest-member
//! numbering and canonical ordering, and the DAG refusal.

#[path = "../src/atlas/graph.rs"]
mod graph;

use graph::{
    BoolOp, BooleanExpr, Decomposition, FoldOp, GraphRefusal, HullBox, InteractionGraph,
    may_overlap,
};

/// A unit cube whose lower corner sits at `x` on the first axis.
fn unit_at(x: f64) -> HullBox {
    HullBox::new([x, 0.0, 0.0], [x + 1.0, 1.0, 1.0])
}

/// The flat union fold.
fn union(hulls: &[HullBox]) -> Decomposition {
    InteractionGraph::build(hulls)
        .decompose(FoldOp::Union)
        .expect("union always decomposes")
}

#[test]
fn may_overlap_is_conservative_box_separation() {
    // A strict gap on one axis is a proof of disjointness.
    assert!(!may_overlap(&unit_at(0.0), &unit_at(2.0)));
    assert!(!may_overlap(&unit_at(2.0), &unit_at(0.0)));
    // Merely touching on a face is not a separation: may-overlap.
    assert!(may_overlap(&unit_at(0.0), &unit_at(1.0)));
    // Genuine overlap.
    assert!(may_overlap(&unit_at(0.0), &unit_at(0.5)));
    // A non-finite coordinate cannot certify separation, so it is may-overlap.
    // Built directly because `new` asserts ordered corners and NaN is unordered.
    let nan = HullBox {
        lo: [f64::NAN, 0.0, 0.0],
        hi: [f64::NAN, 1.0, 1.0],
    };
    assert!(may_overlap(&unit_at(0.0), &nan));
    assert!(may_overlap(&nan, &unit_at(0.0)));
    // The extent accessor is the box's own width.
    assert_eq!(unit_at(3.0).extent(0), 1.0);
}

#[test]
fn two_clusters_far_apart_are_two_components() {
    // Cluster A: operands 0 and 1 overlap. Cluster B: operands 2 and 3
    // overlap. The clusters are far apart, so no cross edge exists.
    let hulls = [unit_at(0.0), unit_at(0.5), unit_at(10.0), unit_at(10.5)];
    let graph = InteractionGraph::build(&hulls);

    assert_eq!(graph.operand_count(), 4);
    assert_eq!(graph.edges(), &[(0, 1), (2, 3)]);
    assert_eq!(graph.components(), &[vec![0, 1], vec![2, 3]]);
    assert_eq!(graph.boolean_component_count(), 2);
    assert_eq!(graph.component_of(1), 0);
    assert_eq!(graph.component_of(3), 1);

    let decomposition = union(&hulls);
    assert_eq!(
        decomposition,
        Decomposition::Union {
            components: vec![vec![0, 1], vec![2, 3]],
        }
    );
    assert_eq!(decomposition.boolean_work(), 2);
    assert!(!decomposition.is_empty());
}

#[test]
fn a_chain_is_one_component() {
    // 0 overlaps 1, 1 overlaps 2, but 0 and 2 are strictly separated. The
    // overlap relation is transitive through the union-find, so all three
    // operands are one component.
    let hulls = [unit_at(0.0), unit_at(0.6), unit_at(1.2)];
    let graph = InteractionGraph::build(&hulls);

    assert_eq!(graph.edges(), &[(0, 1), (1, 2)]);
    assert_eq!(graph.components(), &[vec![0, 1, 2]]);
    assert_eq!(graph.boolean_component_count(), 1);
    assert_eq!(union(&hulls).boolean_work(), 1);
}

#[test]
fn all_disjoint_gives_m_components_and_zero_boolean_work() {
    let hulls = [unit_at(0.0), unit_at(2.0), unit_at(4.0)];
    let graph = InteractionGraph::build(&hulls);

    assert!(graph.edges().is_empty());
    assert_eq!(graph.components(), &[vec![0], vec![1], vec![2]]);
    assert_eq!(graph.boolean_component_count(), 0);

    let decomposition = union(&hulls);
    assert_eq!(
        decomposition,
        Decomposition::Union {
            components: vec![vec![0], vec![1], vec![2]],
        }
    );
    assert_eq!(decomposition.boolean_work(), 0);
}

#[test]
fn intersection_is_empty_when_more_than_one_component() {
    // Two disjoint clusters: their unions are disjoint, so the total
    // intersection is certified empty (zero with a zero-width bracket).
    let hulls = [unit_at(0.0), unit_at(0.5), unit_at(10.0), unit_at(10.5)];
    let graph = InteractionGraph::build(&hulls);
    let decomposition = graph.decompose(FoldOp::Intersection).unwrap();
    assert_eq!(decomposition, Decomposition::IntersectionEmpty);
    assert!(decomposition.is_empty());
    assert_eq!(decomposition.boolean_work(), 0);

    // A connected set has exactly one component, so it proceeds.
    let connected = [unit_at(0.0), unit_at(0.5), unit_at(1.0)];
    let graph = InteractionGraph::build(&connected);
    assert_eq!(
        graph.decompose(FoldOp::Intersection).unwrap(),
        Decomposition::Intersection {
            component: vec![0, 1, 2],
        }
    );

    // A single operand is its own component and proceeds without work.
    let one = [unit_at(0.0)];
    let graph = InteractionGraph::build(&one);
    let decomposition = graph.decompose(FoldOp::Intersection).unwrap();
    assert_eq!(
        decomposition,
        Decomposition::Intersection { component: vec![0] }
    );
    assert_eq!(decomposition.boolean_work(), 0);

    // The empty intersection is empty.
    let graph = InteractionGraph::build(&[]);
    assert_eq!(
        graph.decompose(FoldOp::Intersection).unwrap(),
        Decomposition::IntersectionEmpty
    );
}

#[test]
fn difference_discards_subtractors_disjoint_from_the_base() {
    // A = operand 0, B1 = operand 1 overlaps A, B2 = operand 2 is far away.
    let hulls = [unit_at(0.0), unit_at(0.5), unit_at(5.0)];
    let graph = InteractionGraph::build(&hulls);
    let decomposition = graph.decompose(FoldOp::Difference).unwrap();
    assert_eq!(
        decomposition,
        Decomposition::Difference {
            base: 0,
            subtractors: vec![1],
            discarded: vec![2],
        }
    );
    assert_eq!(decomposition.boolean_work(), 1);
    assert!(!decomposition.is_empty());
}

#[test]
fn difference_with_every_subtractor_disjoint_is_unchanged() {
    let hulls = [unit_at(0.0), unit_at(5.0), unit_at(10.0)];
    let graph = InteractionGraph::build(&hulls);
    let decomposition = graph.decompose(FoldOp::Difference).unwrap();
    assert_eq!(
        decomposition,
        Decomposition::Difference {
            base: 0,
            subtractors: Vec::new(),
            discarded: vec![1, 2],
        }
    );
    assert_eq!(decomposition.boolean_work(), 0);
}

#[test]
fn difference_without_a_base_is_refused() {
    let graph = InteractionGraph::build(&[]);
    assert_eq!(
        graph.decompose(FoldOp::Difference),
        Err(GraphRefusal::MissingBase)
    );
}

#[test]
fn arbitrary_boolean_dags_are_refused_at_the_interface() {
    let hulls = [unit_at(0.0), unit_at(0.5)];
    let graph = InteractionGraph::build(&hulls);

    for op in [BoolOp::Union, BoolOp::Intersection, BoolOp::Difference] {
        let dag = BooleanExpr::Dag {
            op,
            children: vec![
                BooleanExpr::Flat(FoldOp::Union),
                BooleanExpr::Flat(FoldOp::Difference),
            ],
        };
        assert_eq!(
            graph.decompose_expr(&dag),
            Err(GraphRefusal::NonDecomposableDag)
        );
    }

    // The flat expression routes through the same decomposition.
    assert_eq!(
        graph.decompose_expr(&BooleanExpr::Flat(FoldOp::Union)),
        graph.decompose(FoldOp::Union)
    );
}

#[test]
fn components_are_numbered_by_smallest_member_and_canonical() {
    // Only operands 2 and 5 overlap. The component that contains them must be
    // numbered by its smallest member (2), and the component list must be
    // sorted by smallest member with every member list ascending.
    let hulls = [
        unit_at(0.0),
        unit_at(2.0),
        unit_at(20.0),
        unit_at(22.0),
        unit_at(24.0),
        unit_at(20.5),
    ];
    let graph = InteractionGraph::build(&hulls);

    assert_eq!(graph.edges(), &[(2, 5)]);
    assert_eq!(
        graph.components(),
        &[vec![0], vec![1], vec![2, 5], vec![3], vec![4]]
    );
    assert_eq!(graph.component_of(5), 2);
    assert_eq!(graph.boolean_component_count(), 1);

    // Determinism: rebuilding the same operands yields the same canonical
    // graph and decomposition.
    let rebuilt = InteractionGraph::build(&hulls);
    assert_eq!(rebuilt, graph);
    assert_eq!(
        rebuilt.decompose(FoldOp::Union),
        graph.decompose(FoldOp::Union)
    );
}
