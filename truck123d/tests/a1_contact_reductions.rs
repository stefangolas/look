//! Contact cases the long-tail reductions create, realized through the default
//! pipeline (`realize_tree`) with known answers.
//!
//! 1. A box minus the prism of a fillet corner region (a line/arc profile):
//!    the prism's two strips lie in the box's faces by construction, and its
//!    end caps lie in the box's end faces (or pass through them).
//!    Exact volume: 8 - r^2 (1 - pi/4) L.
//! 2. A slab united with a cylinder that touches the slab's top face from the
//!    inside along a whole line (the tangent contact of a shell neighborhood).
//!    Exact volume: slab + half the cylinder.
//!
//! The realized boundary is faceted, so the volume is compared within the
//! chord deficit of its arcs. The volume is the census measure (each face's
//! loop triangulated), which is only valid while curved faces stay one facet
//! per face; a merged curved band is under-measured by it, so cases where a
//! cylinder crosses both faces of a slab are not checked here.

use serde_json::json;
use truck123d::TreeNode;

fn part(solid: serde_json::Value, x: f64, y: f64, z: f64) -> serde_json::Value {
    json!({ "part": { "solid": solid, "x": x, "y": y, "z": z, "rz": 0.0 } })
}

fn boolean(mode: &str, a: serde_json::Value, b: serde_json::Value) -> TreeNode {
    serde_json::from_value(json!({ "boolean": { "mode": mode, "a": a, "b": b } }))
        .expect("the boolean tree parses")
}

/// The prism of the corner region of the box edge along x at (y, z) = (-1, -1):
/// the corner minus the quarter disk of radius `r` tangent to both faces,
/// profiled in the plane x = `x0` and extruded `length` along +x.
fn corner_prism(r: f64, x0: f64, length: f64) -> serde_json::Value {
    let p0 = [x0, -1.0, -1.0];
    let p1 = [x0, -1.0 + r, -1.0];
    let p2 = [x0, -1.0, -1.0 + r];
    part(
        json!({
            "kind": "prism",
            "amount": length,
            "profile": [
                { "kind": "line", "a": p0, "b": p1 },
                { "kind": "arc", "center": [x0, -1.0 + r, -1.0 + r], "radius": r,
                  "normal": [-1.0, 0.0, 0.0], "x_dir": [0.0, 0.0, -1.0],
                  "start_angle": 0.0, "end_angle": 90.0 },
                { "kind": "line", "a": p2, "b": p0 },
            ],
        }),
        0.0,
        0.0,
        0.0,
    )
}

fn box2() -> serde_json::Value {
    part(
        json!({ "kind": "box", "length": 2.0, "width": 2.0, "height": 2.0 }),
        0.0,
        0.0,
        0.0,
    )
}

/// The faceted volume of the realized boundary, or the refusal text.
fn realized_volume(tree: &TreeNode) -> Result<(f64, usize), String> {
    let set = truck123d::realize::realize_tree(tree).map_err(|r| format!("{r:?}"))?;
    let boundary = set.assembled().ok_or("no assembled boundary")?;
    let vertices = boundary.vertices();
    let mut volume = 0.0;
    for face in boundary.faces() {
        for [i, j, k] in truck_shapeops::boolean::nassemble::triangulate_leaf_face(vertices, face) {
            let (a, b, c) = (vertices[i], vertices[j], vertices[k]);
            volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
        }
    }
    Ok((volume, boundary.faces().len()))
}

fn quarter_chord_slack(r: f64, length: f64) -> f64 {
    // A quarter arc realized with at least 8 chords: the area between arc and
    // chords is at most 8 (r^2 / 2)(theta - sin theta), theta = pi / 16.
    let theta = std::f64::consts::PI / 16.0;
    8.0 * 0.5 * r * r * (theta - theta.sin()) * length
}

#[test]
fn box_minus_corner_prism_with_coplanar_caps() {
    let r = 0.25;
    let tree = boolean("subtract", box2(), corner_prism(r, -1.0, 2.0));
    let (volume, faces) = realized_volume(&tree).expect("the corner cut constructs");
    let exact = 8.0 - r * r * (1.0 - std::f64::consts::FRAC_PI_4) * 2.0;
    let slack = quarter_chord_slack(r, 2.0) + 1.0e-9;
    assert!(
        (volume - exact).abs() <= slack,
        "volume {volume} exact {exact} slack {slack}"
    );
    assert!(faces >= 7, "faces {faces}");
}

#[test]
fn box_minus_corner_prism_passing_through_the_end_faces() {
    let r = 0.25;
    let tree = boolean("subtract", box2(), corner_prism(r, -1.5, 3.0));
    let (volume, _) = realized_volume(&tree).expect("the through corner cut constructs");
    let exact = 8.0 - r * r * (1.0 - std::f64::consts::FRAC_PI_4) * 2.0;
    let slack = quarter_chord_slack(r, 2.0) + 1.0e-9;
    assert!(
        (volume - exact).abs() <= slack,
        "volume {volume} exact {exact} slack {slack}"
    );
}

#[test]
fn slab_union_cylinder_touching_its_top_face_from_inside() {
    // Slab [0, 2] x [0, 0.5] x [0, 1]; cylinder of radius 0.5 on the z axis
    // through (1, 0): it touches y = 0.5 along the line (1, 0.5, z).
    let slab = part(
        json!({ "kind": "box", "length": 2.0, "width": 0.5, "height": 1.0 }),
        1.0,
        0.25,
        0.5,
    );
    let cylinder = part(
        json!({ "kind": "cylinder", "radius": 0.5, "height": 1.0, "axis": "z" }),
        1.0,
        0.0,
        0.5,
    );
    let tree = boolean("union", slab, cylinder);
    let (volume, _) = realized_volume(&tree).expect("the tangent union constructs");
    // The realized cylinder is the 32-gon prism, whose lower half has area
    // 8 r^2 sin(pi / 16); the union is exact on that faceting.
    let faceted = 1.0 + 8.0 * 0.25 * (std::f64::consts::PI / 16.0).sin();
    assert!(
        (volume - faceted).abs() <= 1.0e-7,
        "volume {volume} faceted {faceted}"
    );
}
