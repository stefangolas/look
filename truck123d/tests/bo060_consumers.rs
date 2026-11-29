//! BO-060 required suite (truck123d side): the consumer wiring.
//!
//! Coverage (PACKET.md D2/D3/D4):
//! - D2 (L-emit-result): a boolean whose result is realized emits the RESULT
//!   triangle soup (differing from every operand's mesh), not the base
//!   operand's;
//! - D3 (L-probe-result): the realized result's plain facts (`faces`, `valid`,
//!   `volume_p4`, `bbox`) surface on the measured `Facts`;
//! - D4 (L-door-list-subtract): a list operand folds to a left-associative
//!   chain of same-mode booleans and leaves a single-tool recording
//!   byte-identical.
//!
//! Every float comparison carries `// H-3` on the same line.

#![deny(clippy::unwrap_used)]

use std::process::Command;

use truck_base::cgmath64::Point3;
use truck_geometry::canonical::{Curve, Surface};
use truck_geometry::specifieds::{Line, Plane};
use truck_topology::{Edge, Face, Shell, Solid, Vertex, Wire};
use truck123d::{
    BooleanNode, ModeValue, PartSpec, ResultGeometry, SolidSpec, TreeNode, realized_result_of,
    record_realized_result, result_facts, tree_mesh_triangles,
};

/// The six faces of the unit cube `[0, 1]^3`, with shared vertex and edge
/// handles (each edge reused by the two faces that meet on it, so the shell
/// certifies `Closed`).
fn cube_faces() -> Vec<Face<Point3, Curve, Surface>> {
    let p = [
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(1.0, 0.0, 0.0),
        Point3::new(1.0, 1.0, 0.0),
        Point3::new(0.0, 1.0, 0.0),
        Point3::new(0.0, 0.0, 1.0),
        Point3::new(1.0, 0.0, 1.0),
        Point3::new(1.0, 1.0, 1.0),
        Point3::new(0.0, 1.0, 1.0),
    ];
    let v: Vec<Vertex<Point3>> = p.iter().map(|q| Vertex::new(*q)).collect();
    let edge = |a: usize, b: usize| Edge::new(&v[a], &v[b], Curve::Line(Line(p[a], p[b])));
    let e = [
        edge(0, 1),
        edge(1, 2),
        edge(2, 3),
        edge(3, 0),
        edge(0, 4),
        edge(1, 5),
        edge(2, 6),
        edge(3, 7),
        edge(4, 5),
        edge(5, 6),
        edge(6, 7),
        edge(7, 4),
    ];
    let plane = |a: usize, b: usize, c: usize| Surface::Plane(Plane::new(p[a], p[b], p[c]));
    let face = |w: Vec<Edge<Point3, Curve>>, s: Surface| {
        Face::try_new(vec![Wire::from(w)], s).expect("a planar quad face admits")
    };
    vec![
        face(
            vec![e[0].clone(), e[1].clone(), e[2].clone(), e[3].clone()],
            plane(0, 1, 2),
        ),
        face(
            vec![e[4].clone(), e[8].clone(), e[5].inverse(), e[0].inverse()],
            plane(0, 4, 5),
        ),
        face(
            vec![e[5].clone(), e[9].clone(), e[6].inverse(), e[1].inverse()],
            plane(1, 5, 6),
        ),
        face(
            vec![e[6].clone(), e[10].clone(), e[7].inverse(), e[2].inverse()],
            plane(2, 6, 7),
        ),
        face(
            vec![e[7].clone(), e[11].clone(), e[4].inverse(), e[3].inverse()],
            plane(3, 7, 4),
        ),
        face(
            vec![
                e[11].inverse(),
                e[10].inverse(),
                e[9].inverse(),
                e[8].inverse(),
            ],
            plane(4, 7, 5),
        ),
    ]
}

/// The valid closed unit-cube solid.
fn cube_solid() -> Solid<Point3, Curve, Surface> {
    let shell: Shell<Point3, Curve, Surface> = cube_faces().into();
    Solid::try_new(vec![shell]).expect("the hand-built cube is a valid solid")
}

/// The twelve outward triangles of the unit cube `[0, 1]^3`.
fn cube_triangles() -> Vec<[f64; 9]> {
    let q = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ];
    let quad = |a: usize, b: usize, c: usize, d: usize| {
        let tri = |x: usize, y: usize, z: usize| -> [f64; 9] {
            [q[x], q[y], q[z]].concat().try_into().expect("9 coords")
        };
        [tri(a, b, c), tri(a, c, d)]
    };
    let mut out: Vec<[f64; 9]> = Vec::new();
    // The `truck-topology::solid::cube` face wiring, triangulated per quad.
    let faces = [
        (0, 1, 2, 3),
        (0, 4, 5, 1),
        (1, 5, 6, 2),
        (2, 6, 7, 3),
        (3, 7, 4, 0),
        (4, 7, 6, 5),
    ];
    for (a, b, c, d) in faces {
        out.extend(quad(a, b, c, d));
    }
    out
}

/// A unit-box placed part at `(x, y, z)`.
fn box_part(x: f64) -> TreeNode {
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
            mirror: None,
            label: None,
            color: None,
        },
    }
}

/// A subtract boolean over two unit boxes.
fn subtract_node() -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(box_part(0.0)),
            b: Box::new(box_part(0.5)),
        },
        placement: None,
    }
}

#[test]
fn result_facts_project_the_solid_and_the_soup() {
    let geometry =
        ResultGeometry::try_new(cube_solid(), cube_triangles()).expect("a non-empty result admits");
    let facts = result_facts(&geometry);

    assert_eq!(facts.faces, 6);
    assert!(facts.valid);
    let volume = facts.volume_p4.expect("the soup carries a P4 volume");
    assert!((volume - 1.0).abs() < 1.0e-9); // H-3: unit-cube divergence volume
    assert_eq!(facts.bbox, [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]]);
}

#[test]
fn emit_uses_the_realized_result_not_the_operand() {
    let node = subtract_node();
    let operand_only = tree_mesh_triangles(&box_part(0.0), None).expect("the operand meshes");
    let geometry =
        ResultGeometry::try_new(cube_solid(), cube_triangles()).expect("a non-empty result admits");
    record_realized_result(&node, geometry);

    let emitted = tree_mesh_triangles(&node, None).expect("the realized result emits");

    // The boolean row emits the RESULT soup, which differs from every operand.
    assert_eq!(emitted, cube_triangles());
    assert_ne!(emitted, operand_only);
}

#[test]
fn probe_answers_from_the_realized_result() {
    let node = subtract_node();
    record_realized_result(
        &node,
        ResultGeometry::try_new(cube_solid(), cube_triangles()).expect("a non-empty result admits"),
    );

    let geometry = realized_result_of(&node).expect("the realized result is consulted");
    let result = result_facts(&geometry);
    assert_eq!(result.faces, 6);
    assert!(result.valid);
    assert_eq!(result.bbox, [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]]);
}

#[test]
fn door_folds_a_list_operand_and_keeps_single_tool_recordings_identical() {
    let door = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("door.py");
    let script = format!(
        r#"
import importlib.util
spec = importlib.util.spec_from_file_location("door", r"{door}")
door = importlib.util.module_from_spec(spec)
spec.loader.exec_module(door)
base = door._BooleanResult({{"solid": {{"kind": "box"}}}})
t1 = door._BooleanResult({{"solid": {{"kind": "box"}}}})
t2 = door._BooleanResult({{"solid": {{"kind": "box"}}}})
res = base - [t1, t2]
assert len(res._chain_steps) == 2, res._chain_steps
node = res._node()
assert node["boolean"]["b"] == t2._node()
inner = node["boolean"]["a"]
assert inner["boolean"]["b"] == t1._node()
assert inner["boolean"]["a"] == base._node()
single = base - t1
assert single._node() == {{"boolean": {{"mode": "subtract", "a": base._node(), "b": t1._node()}}}}
print("OK")
"#,
        door = door.display()
    );
    let output = Command::new("python")
        .arg("-c")
        .arg(&script)
        .output()
        .expect("the harness python runs");
    assert!(
        output.status.success(),
        "door fold check failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("OK"));
}
