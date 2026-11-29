//! Non-uniform `scale` of a placed part.
//!
//! An affine map multiplies every volume by |det|, so these checks are exact
//! identities on the realized (faceted) solids: the scaled part realizes to
//! |sx sy sz| times the unscaled one, and a boolean with a scaled operand
//! equals |det| times the same boolean with the other operand mapped by the
//! inverse scale. Placement: the scale acts in the local frame, before the
//! recorded translation.

use serde_json::{Value, json};
use truck123d::{TreeNode, tree_facts, tree_mesh_triangles};

fn part(solid: Value, at: [f64; 3], scale: Option<[f64; 3]>) -> Value {
    let mut p = json!({ "solid": solid, "x": at[0], "y": at[1], "z": at[2], "rz": 0.0 });
    if let Some(s) = scale {
        p["scale"] = json!(s);
    }
    json!({ "part": p })
}

fn tree(v: Value) -> TreeNode {
    serde_json::from_value(v).expect("the tree parses")
}

fn realized(t: &TreeNode) -> (f64, [[f64; 3]; 2]) {
    let set = truck123d::realize::realize_tree(t).expect("realizes");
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
    let mut bb = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
    for p in vs {
        for k in 0..3 {
            bb[0][k] = bb[0][k].min(p[k]);
            bb[1][k] = bb[1][k].max(p[k]);
        }
    }
    (v, bb)
}

const S: [f64; 3] = [3.0, 1.5, 0.5];

#[test]
fn scaled_primitives_realize_to_det_times_the_unscaled() {
    let det = S[0] * S[1] * S[2];
    for solid in [
        json!({ "kind": "sphere", "radius": 2.0 }),
        json!({ "kind": "cylinder", "radius": 1.0, "height": 3.0, "axis": "z" }),
        json!({ "kind": "cone", "bottom_radius": 1.5, "top_radius": 0.5, "height": 2.0 }),
        json!({ "kind": "box", "length": 1.0, "width": 2.0, "height": 3.0 }),
    ] {
        let (plain, _) = realized(&tree(part(solid.clone(), [0.0; 3], None)));
        let (scaled, _) = realized(&tree(part(solid.clone(), [0.0; 3], Some(S))));
        assert!(
            (scaled - det * plain).abs() <= 1.0e-9 * scaled.abs(),
            "{solid}: scaled {scaled} vs det x plain {}",
            det * plain
        );
    }
}

#[test]
fn the_scale_acts_before_the_translation() {
    let (_, bb) = realized(&tree(part(
        json!({ "kind": "sphere", "radius": 2.0 }),
        [10.0, 0.0, 0.0],
        Some(S),
    )));
    // Semi-axes 6, 3, 1 about (10, 0, 0) (the faceted sphere reaches its poles
    // and equator exactly along the axes).
    for (k, want) in [(0, [4.0, 16.0]), (1, [-3.0, 3.0]), (2, [-1.0, 1.0])] {
        assert!(
            (bb[0][k] - want[0]).abs() < 1.0e-9 && (bb[1][k] - want[1]).abs() < 1.0e-9,
            "axis {k}: {bb:?}"
        );
    }
}

#[test]
fn a_boolean_with_a_scaled_operand_is_the_affine_image() {
    // (S . ball) minus a box  ==  S . (ball minus S^-1 box), volume x det.
    let ball = json!({ "kind": "sphere", "radius": 2.0 });
    let cut = |dims: [f64; 3], at: [f64; 3]| {
        part(
            json!({ "kind": "box", "length": dims[0], "width": dims[1], "height": dims[2] }),
            at,
            None,
        )
    };
    let world = tree(json!({ "boolean": { "mode": "subtract",
        "a": part(ball.clone(), [0.0; 3], Some(S)),
        "b": cut([4.0, 4.0, 4.0], [4.0, 0.0, 0.0]) } }));
    let local = tree(json!({ "boolean": { "mode": "subtract",
        "a": part(ball, [0.0; 3], None),
        "b": cut([4.0 / S[0], 4.0 / S[1], 4.0 / S[2]], [4.0 / S[0], 0.0, 0.0]) } }));
    let (vw, _) = realized(&world);
    let (vl, _) = realized(&local);
    let det = S[0] * S[1] * S[2];
    assert!(
        (vw - det * vl).abs() <= 1.0e-6 * vw,
        "world {vw} vs det x local {}",
        det * vl
    );
}

#[test]
fn the_mesh_path_scales_and_the_rigid_facts_path_refuses() {
    let solid = json!({ "kind": "sphere", "radius": 2.0 });
    let vol = |tris: &[[f64; 9]]| -> f64 {
        tris.iter()
            .map(|t| {
                (t[0] * (t[4] * t[8] - t[5] * t[7]) - t[1] * (t[3] * t[8] - t[5] * t[6])
                    + t[2] * (t[3] * t[7] - t[4] * t[6]))
                    / 6.0
            })
            .sum()
    };
    let plain =
        vol(&tree_mesh_triangles(&tree(part(solid.clone(), [0.0; 3], None)), None).expect("mesh"));
    let scaled_tree = tree(part(solid, [0.0; 3], Some(S)));
    let scaled = vol(&tree_mesh_triangles(&scaled_tree, None).expect("scaled mesh"));
    let det = S[0] * S[1] * S[2];
    assert!(
        (scaled - det * plain).abs() <= 1.0e-9 * scaled.abs(),
        "mesh {scaled} vs {}",
        det * plain
    );
    assert!(
        tree_facts(&scaled_tree).is_err(),
        "the rigid facts path must refuse a scaled part"
    );
}

#[test]
fn an_unscaled_row_serializes_without_a_scale_field() {
    let t = tree(part(
        json!({ "kind": "sphere", "radius": 2.0 }),
        [0.0; 3],
        None,
    ));
    let text = serde_json::to_string(&t).expect("serializes");
    assert!(!text.contains("scale"), "{text}");
}
