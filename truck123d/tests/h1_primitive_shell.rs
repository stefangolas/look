//! Shells of primitives as the door records them (`offset(part, -t,
//! openings=...)` is `part - inner`, the inner primitive shrunk by t and
//! pushed through each opening), realized through the default path.
//!
//! Known answers: a 10^3 box, t = 1, open top: 1000 - 8 x 8 x 9 = 424.
//! A closed box shell (no openings): 1000 - 8^3 = 488. A cylinder r = 3,
//! h = 8, t = 0.5, open top: the 32-gon prism faceting gives
//! 16 sin(pi/16) (r^2 h - (r - t)^2 (h - t)), checked as a bound (see the
//! test).

use serde_json::{Value, json};
use truck123d::TreeNode;

fn part(solid: Value, at: [f64; 3]) -> Value {
    json!({ "part": { "solid": solid, "x": at[0], "y": at[1], "z": at[2], "rz": 0.0 } })
}

fn shell(outer: Value, inner: Value) -> TreeNode {
    serde_json::from_value(json!({ "boolean": { "mode": "subtract", "a": outer, "b": inner } }))
        .expect("the shell tree parses")
}

fn volume(t: &TreeNode) -> f64 {
    let set = truck123d::realize::realize_tree(t).expect("the shell realizes");
    let b = set.assembled().expect("one boundary");
    let vs = b.vertices();
    let mut v = 0.0;
    for f in b.faces() {
        for [i, j, k] in truck_shapeops::boolean::nassemble::triangulate_leaf_face(vs, f) {
            let (a, p, c) = (vs[i], vs[j], vs[k]);
            v += (a[0] * (p[1] * c[2] - p[2] * c[1]) - a[1] * (p[0] * c[2] - p[2] * c[0])
                + a[2] * (p[0] * c[1] - p[1] * c[0]))
                / 6.0;
        }
    }
    v
}

fn cube(side: [f64; 3], at: [f64; 3]) -> Value {
    part(
        json!({ "kind": "box", "length": side[0], "width": side[1], "height": side[2] }),
        at,
    )
}

#[test]
fn an_open_top_box_shell() {
    let v = volume(&shell(
        cube([10.0; 3], [3.0, -2.0, 1.0]),
        cube([8.0, 8.0, 10.0], [3.0, -2.0, 2.0]),
    ));
    assert!((v - 424.0).abs() < 1.0e-9, "volume {v}");
}

#[test]
fn a_closed_box_shell_has_a_cavity() {
    let v = volume(&shell(cube([10.0; 3], [0.0; 3]), cube([8.0; 3], [0.0; 3])));
    assert!((v - 488.0).abs() < 1.0e-9, "volume {v}");
}

#[test]
fn an_open_top_cylinder_shell() {
    let cyl = |r: f64, h: f64, z: f64| {
        part(
            json!({ "kind": "cylinder", "radius": r, "height": h, "axis": "z" }),
            [0.0, 0.0, z],
        )
    };
    let v = volume(&shell(cyl(3.0, 8.0, 0.0), cyl(2.5, 8.0, 0.5)));
    let polygon = 16.0 * (std::f64::consts::PI / 16.0).sin();
    let faceted = polygon * (9.0 * 8.0 - 6.25 * 7.5);
    // The realized cylinder walls are multi-chord band faces, and this
    // measure (each face loop triangulated as one polygon) under-measures a
    // band by up to about 1 % of its share; the planar box shells above are
    // exact. Bound, not equality, until a surface-aware measure lands.
    assert!(
        v <= faceted + 1.0e-9 && v >= 0.99 * faceted,
        "volume {v} faceted {faceted}"
    );
}
