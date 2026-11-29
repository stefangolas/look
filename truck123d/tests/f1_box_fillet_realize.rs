//! Box edge fillets through the default realize path, lowered to the box
//! minus one corner-region prism per selected edge.
//!
//! Known answers on a 2 x 3 x 4 box: each filleted edge of length L removes
//! r^2 (1 - pi/4) L; the realized arc is chorded, so the removed volume is
//! within the chord allowance of that. An edge set with a shared vertex keeps
//! the recorded fillet leaf (the rounded box with all twelve edges).

use serde_json::json;
use truck123d::TreeNode;

const DIMS: [f64; 3] = [2.0, 3.0, 4.0];

fn fillet_tree(radius: f64, edges: &[([f64; 3], [f64; 3])], x: f64) -> TreeNode {
    let selectors: Vec<serde_json::Value> = edges
        .iter()
        .map(|(a, b)| json!({ "a": a, "b": b }))
        .collect();
    serde_json::from_value(json!({ "fillet": {
        "base": { "part": {
            "solid": { "kind": "box", "length": DIMS[0], "width": DIMS[1], "height": DIMS[2] },
            "x": x, "y": 0.0, "z": 0.0, "rz": 30.0
        } },
        "radius": radius,
        "edges": selectors,
    } }))
    .expect("the fillet tree parses")
}

fn realized(tree: &TreeNode) -> Result<(f64, f64), String> {
    let set = truck123d::realize::realize_tree(tree).map_err(|r| format!("{r:?}"))?;
    let boundary = set.assembled().ok_or("no boundary")?;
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
    let min_x = vertices.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min);
    Ok((volume, min_x))
}

/// The edge of the box along `axis` through the corner signs `(s_i, s_j)`.
fn edge(axis: usize, si: f64, sj: f64) -> ([f64; 3], [f64; 3]) {
    let h = [0.5 * DIMS[0], 0.5 * DIMS[1], 0.5 * DIMS[2]];
    let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut a = [0.0; 3];
    a[i] = si * h[i];
    a[j] = sj * h[j];
    let mut b = a;
    a[axis] = -h[axis];
    b[axis] = h[axis];
    (b, a)
}

fn removed(r: f64, lengths: &[f64]) -> (f64, f64) {
    let pi = std::f64::consts::PI;
    let exact: f64 = lengths.iter().map(|l| r * r * (1.0 - pi / 4.0) * l).sum();
    // The quarter arc is chorded with at least 8 chords.
    let theta = pi / 16.0;
    let slack: f64 = lengths
        .iter()
        .map(|l| 8.0 * 0.5 * r * r * (theta - theta.sin()) * l)
        .sum();
    (exact, slack + 1.0e-9)
}

#[test]
fn four_parallel_edges_remove_the_known_volume() {
    let r = 0.3;
    let edges = [
        edge(0, 1.0, 1.0),
        edge(0, 1.0, -1.0),
        edge(0, -1.0, 1.0),
        edge(0, -1.0, -1.0),
    ];
    let (volume, _) =
        realized(&fillet_tree(r, &edges, 0.0)).expect("four parallel fillets realize");
    let (cut, slack) = removed(r, &[DIMS[0]; 4]);
    let exact = DIMS[0] * DIMS[1] * DIMS[2] - cut;
    assert!(
        (volume - exact).abs() <= slack,
        "volume {volume} exact {exact} slack {slack}"
    );
}

#[test]
fn edges_along_every_axis_without_a_shared_vertex() {
    let r = 0.25;
    // An x edge, a y edge and a z edge pairwise vertex-disjoint.
    let edges = [edge(0, 1.0, 1.0), edge(1, -1.0, 1.0), edge(2, -1.0, -1.0)];
    for &(a, b) in &edges {
        for &(c, d) in &edges {
            if (a, b) != (c, d) {
                assert!(
                    a != c && a != d && b != c && b != d,
                    "test edges share a vertex"
                );
            }
        }
    }
    let (volume, _) = realized(&fillet_tree(r, &edges, 0.0)).expect("mixed-axis fillets realize");
    let (cut, slack) = removed(r, &DIMS);
    let exact = DIMS[0] * DIMS[1] * DIMS[2] - cut;
    assert!(
        (volume - exact).abs() <= slack,
        "volume {volume} exact {exact} slack {slack}"
    );
}

#[test]
fn the_lowered_fillet_is_placed_with_its_box() {
    let r = 0.3;
    let tree = fillet_tree(r, &[edge(2, 1.0, 1.0)], 10.0);
    let (volume, _) = realized(&tree).expect("a placed fillet realizes");
    let (cut, slack) = removed(r, &[DIMS[2]]);
    assert!((volume - (24.0 - cut)).abs() <= slack, "volume {volume}");
    let set = truck123d::realize::realize_tree(&tree).expect("realizes");
    let vertices = set.assembled().expect("boundary").vertices().to_vec();
    let cx = vertices.iter().map(|v| v[0]).sum::<f64>() / vertices.len() as f64;
    assert!(
        (cx - 10.0).abs() < 1.5,
        "the result sits at the placed box, centroid x {cx}"
    );
}

#[test]
fn a_shared_vertex_keeps_the_recorded_fillet_leaf() {
    // Two edges meeting at a corner: no corner blend yet, so the lowering
    // does not apply and the recorded fillet leaf answers (it builds only the
    // all-edge rounded box, so this refuses typed rather than guessing).
    let (a, b) = edge(0, 1.0, 1.0);
    let corner = if a[0] > 0.0 { a } else { b };
    let mut other = corner;
    other[1] = -other[1];
    let tree = fillet_tree(0.3, &[(a, b), (corner, other)], 0.0);
    assert!(
        realized(&tree).is_err(),
        "a shared-vertex set must not be lowered"
    );
}
