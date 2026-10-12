//! BO-063 required suite -- the mirror of a boolean result.
//!
//! The door records `_mirror_y` of a `_BooleanResult` as a boolean node
//! carrying a placement record beside the boolean
//! (`{"boolean": {...}, "placement": {...}}`, the Part reflection-row
//! vocabulary). The kernel meshes the REALIZED result's triangles reflected by
//! the placement -- never the base operand's -- and transforms the measured
//! facts with it. Every float comparison carries `// H-3` on the same line.

#![deny(clippy::unwrap_used)]
#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    dead_code,
    unused_imports
)]

use std::process::Command;

use truck_base::cgmath64::Point3;
use truck_geometry::canonical::{Curve, Surface};
use truck_geometry::specifieds::{Line, Plane};
use truck_topology::{Edge, Face, Shell, Solid, Vertex, Wire};
use truck123d::{
    ResultGeometry, TreeNode, record_realized_result, tree_facts, tree_mesh_triangles,
};

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// One placed unit box as the door records it (the local box is centered on the
/// origin; the row carries its world frame).
fn part_json(x: f64, y: f64, z: f64) -> String {
    format!(
        r#"{{"part":{{"solid":{{"kind":"box","length":1.0,"width":1.0,"height":1.0}},"x":{x},"y":{y},"z":{z},"rz":0.0}}}}"#
    )
}

/// One recorded two-box subtract row, with or without a placement record.
fn boolean_json(a: &str, b: &str, mode: &str, placement: &str) -> String {
    format!(r#"{{"boolean":{{"mode":"{mode}","a":{a},"b":{b}}}{placement}}}"#)
}

/// A two-box subtract node with the door's mirror placement (`Plane.XZ` -> the
/// coordinate plane `y = 0`).
fn placed_boolean() -> TreeNode {
    let json = boolean_json(
        &part_json(1.0, 2.0, 3.0),
        &part_json(6.0, 2.0, 3.0),
        "subtract",
        r#","placement":{"mirror":"y"}"#,
    );
    serde_json::from_str(&json).expect("the placed boolean row parses")
}

/// The same two-box subtract node with no placement.
fn unplaced_boolean() -> TreeNode {
    let json = boolean_json(
        &part_json(1.0, 2.0, 3.0),
        &part_json(6.0, 2.0, 3.0),
        "subtract",
        "",
    );
    serde_json::from_str(&json).expect("the boolean row parses")
}

/// Reflects one triangle across the `y = 0` plane.
fn reflect_y(tri: [f64; 9]) -> [f64; 9] {
    let mut out = tri;
    out[1] = -out[1];
    out[4] = -out[4];
    out[7] = -out[7];
    out
}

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

// ---------------------------------------------------------------------------
// L2: the placement round-trips through the marshaled node
// ---------------------------------------------------------------------------

#[test]
fn placed_recording_captures_the_placement() {
    let node = placed_boolean();
    let json = serde_json::to_string(&node).expect("the placed boolean serializes");
    assert!(
        json.contains("placement"),
        "the placement is captured beside the boolean: {json}"
    );
    assert!(
        json.contains(r#""mirror":"y""#),
        "the placement carries the mirror: {json}"
    );
    let back: TreeNode = serde_json::from_str(&json).expect("the placed boolean re-parses");
    assert_eq!(node, back, "the placed round trip is lossless");
}

// ---------------------------------------------------------------------------
// L3: the emit leg meshes the REALIZED result reflected by the placement
// ---------------------------------------------------------------------------

#[test]
fn mirror_boolean_meshes_the_reflected_realized_result() {
    let node = placed_boolean();
    let soup = cube_triangles();
    let geometry =
        ResultGeometry::try_new(cube_solid(), soup.clone()).expect("a non-empty result admits");
    record_realized_result(&node, geometry);

    let emitted = tree_mesh_triangles(&node, None).expect("the realized result emits");
    let expected: Vec<[f64; 9]> = soup.iter().map(|tri| reflect_y(*tri)).collect();

    assert_eq!(
        emitted, expected,
        "the emitted mesh is the realized result reflected, not the base operand"
    );
    assert_ne!(
        emitted, soup,
        "the reflection differs from the unreflected result"
    );
}

// ---------------------------------------------------------------------------
// L4: the facts transform with the placement
// ---------------------------------------------------------------------------

#[test]
fn facts_bbox_transforms_under_the_mirror_placement() {
    let unplaced = unplaced_boolean();
    let placed = placed_boolean();
    let base = tree_facts(&unplaced).expect("the unplaced boolean measures");
    let mirrored = tree_facts(&placed).expect("the placed boolean measures");

    // The base box is centered at (1, 2, 3): the mirror `y` negates its y span.
    assert_eq!(base.bbox, [[0.5, 1.5, 2.5], [1.5, 2.5, 3.5]]);
    assert_eq!(mirrored.bbox, [[0.5, -2.5, 2.5], [1.5, -1.5, 3.5]]);
    assert_eq!(base.solid_count, mirrored.solid_count);
    assert!(
        (base.volume - mirrored.volume).abs() < 1.0e-9,
        "the reflection preserves the volume"
    ); // H-3
}

// ---------------------------------------------------------------------------
// Old recordings: a placement-less boolean round-trips byte-identically
// ---------------------------------------------------------------------------

#[test]
fn placement_less_recording_round_trips_byte_identically() {
    let node = unplaced_boolean();
    let json = serde_json::to_string(&node).expect("the boolean serializes");
    assert!(
        !json.contains("placement"),
        "an unmirrored recording carries no placement key: {json}"
    );

    let back: TreeNode = serde_json::from_str(&json).expect("the boolean re-parses");
    assert_eq!(node, back, "the placement-less round trip is lossless");
    assert_eq!(
        json,
        serde_json::to_string(&back).expect("re-serializes"),
        "the placement-less wire form is stable"
    );
}

// ---------------------------------------------------------------------------
// L1: the door records the placement beside the boolean
// ---------------------------------------------------------------------------

#[test]
fn door_records_a_mirrored_boolean_placement_beside_boolean() {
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
tool = door._BooleanResult({{"solid": {{"kind": "box"}}}})
cut = base - tool
assert "placement" not in cut._node(), cut._node()
mirrored = door.mirror(cut, about=door.Plane.XZ)
node = mirrored._node()
assert node["boolean"] == cut._node()["boolean"], node
assert node["placement"] == {{"x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0, "mirror": "y"}}, node
double = door.mirror(mirrored, about=door.Plane.XZ)
assert double._node() == cut._node(), double._node()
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
        "door mirror check failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("OK"));
}
