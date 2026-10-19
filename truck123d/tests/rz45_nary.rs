//! RZ-45: the legacy binary `boolean()` is the `n = 2` case of the n-ary
//! realization entry. The two-operand arm is the same implementation, so a real
//! dyadic pair agrees on shells, faces and budget; every other arity refuses
//! typed.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::TAU;

use truck_base::evidence::Budget;
use truck_geometry::arrange::arrange;
use truck_geometry::canonical::Curve;
use truck_geometry::prelude::*;
use truck_modeling::extrude::extrude_profile;
use truck_modeling::{Solid, builder};
use truck_shapeops::boolean::assemble::boolean;
use truck_shapeops::boolean::{BoolOp, realize_nary};

fn cube(origin: [f64; 3], size: f64) -> Solid {
    let v = builder::vertex(Point3::new(origin[0], origin[1], origin[2]));
    let e = builder::tsweep(&v, Vector3::unit_x() * size);
    let f = builder::tsweep(&e, Vector3::unit_y() * size);
    builder::tsweep(&f, Vector3::unit_z() * size)
}

fn placed_circle(center: Point3, r: f64) -> Processor<TrimmedCurve<UnitCircle<Point3>>, Matrix4> {
    Processor::with_transform(
        TrimmedCurve::new(UnitCircle::<Point3>::new(), (0.0, TAU)),
        Matrix4 {
            x: Vector4::new(r, 0.0, 0.0, 0.0),
            y: Vector4::new(0.0, r, 0.0, 0.0),
            z: Vector4::new(0.0, 0.0, 1.0, 0.0),
            w: Vector4::new(center.x, center.y, center.z, 1.0),
        },
    )
}

/// The landed Boolean battery's dyadic fixture pair: a 4x4x2 block and the
/// r=1 disk column at (2, 2), which `assemble::boolean` certifies.
fn flagship_pair() -> (Solid, Solid) {
    let block = vec![
        Curve::Line(Line(Point3::new(0.0, 0.0, 0.0), Point3::new(4.0, 0.0, 0.0))),
        Curve::Line(Line(Point3::new(4.0, 0.0, 0.0), Point3::new(4.0, 4.0, 0.0))),
        Curve::Line(Line(Point3::new(4.0, 4.0, 0.0), Point3::new(0.0, 4.0, 0.0))),
        Curve::Line(Line(Point3::new(0.0, 4.0, 0.0), Point3::new(0.0, 0.0, 0.0))),
    ];
    let block_arr = arrange(&block, None)
        .expect("the dyadic block profile arranges")
        .value;
    let disk = vec![Curve::Circle(placed_circle(
        Point3::new(2.0, 2.0, 0.0),
        1.0,
    ))];
    let disk_arr = arrange(&disk, None)
        .expect("the dyadic disk profile arranges")
        .value;
    let block = extrude_profile(&block, &block_arr, 2.0)
        .expect("the dyadic block extrudes")
        .value;
    let disk = extrude_profile(&disk, &disk_arr, 2.0)
        .expect("the dyadic disk extrudes")
        .value;
    (block, disk)
}

fn face_count(solid: &Solid) -> usize {
    solid
        .boundaries()
        .first()
        .expect("a constructed solid carries one shell")
        .face_iter()
        .count()
}

#[test]
fn realize_nary_n2_is_the_legacy_boolean() {
    let (a, b) = flagship_pair();
    for op in [
        BoolOp::Union,
        BoolOp::Intersection,
        BoolOp::Difference,
        BoolOp::Xor,
    ] {
        let mut legacy_budget = Budget::new(1000, 1000, 1000);
        let legacy = boolean(&a, op, &b, &mut legacy_budget)
            .expect("the legacy binary entry assembles the pair")
            .value;
        let mut realized_budget = Budget::new(1000, 1000, 1000);
        let realized = realize_nary(op, &[&a, &b], &mut realized_budget)
            .expect("the n = 2 realization assembles the same pair")
            .value;
        assert_eq!(
            realized_budget, legacy_budget,
            "{op:?}: the shared implementation consumes the same budget"
        );
        assert_eq!(
            legacy.boundaries().len(),
            realized.boundaries().len(),
            "{op:?}: shell count"
        );
        assert_eq!(
            face_count(&legacy),
            face_count(&realized),
            "{op:?}: n = 2 is the legacy binary pipeline"
        );
    }
}

#[test]
fn realize_nary_refuses_other_arities_typed() {
    let a = cube([0.0, 0.0, 0.0], 1.0);
    let b = cube([0.5, 0.0, 0.0], 1.0);
    let mut budget = Budget::new(100, 100, 100);
    assert!(realize_nary(BoolOp::Union, &[], &mut budget).is_err());
    assert!(realize_nary(BoolOp::Union, &[&a], &mut budget).is_err());
    assert!(realize_nary(BoolOp::Union, &[&a, &b, &a], &mut budget).is_err());
}
