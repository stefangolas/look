//! FCT-1 required suite -- a boolean's facts describe its result, not its base
//! operand.
//!
//! Before FCT-1 the facts walk measured every boolean row as its base operand:
//! a union of two disjoint boxes reported the first box and `solid_count = 1`,
//! although the result is both boxes and 2 solids. The tests below pin the
//! result rule and its honesty grades. Every float comparison carries `// H-3`.
//!
//! The first test (`disjoint_union_reports_both_boxes_and_two_solids`) fails on
//! the base rule first: the base measured box is `[-0.5, 0.5]` on every axis and
//! the count is 1.

#![deny(clippy::unwrap_used)]
#![allow(
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::float_cmp
)]

use truck123d::test_internals::bd_bridge::{BboxGrade, SolidCountGrade};
use truck123d::test_internals::facade::ModeValue;
use truck123d::{BooleanNode, PartSpec, SolidSpec, TreeNode, tree_facts};

/// One axis-aligned box of the given side, centered at the local origin and
/// translated to `(x, 0, 0)`.
fn box_at(x: f64, side: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid: SolidSpec::Box {
                length: side,
                width: side,
                height: side,
            },
            x,
            y: 0.0,  // H-3
            z: 0.0,  // H-3
            rz: 0.0, // H-3
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

/// One axis-aligned box of the given side, centered at the local origin and
/// translated to `(x, y, z)`.
fn box_at_xyz(x: f64, y: f64, z: f64, side: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid: SolidSpec::Box {
                length: side,
                width: side,
                height: side,
            },
            x,
            y,
            z,
            rz: 0.0, // H-3
            rotation: None,
            mirror: None,
            label: None,
            color: None,
        },
    }
}

/// One recorded boolean row of the given mode.
fn boolean(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode,
            a: Box::new(a),
            b: Box::new(b),
        },
        placement: None,
    }
}

#[test]
fn disjoint_union_reports_both_boxes_and_two_solids() {
    let facts = tree_facts(&boolean(ModeValue::Add, box_at(0.0, 1.0), box_at(3.0, 1.0))) // H-3
        .expect("two disjoint boxes union");
    assert_eq!(facts.solid_count, 2);
    assert_eq!(facts.solid_count_grade, SolidCountGrade::Exact);
    assert_eq!(
        facts.bbox,
        [
            [-0.5, -0.5, -0.5], // H-3
            [3.5, 0.5, 0.5]     // H-3
        ]
    );
    assert_eq!(facts.bbox_grade, BboxGrade::Exact);
}

#[test]
fn nested_union_reports_the_outer_box_and_one_solid() {
    let facts = tree_facts(&boolean(ModeValue::Add, box_at(0.0, 2.0), box_at(0.0, 1.0))) // H-3
        .expect("a nested union measures");
    assert_eq!(facts.solid_count, 1);
    assert_eq!(facts.solid_count_grade, SolidCountGrade::Exact);
    assert_eq!(
        facts.bbox,
        [
            [-1.0, -1.0, -1.0], // H-3
            [1.0, 1.0, 1.0]     // H-3
        ]
    );
    assert_eq!(facts.bbox_grade, BboxGrade::Exact);
}

#[test]
fn overlapping_union_is_one_solid() {
    let facts = tree_facts(&boolean(
        ModeValue::Add,
        box_at(0.0, 1.0),
        box_at_xyz(0.5, 0.5, 0.5, 1.0),
    )) // H-3
    .expect("an overlapping union measures");
    assert_eq!(facts.solid_count, 1);
    assert_eq!(facts.solid_count_grade, SolidCountGrade::Exact);
    assert_eq!(
        facts.bbox,
        [
            [-0.5, -0.5, -0.5], // H-3
            [1.0, 1.0, 1.0]     // H-3
        ]
    );
    assert_eq!(facts.bbox_grade, BboxGrade::Exact);
}

#[test]
fn difference_bbox_is_an_outer_bound_graded_as_such() {
    let facts = tree_facts(&boolean(
        ModeValue::Subtract,
        box_at(0.0, 2.0),
        box_at(1.0, 1.0),
    )) // H-3
    .expect("a difference measures");
    assert_eq!(
        facts.bbox,
        [
            [-1.0, -1.0, -1.0], // H-3
            [1.0, 1.0, 1.0]     // H-3
        ]
    );
    assert_eq!(facts.bbox_grade, BboxGrade::OuterBound);
    assert_eq!(facts.solid_count_grade, SolidCountGrade::Bracket);
    assert!(facts.solid_count >= 1);
}

#[test]
fn intersection_bbox_is_the_box_intersection_graded_as_a_bound() {
    let facts = tree_facts(&boolean(
        ModeValue::Intersect,
        box_at(0.0, 2.0),
        box_at(1.0, 1.0),
    )) // H-3
    .expect("an intersection measures");
    assert_eq!(
        facts.bbox,
        [
            [0.5, -0.5, -0.5], // H-3
            [1.0, 0.5, 0.5]    // H-3
        ]
    );
    assert_eq!(facts.bbox_grade, BboxGrade::OuterBound);
    assert_eq!(facts.solid_count_grade, SolidCountGrade::Bracket);
    assert!(facts.solid_count >= 1);
}
