//! G-8: the trim transposition at its source.
//!
//! A reversed authored face loop must permute its net's `loop_uv` with the same
//! index map, so the authored net keeps naming the vertices it bounds (I-LC).
//! The first test below fails on the base tree: `orient_outward` and
//! `AuthoredK::reverse` reverse the half-edge list but leave `loop_uv` in its
//! old order, which is an exact u<->v transpose on every four-corner band.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test g8_trim_order -- --nocapture
//! ```

use std::path::PathBuf;

use truck_epistemics::realize::{ClaimVerdict, RefusalKind};
use truck_shapeops::boolean::nary::carrier_bspline::RationalPatch;
use truck_shapeops::boolean::nary::{LeafBoundary, LeafFace, RationalNet};
use truck123d::TreeNode;
use truck123d::bd_bridge::{ProfileEdge, SolidSpec};
use truck123d::csg::{Csg, Placement, Recipe, normalize_tree};
use truck123d::realize::leaf::check_leaf;
use truck123d::test_internals::leaf::{LeafSolid, build_leaf};

/// A recorded affine placement (the producer-only constructor is not public).
fn placement(rows: [[f64; 4]; 4], det_sign: i8) -> Placement {
    let value = serde_json::json!({ "m": { "rows": rows }, "det_sign": det_sign });
    serde_json::from_value(value).expect("a recorded placement deserializes")
}

fn identity() -> Placement {
    placement(
        [
            [1.0, 0.0, 0.0, 0.0], // H-3
            [0.0, 1.0, 0.0, 0.0], // H-3
            [0.0, 0.0, 1.0, 0.0], // H-3
            [0.0, 0.0, 0.0, 1.0], // H-3
        ],
        1,
    )
}

/// A reflection in x: determinant `-1`, so `build_authored` reverses every
/// authored face loop after folding the placement into the vertices and nets.
fn mirrored() -> Placement {
    placement(
        [
            [-1.0, 0.0, 0.0, 0.0], // H-3
            [0.0, 1.0, 0.0, 0.0],  // H-3
            [0.0, 0.0, 1.0, 0.0],  // H-3
            [0.0, 0.0, 0.0, 1.0],  // H-3
        ],
        -1,
    )
}

/// A closed square section at height `z`.
fn square(z: f64, side: f64) -> Vec<ProfileEdge> {
    let h = side * 0.5; // H-3
    vec![
        ProfileEdge::Line {
            a: [-h, -h, z], // H-3
            b: [h, -h, z],  // H-3
        },
        ProfileEdge::Line {
            a: [h, -h, z], // H-3
            b: [h, h, z],  // H-3
        },
        ProfileEdge::Line {
            a: [h, h, z],  // H-3
            b: [-h, h, z], // H-3
        },
        ProfileEdge::Line {
            a: [-h, h, z],  // H-3
            b: [-h, -h, z], // H-3
        },
    ]
}

/// An open two-station square loft. Its bands carry degree-`(1, 1)` nets and
/// its caps carry the collapsed triangle net, so both loop shapes are present.
fn open_loft() -> Recipe {
    Recipe::Solid(SolidSpec::Loft {
        sections: vec![square(0.0, 2.0), square(1.0, 2.0)], // H-3
        closed: false,
        reconcile: false,
    })
}

/// The exact patch of one authored net (the leaf builders emit single-span
/// Bezier nets, so the Bernstein patch is the net's own evaluation).
fn net_patch(face: &LeafFace) -> Option<RationalPatch> {
    let net = face.net()?;
    let (degree_u, degree_v) = net.degrees();
    RationalPatch::new(
        net.points().to_vec(),
        net.weights().to_vec(),
        degree_u,
        degree_v,
    )
    .ok()
}

/// `max_k |S(loop_uv[k]) - V[k]|` in model space, over one face.
fn corner_gap(boundary: &LeafBoundary, face: &LeafFace) -> f64 {
    let Some(patch) = net_patch(face) else {
        return f64::INFINITY;
    };
    let Some(net) = face.net() else {
        return f64::INFINITY;
    };
    let loop_ = face.loop_();
    let uv = net.loop_uv();
    if uv.len() != loop_.len() {
        return f64::INFINITY;
    }
    let mut worst = 0.0f64; // H-3
    for (index, &vertex_index) in loop_.iter().enumerate() {
        let Some(vertex) = boundary.vertices().get(vertex_index) else {
            return f64::INFINITY;
        };
        let [u, v] = uv[index];
        let Ok(point) = patch.eval(u, v) else {
            return f64::INFINITY;
        };
        let dx = point[0] - vertex[0];
        let dy = point[1] - vertex[1];
        let dz = point[2] - vertex[2];
        worst = worst.max((dx * dx + dy * dy + dz * dz).sqrt());
    }
    worst
}

#[test]
fn a_reversed_quad_face_keeps_its_loop_uv_on_its_vertices() {
    let recipe = open_loft();
    let leaf = build_leaf(&recipe, &mirrored()).expect("the mirrored open loft builds");
    let boundary = leaf.boundary();
    let mut quads = 0usize;
    for (face_index, face) in boundary.faces().iter().enumerate() {
        if face.net().is_none() || face.loop_().len() != 4 {
            continue;
        }
        quads += 1;
        let gap = corner_gap(boundary, face);
        assert!(
            gap <= 1.0e-9, // H-3
            "reversed quad face {face_index} has corner gap {gap}"
        );
    }
    assert!(quads > 0, "the open loft has netted quad bands");
    // The identity placement is the control: the same recipe must stay
    // consistent without any reversal.
    let control = build_leaf(&recipe, &identity()).expect("the unmirrored open loft builds");
    let control_boundary = control.boundary();
    for face in control_boundary.faces() {
        if face.net().is_some() {
            assert!(
                corner_gap(control_boundary, face) <= 1.0e-9, // H-3
                "the control loft is already loop/chart consistent"
            );
        }
    }
}

#[test]
fn a_reversed_triangle_face_keeps_its_loop_uv_on_its_vertices() {
    let recipe = open_loft();
    let leaf = build_leaf(&recipe, &mirrored()).expect("the mirrored open loft builds");
    let boundary = leaf.boundary();
    let mut triangles = 0usize;
    for (face_index, face) in boundary.faces().iter().enumerate() {
        if face.net().is_none() || face.loop_().len() != 3 {
            continue;
        }
        triangles += 1;
        let gap = corner_gap(boundary, face);
        assert!(
            gap <= 1.0e-9, // H-3
            "reversed triangle face {face_index} has corner gap {gap}"
        );
    }
    assert!(triangles > 0, "the open loft has netted cap triangles");
}

#[test]
fn reversing_a_face_twice_is_the_identity() {
    let recipe = open_loft();
    let (before, after) = truck123d::realize::leaf::g8_reverse_twice_digest(&recipe, &identity())
        .expect("the open loft has a netted face");
    assert_eq!(
        before, after,
        "reversing a face twice must restore the authored K exactly"
    );
}

#[test]
fn check_leaf_refuses_a_transposed_loop_uv() {
    let recipe = open_loft();
    let leaf = build_leaf(&recipe, &identity()).expect("the open loft builds");
    let witness = leaf.witness();
    let original = leaf.boundary().clone();
    let vertices = original.vertices().to_vec();
    let mut faces = Vec::new();
    let mut transposed = false;
    for face in original.faces() {
        let loop_ = face.loop_().to_vec();
        let carriers = face.carriers().to_vec();
        let net = match face.net() {
            Some(net) if !transposed && face.loop_().len() == 4 => {
                let (degree_u, degree_v) = net.degrees();
                let swapped: Vec<[f64; 2]> = net
                    .loop_uv()
                    .iter()
                    .map(|[u, v]| [*v, *u]) // H-3
                    .collect();
                transposed = true;
                Some(
                    RationalNet::from_parts(
                        degree_u,
                        degree_v,
                        net.knots_u().to_vec(),
                        net.knots_v().to_vec(),
                        net.points().to_vec(),
                        net.weights().to_vec(),
                        swapped,
                    )
                    .expect("the transposed loop_uv is admitted"),
                )
            }
            Some(net) => Some(net.clone()),
            None => None,
        };
        faces.push((loop_, carriers, net));
    }
    assert!(transposed, "the loft has a netted quad to transpose");
    let boundary = LeafBoundary::from_parts_with_nets(vertices, faces)
        .expect("the tampered boundary still passes the incidence audit");
    let tampered = LeafSolid::from_boundary(witness, boundary);
    match check_leaf(&tampered, (&recipe, &identity())) {
        ClaimVerdict::Disproven(violation) => {
            assert_eq!(violation.kind, RefusalKind::ClaimRefuted);
            assert!(
                violation.detail.contains("loop/chart mismatch"),
                "the disproof names the loop/chart mismatch: {}",
                violation.detail
            );
        }
        other => panic!("a transposed loop_uv must be disproven: {other:?}"),
    }
}

/// One recorded corpus part (the G-2 real-cut fixtures).
fn corpus_part(name: &str) -> TreeNode {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    match serde_json::from_str::<TreeNode>(&text).expect("a recorded corpus tree parses") {
        part @ TreeNode::Part { .. } => part,
        other => panic!("{name} is not a single part: {other:?}"),
    }
}

/// The authored leaf of one recorded corpus part.
fn real_leaf(name: &str) -> LeafSolid {
    let part = corpus_part(name);
    let csg = normalize_tree(&part).expect("the real part normalizes");
    match csg {
        Csg::Leaf { recipe, place, .. } => {
            build_leaf(&recipe, &place).expect("the real part leaf builds")
        }
        other => panic!("{name} normalized to a non-leaf: {other:?}"),
    }
}

/// L2: the corner-gap and shared-edge side-gap histograms of the real skin and
/// cavity leaves. Measurement only: the side gap is recorded, never refused.
#[test]
fn the_real_mono_leaves_have_measurable_corner_and_side_gaps() {
    for name in ["mono_skin.json", "mono_cavity.json"] {
        let leaf = real_leaf(name);
        let gaps = truck123d::realize::leaf::g8_corner_gap_census(&leaf);
        let max_gap = gaps.iter().map(|(_, gap)| *gap).fold(0.0f64, f64::max); // H-3
        let over_tau = gaps.iter().filter(|(_, gap)| *gap > 0.1).count(); // H-3
        eprintln!(
            "G-8 corner_gap: {name} faces={} max_gap={max_gap:.6e} over_tau={over_tau}",
            gaps.len()
        );
        let census = truck123d::realize::leaf::g8_shared_edge_side_gap_census(&leaf);
        eprintln!(
            "G-8 side_gap: {name} edges={} max_gap={:.6e} over_tau={} histogram={:?}",
            census.edges, census.max_gap, census.over_tau, census.histogram
        );
        let mut band_band = 0usize;
        let mut band_cap = 0usize;
        let mut cap_cap = 0usize;
        let mut band_band_max = 0.0f64; // H-3
        for sample in &census.samples {
            let left = leaf.boundary().faces()[sample.face].loop_().len();
            let right = leaf.boundary().faces()[sample.other_face].loop_().len();
            let is_band_band = left == 4 && right == 4;
            if is_band_band {
                band_band_max = band_band_max.max(sample.gap);
            }
            let over_tau_here = sample.gap > 0.1; // H-3
            if over_tau_here {
                if is_band_band {
                    band_band += 1;
                } else if left == 3 && right == 3 {
                    cap_cap += 1;
                } else {
                    band_cap += 1;
                }
            }
        }
        eprintln!(
            "G-8 side_gap_class: {name} over_tau band_band={band_band} band_cap={band_cap} cap_cap={cap_cap} band_band_max={band_band_max:.6e}"
        );
        for sample in census
            .samples
            .iter()
            .filter(|sample| sample.gap > 0.1) // H-3
            .take(12)
        {
            let left = &leaf.boundary().faces()[sample.face];
            let right = &leaf.boundary().faces()[sample.other_face];
            eprintln!(
                "G-8 side_gap_over: {name} edge=({},{}) face={}({}) other={}({}) gap={:.6e}",
                sample.edge.0,
                sample.edge.1,
                sample.face,
                left.loop_().len(),
                sample.other_face,
                right.loop_().len(),
                sample.gap
            );
        }
        if let Some(worst) = census
            .samples
            .iter()
            .max_by(|left, right| left.gap.total_cmp(&right.gap))
        {
            let a = &leaf.boundary().faces()[worst.face];
            let b = &leaf.boundary().faces()[worst.other_face];
            eprintln!(
                "G-8 side_gap_max: {name} edge=({},{}) face={}({}) other={}({}) gap={:.6e}",
                worst.edge.0,
                worst.edge.1,
                worst.face,
                a.loop_().len(),
                worst.other_face,
                b.loop_().len(),
                worst.gap
            );
        }
        assert!(!gaps.is_empty(), "{name} has netted faces to measure");
    }
}
