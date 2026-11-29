//! Lathe profiles with circular arc edges (the revolve of a bent tube section
//! and of a fillet's corner region).
//!
//! Known answers: a full circle of radius r centred at radius R revolves to a
//! torus of volume 2 pi^2 R r^2; a partial revolve through phi is phi/(2 pi)
//! of it; a quarter-disk region revolves by Pappus. The facts path integrates
//! the arc exactly; the realized leaf is faceted, so its volume lies just
//! below the exact one.

use serde_json::json;
use truck123d::{TreeNode, tree_facts};

fn lathe(profile: serde_json::Value, arc_deg: f64) -> TreeNode {
    serde_json::from_value(json!({ "part": {
        "solid": { "kind": "lathe", "profile": profile, "arc_deg": arc_deg, "start_deg": 0.0 },
        "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0
    } }))
    .expect("the lathe tree parses")
}

fn circle(center: [f64; 2], radius: f64) -> serde_json::Value {
    json!([{ "kind": "arc", "center": center, "radius": radius,
             "start_angle": 0.0, "end_angle": 360.0 }])
}

fn realized_volume(tree: &TreeNode) -> f64 {
    let set = truck123d::realize::realize_tree(tree).expect("the lathe realizes");
    let boundary = set.assembled().expect("one assembled boundary");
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
    volume
}

const PI: f64 = std::f64::consts::PI;

#[test]
fn a_circle_profile_facts_are_the_exact_torus() {
    let (big, small) = (5.0, 1.5);
    let facts = tree_facts(&lathe(circle([big, 0.0], small), 360.0)).expect("facts");
    let exact = 2.0 * PI * PI * big * small * small;
    assert!(
        (facts.volume - exact).abs() <= 1.0e-9 * exact,
        "facts {} exact {exact}",
        facts.volume
    );
}

#[test]
fn a_partial_circle_revolve_facts_scale_with_the_angle() {
    let (big, small) = (5.0, 1.5);
    let facts = tree_facts(&lathe(circle([big, 2.0], small), 90.0)).expect("facts");
    let exact = 0.5 * PI * PI * big * small * small;
    assert!(
        (facts.volume - exact).abs() <= 1.0e-9 * exact,
        "facts {} exact {exact}",
        facts.volume
    );
}

#[test]
fn a_quarter_disk_region_revolves_by_pappus() {
    // The quarter disk {(r, z): r >= R, z >= 0, (r - R)^2 + z^2 <= a^2}:
    // line out, arc back, line down. Area pi a^2 / 4, centroid radius
    // R + 4 a / (3 pi).
    let (big, a) = (4.0, 1.0);
    let profile = json!([
        { "kind": "line", "a": [big, 0.0], "b": [big + a, 0.0] },
        { "kind": "arc", "center": [big, 0.0], "radius": a, "start_angle": 0.0, "end_angle": 90.0 },
        { "kind": "line", "a": [big, a], "b": [big, 0.0] },
    ]);
    let facts = tree_facts(&lathe(profile, 360.0)).expect("facts");
    let exact = 2.0 * PI * (big + 4.0 * a / (3.0 * PI)) * (PI * a * a / 4.0);
    assert!(
        (facts.volume - exact).abs() <= 1.0e-9 * exact,
        "facts {} exact {exact}",
        facts.volume
    );
}

#[test]
fn the_realized_torus_is_the_faceted_torus() {
    let (big, small) = (5.0, 1.5);
    let volume = realized_volume(&lathe(circle([big, 0.0], small), 360.0));
    let exact = 2.0 * PI * PI * big * small * small;
    // A 32-gon section on a 32-step ring under-measures by about
    // 1 - sin(2 pi / 32) * 32 / (2 pi) per direction (0.64 % each).
    assert!(
        volume < exact && volume > 0.98 * exact,
        "realized {volume} exact {exact}"
    );
}

#[test]
fn a_clockwise_arc_is_the_same_curve_reversed() {
    let (big, small) = (5.0, 1.5);
    let ccw = tree_facts(&lathe(circle([big, 0.0], small), 360.0))
        .expect("facts")
        .volume;
    let cw = json!([{ "kind": "arc", "center": [big, 0.0], "radius": small,
                      "start_angle": 360.0, "end_angle": 0.0 }]);
    let cw = tree_facts(&lathe(cw, 360.0)).expect("facts").volume;
    assert!((ccw - cw).abs() <= 1.0e-9 * ccw, "ccw {ccw} cw {cw}");
}
