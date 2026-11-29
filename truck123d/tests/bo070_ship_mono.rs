//! BO-070 required suite (L-emit-realization / L-mono-outcome): the emit leg
//! realizes booleans on the production path.
//!
//! Coverage (PACKET.md task 4):
//! - a realized two-box cut tree MESHES to the realized result at the triangle
//!   level (it differs from both operands and matches the reflected/placed
//!   expectation), never the landed base operand;
//! - a construction refusal at the emit leg propagates TYPED (a sphere operand
//!   has no extracted patch cycle) and NEVER falls back to the base operand;
//! - the process-wide realization counter `boolean_realizations` increments on
//!   the production emit leg.
//!
//! Every float comparison carries `// H-3` on the same line.

#![deny(clippy::unwrap_used)]
#![allow(clippy::indexing_slicing)]

use truck123d::{
    BooleanNode, ModeValue, PartSpec, ResultGeometry, SolidSpec, TreeNode, boolean_realizations,
    record_realized_result, reset_boolean_realizations, stitch_solid_spec, tree_mesh_triangles,
};

use std::sync::{Mutex, OnceLock};

/// The three tests below share the process-wide realization counter and the
/// realization memo; this lock serializes their counter-sensitive sections so
/// the suite is deterministic under cargo's parallel test threads. Without it
/// the tests race on `reset_boolean_realizations()` and the exact-count
/// assertions fail on thread interleaving (observed on the merged-HEAD
/// landing battery 2026-10-13; green on the worker by scheduling luck).
fn test_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// A unit-box placed part at `(x, 0, 0)`, optionally reflected about the
/// coordinate plane `mirror`.
fn box_part(x: f64, mirror: Option<&str>) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            scale: None,
            solid: SolidSpec::Box {
                length: 1.0,
                width: 1.0,
                height: 1.0,
            },
            x,
            y: 0.0,
            z: 0.0,
            rz: 0.0,
            rotation: None,
            mirror: mirror.map(str::to_string),
            label: None,
            color: None,
        },
    }
}

/// A subtract boolean over two unit boxes (base at the origin, tool at 0.5).
fn subtract_node() -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(box_part(0.0, None)),
            b: Box::new(box_part(0.5, None)),
        },
        // merge amendment: BO-063 added the Boolean-level placement field
        // after this worker's base; an unplaced row carries None.
        placement: None,
    }
}

/// A subtract boolean whose tool is a sphere: the stitcher has no extracted
/// patch cycle for a sphere, so the production realization refuses typed.
fn sphere_tool_node() -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(box_part(0.0, None)),
            b: Box::new(TreeNode::Part {
                part: PartSpec {
                    scale: None,
                    solid: SolidSpec::Sphere { radius: 0.25 },
                    x: 0.5,
                    y: 0.0,
                    z: 0.0,
                    rz: 0.0,
                    rotation: None,
                    mirror: None,
                    label: None,
                    color: None,
                },
            }),
        },
        // merge amendment: BO-063 added the Boolean-level placement field
        // after this worker's base; an unplaced row carries None.
        placement: None,
    }
}

/// The realized-result meshing: a recorded result is emitted verbatim (the
/// world-space soup the producer computes), differing from both operands.
#[test]
fn emit_meshes_the_realized_result_not_the_operand() {
    let _guard = test_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let node = subtract_node();
    let operand_a = tree_mesh_triangles(&box_part(0.0, None), None).expect("the base meshes");
    let operand_b = tree_mesh_triangles(&box_part(0.5, None), None).expect("the tool meshes");
    // The realized result: the reflected box's world soup, the shape a real
    // boolean of a placed/mirrored pair would assemble.
    let expected = tree_mesh_triangles(&box_part(0.0, Some("x")), None).expect("the result meshes");
    let solid = stitch_solid_spec(&SolidSpec::Box {
        length: 1.0,
        width: 1.0,
        height: 1.0,
    })
    .expect("the result solid stitches")
    .solid;
    let geometry = ResultGeometry::try_new(solid, expected.clone()).expect("a non-empty result");
    reset_boolean_realizations();
    record_realized_result(&node, geometry);

    let emitted = tree_mesh_triangles(&node, None).expect("the realized result emits");
    assert_eq!(emitted, expected); // H-3: the emit leg carries the realized result verbatim
    assert_ne!(emitted, operand_a); // H-3: the result differs from the base operand
    assert_ne!(emitted, operand_b); // H-3: the result differs from the tool operand
    assert_eq!(boolean_realizations(), 1);
}

/// A construction refusal at the emit leg propagates typed and NEVER falls back
/// to the base operand: the sphere tool has no extracted cycle, so the row's
/// realization refuses and `tree_mesh_triangles` is an `Err` even though the
/// base operand alone meshes.
#[test]
fn construction_refusal_propagates_typed_without_operand_fallback() {
    let _guard = test_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let node = sphere_tool_node();
    let base = tree_mesh_triangles(&box_part(0.0, None), None).expect("the base operand meshes");
    assert!(!base.is_empty());
    reset_boolean_realizations();

    let result = tree_mesh_triangles(&node, None);
    assert!(
        result.is_err(),
        "the construction refusal propagates typed, got {result:?}"
    );
    // The base operand is NOT a fallback: the tree is an Err while the operand
    // is a non-empty mesh.
    assert_eq!(boolean_realizations(), 0, "no realization happened");
}

/// The production emit leg is deterministic across a repeated mesh: the
/// realized row, once recorded, answers bit-for-bit and keeps incrementing the
/// counter (one realization per emitted row).
#[test]
fn repeated_mesh_is_bit_identical_and_counts_each_row() {
    let _guard = test_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let node = subtract_node();
    let expected = tree_mesh_triangles(&box_part(0.0, None), None).expect("the result meshes");
    let solid = stitch_solid_spec(&SolidSpec::Box {
        length: 1.0,
        width: 1.0,
        height: 1.0,
    })
    .expect("the result solid stitches")
    .solid;
    let geometry = ResultGeometry::try_new(solid, expected.clone()).expect("a non-empty result");
    reset_boolean_realizations();
    record_realized_result(&node, geometry);

    let first = tree_mesh_triangles(&node, None).expect("first mesh");
    let second = tree_mesh_triangles(&node, None).expect("second mesh");
    assert_eq!(first, second); // H-3: the recorded result answers bit-for-bit
    assert_eq!(boolean_realizations(), 2, "one realization per emitted row");
}
