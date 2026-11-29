//! The emitted mesh of a fillet row is the filleted solid, not its base.
//!
//! Known answers on a 2 x 2 x 2 box centred at the origin: one filleted edge of
//! length L removes r^2 (1 - pi/4) L; two parallel edges remove twice that.
//! Three edges meeting at a corner remove 3 r^2 (1 - pi/4)(L - r) for the
//! edge strips plus r^3 (1 - pi/6) for the sphere corner. Edges along every
//! axis are covered: a blend frame of either handedness must face outward.
//! The soup must be closed, and its divergence-theorem volume must lie in
//! [exact - 2 tol A, exact]: chords of a convex blend lie inside it, within
//! the tessellation tolerance `tol` of its curved area `A`.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use truck123d::{TreeNode, tree_mesh_triangles};

/// The emit-leg tessellation tolerance (its floor is 1e-3).
const TOL: f64 = 1.0e-3;

fn assert_volume(got: f64, exact: f64, curved_area: f64) {
    let slack = 2.0 * TOL * curved_area;
    assert!(
        got <= exact + 1.0e-9 && got >= exact - slack,
        "volume {got} outside [{} , {exact}]",
        exact - slack
    );
}

fn fillet_tree(radius: f64, edges: &[[[f64; 3]; 2]], x: f64) -> TreeNode {
    let selectors: Vec<serde_json::Value> = edges
        .iter()
        .map(|[a, b]| serde_json::json!({ "a": a, "b": b }))
        .collect();
    let json = serde_json::json!({
        "fillet": {
            "base": { "part": {
                "solid": { "kind": "box", "length": 2.0, "width": 2.0, "height": 2.0 },
                "x": x, "y": 0.0, "z": 0.0, "rz": 0.0
            } },
            "radius": radius,
            "edges": selectors,
        }
    });
    serde_json::from_value(json).expect("the fillet tree parses")
}

fn soup_volume(tris: &[[f64; 9]]) -> f64 {
    tris.iter()
        .map(|t| {
            let (a, b, c) = ([t[0], t[1], t[2]], [t[3], t[4], t[5]], [t[6], t[7], t[8]]);
            (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum()
}

fn bbox_min_x(tris: &[[f64; 9]]) -> f64 {
    tris.iter()
        .flat_map(|t| [t[0], t[3], t[6]])
        .fold(f64::INFINITY, f64::min)
}

const EDGE_X: [[f64; 3]; 2] = [[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0]];
const EDGE_X2: [[f64; 3]; 2] = [[-1.0, 1.0, 1.0], [1.0, 1.0, 1.0]];

#[test]
fn one_filleted_edge_removes_the_known_volume() {
    let r = 0.25;
    let tris = tree_mesh_triangles(&fillet_tree(r, &[EDGE_X], 0.0), Some(TOL))
        .expect("a box edge fillet emits");
    let expected = 8.0 - r * r * (1.0 - FRAC_PI_4) * 2.0;
    assert_volume(soup_volume(&tris), expected, FRAC_PI_2 * r * 2.0);
}

#[test]
fn two_parallel_filleted_edges_remove_twice_the_volume() {
    let r = 0.4;
    let tris = tree_mesh_triangles(&fillet_tree(r, &[EDGE_X, EDGE_X2], 0.0), Some(TOL))
        .expect("two box edge fillets emit");
    let expected = 8.0 - 2.0 * r * r * (1.0 - FRAC_PI_4) * 2.0;
    assert_volume(soup_volume(&tris), expected, 2.0 * FRAC_PI_2 * r * 2.0);
}

fn unmatched_directed_edges(tris: &[[f64; 9]]) -> usize {
    use std::collections::HashMap;
    let key = |x: f64, y: f64, z: f64| {
        (
            (x * 1e7).round() as i64,
            (y * 1e7).round() as i64,
            (z * 1e7).round() as i64,
        )
    };
    let mut uses: HashMap<_, i32> = HashMap::new();
    for t in tris {
        let p = [
            key(t[0], t[1], t[2]),
            key(t[3], t[4], t[5]),
            key(t[6], t[7], t[8]),
        ];
        for i in 0..3 {
            *uses.entry((p[i], p[(i + 1) % 3])).or_default() += 1;
        }
    }
    uses.iter()
        .filter(|((a, b), n)| **n != 1 || uses.get(&(*b, *a)).copied().unwrap_or(0) != 1)
        .count()
}

#[test]
fn edges_along_each_axis_are_closed_and_remove_the_same_volume() {
    let r = 0.25;
    let expected = 8.0 - r * r * (1.0 - FRAC_PI_4) * 2.0;
    for edge in [
        [[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0]],
        [[1.0, -1.0, 1.0], [1.0, 1.0, 1.0]],
        [[1.0, 1.0, -1.0], [1.0, 1.0, 1.0]],
        [[-1.0, 1.0, 1.0], [-1.0, -1.0, 1.0]],
    ] {
        let tris = tree_mesh_triangles(&fillet_tree(r, &[edge], 0.0), Some(TOL))
            .expect("a box edge fillet emits");
        assert_eq!(
            unmatched_directed_edges(&tris),
            0,
            "edge {edge:?} is not closed"
        );
        assert_volume(soup_volume(&tris), expected, FRAC_PI_2 * r * 2.0);
    }
}

#[test]
fn three_edges_at_a_corner_meet_in_a_sphere() {
    let r = 0.25;
    let corner = [1.0, 1.0, 1.0];
    let edges = [
        [[-1.0, 1.0, 1.0], corner],
        [[1.0, -1.0, 1.0], corner],
        [[1.0, 1.0, -1.0], corner],
    ];
    let tris = tree_mesh_triangles(&fillet_tree(r, &edges, 0.0), Some(TOL))
        .expect("a three-edge corner fillet emits");
    assert_eq!(unmatched_directed_edges(&tris), 0);
    let strip = r * r * (1.0 - FRAC_PI_4) * (2.0 - r);
    let expected = 8.0 - 3.0 * strip - r.powi(3) * (1.0 - PI / 6.0);
    let curved = 3.0 * FRAC_PI_2 * r * (2.0 - r) + FRAC_PI_2 * r * r;
    assert_volume(soup_volume(&tris), expected, curved);
}

#[test]
fn the_fillet_mesh_is_placed_by_the_base_frame() {
    let tris = tree_mesh_triangles(&fillet_tree(0.25, &[EDGE_X], 10.0), Some(TOL))
        .expect("a placed fillet emits");
    assert!((bbox_min_x(&tris) - 9.0).abs() < 1.0e-9);
}

#[test]
fn an_edge_the_box_does_not_have_refuses_instead_of_shipping_the_base() {
    let bogus = [[-1.0, 0.0, -1.0], [1.0, 0.0, -1.0]];
    let result = tree_mesh_triangles(&fillet_tree(0.25, &[bogus], 0.0), Some(TOL));
    assert!(result.is_err(), "an unresolvable edge must refuse");
}
