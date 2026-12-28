//! HEADREST-1: the loft end-cap chart.
//!
//! Stage 0 measured every excluded cell of `f1/grown/headrest_shoulder_skin`
//! (the table is `loop/geomap/f1__grown__headrest_shoulder_skin/headrest1.json`).
//! The caps' straight `triangle_net` chart did not represent the authored
//! spline ring edge and collapsed its `c` row, so the float trace refused the
//! cap cells and the bands they neighbour with `edge_side_gap`,
//! `off_intersection` and `unmatched_exit`.
//!
//! The fix gives each planar cap triangle its exact chart
//! (`truck_shapeops::boolean::cap_chart`): the authored loop edges are the
//! chart's three UV edges, including the recorded spline `b -> c` span, and no
//! parameter edge collapses. These tests pin the chart's exactness, the small
//! collapsed-fan case, the row outcome and the monocoque cut counts.

#![allow(
    clippy::result_large_err,
    reason = "test helpers forward the kernel's own `Result<LeafSolid, Cause>`; the size is the API's, not the test's"
)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use truck_epistemics::realize::{Cause, CauseInfo};
use truck_shapeops::boolean::cap_chart::triangle_chart;
use truck_shapeops::boolean::nary::carrier_bspline::RationalPatch;
use truck_shapeops::boolean::nary::{LeafSolid, RationalNet, nary_contact, upgrade_contacts};
use truck_shapeops::boolean::nsplit::nary_split;
use truck123d::realize::realize_tree;
use truck123d::test_internals::bd_bridge::{BooleanNode, TreeNode};
use truck123d::test_internals::csg;
use truck123d::test_internals::leaf::{build_leaf, seam_analytic_box_leaf};

const ROW: &str = "f1/grown/headrest_shoulder_skin";
const MIRROR: &str = "f1/grown/headrest_shoulder_mirror_skin";

/// The 19 cells Stage 0 measured on the real row.
const STAGE0_CELLS: &[(usize, u32)] = &[
    (0, 2134),
    (0, 2135),
    (0, 2136),
    (0, 2137),
    (0, 2138),
    (1, 0),
    (1, 12),
    (1, 196),
    (1, 197),
    (1, 198),
    (1, 199),
    (1, 200),
    (1, 201),
    (1, 202),
    (1, 203),
    (1, 204),
    (1, 205),
    (1, 206),
    (1, 207),
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read_text(path: PathBuf) -> String {
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn load_row_fixture(relative: &str) -> TreeNode {
    let path = repo_root().join(relative);
    serde_json::from_str(&read_text(path.clone()))
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn row_tree(row: &str) -> TreeNode {
    let document: serde_json::Value = serde_json::from_str(&read_text(
        repo_root().join("truck123d/tests/fixtures/headrest_rows.json"),
    ))
    .expect("rows.json parses");
    let entry = document
        .get("rows")
        .and_then(serde_json::Value::as_array)
        .and_then(|rows| {
            rows.iter()
                .find(|entry| entry.get("row").and_then(serde_json::Value::as_str) == Some(row))
        })
        .expect("the row exists");
    let spec = entry.get("tree").expect("the row has a tree");
    let mode = spec
        .get("mode")
        .and_then(serde_json::Value::as_str)
        .expect("the row names a mode");
    assert_eq!(mode, "union", "this packet's rows are unions");
    let a = spec
        .get("a")
        .and_then(serde_json::Value::as_str)
        .expect("the row names a");
    let b = spec
        .get("b")
        .and_then(serde_json::Value::as_str)
        .expect("the row names b");
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: truck123d::ModeValue::Add,
            a: Box::new(load_row_fixture(a)),
            b: Box::new(load_row_fixture(b)),
            label: None,
            color: None,
        },
        placement: None,
    }
}

fn collect<F: FnMut(&LeafSolid) -> Result<(), Cause>>(
    node: &TreeNode,
    visit: &mut F,
) -> Result<(), Cause> {
    let normalized = csg::normalize_tree(node).unwrap_or_else(|e| panic!("normalize: {e:?}"));
    fn walk<F: FnMut(&LeafSolid) -> Result<(), Cause>>(
        node: &csg::Csg,
        visit: &mut F,
    ) -> Result<(), Cause> {
        match node {
            csg::Csg::Leaf { recipe, place, .. } => {
                let leaf = build_leaf(recipe, place)?;
                visit(&leaf)
            }
            csg::Csg::Op { args, .. } => {
                for arg in args {
                    walk(arg, visit)?;
                }
                Ok(())
            }
            csg::Csg::Compound { members, .. } => {
                for member in members {
                    walk(member, visit)?;
                }
                Ok(())
            }
        }
    }
    walk(&normalized, visit)
}

fn row_leaves(row: &str) -> Vec<LeafSolid> {
    let mut leaves = Vec::new();
    collect(&row_tree(row), &mut |leaf| {
        leaves.push(leaf.clone());
        Ok(())
    })
    .expect("the row's leaves build");
    leaves
}

fn exclusion_class(detail: &str) -> &'static str {
    if detail.contains("trace crosses the cell") {
        "trace-crossed"
    } else if detail.contains("coincides with another input leaf") {
        "coincident"
    } else if detail.contains("disconnected cover component") {
        "disconnected"
    } else if detail.contains("singular") {
        "singular"
    } else {
        "carrier-refused"
    }
}

/// The authored rational net of the old degenerate cap chart: the `v = 1` row
/// is collapsed onto `c`, so the chart has a zero-length parameter edge.
fn legacy_triangle_net(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> RationalNet {
    RationalNet::from_parts(
        1,
        1,
        vec![0.0, 0.0, 1.0, 1.0], // H-3: unit parameter interval
        vec![0.0, 0.0, 1.0, 1.0], // H-3: unit parameter interval
        vec![a, b, c, c],
        vec![1.0; 4],                             // H-3: unit control weights
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]], // H-3: the legacy loop chart
    )
    .expect("the legacy net is admitted")
}

fn patch(net: &RationalNet) -> RationalPatch {
    let (degree_u, degree_v) = net.degrees();
    RationalPatch::new(
        net.points().to_vec(),
        net.weights().to_vec(),
        degree_u,
        degree_v,
    )
    .expect("the chart is admitted")
}

fn distance(left: [f64; 3], right: [f64; 3]) -> f64 {
    let dx = left[0] - right[0];
    let dy = left[1] - right[1];
    let dz = left[2] - right[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

#[test]
fn the_cap_chart_reproduces_the_legacy_triangle_image() {
    let a = [0.3, -1.2, 2.5]; // H-3: sampled chart corner
    let b = [1.7, 0.4, -0.8]; // H-3: sampled chart corner
    let c = [-2.1, 1.9, 0.6]; // H-3: sampled chart corner
    let chart = triangle_chart([a, b, c], [(&[], &[]), (&[], &[]), (&[], &[])])
        .expect("the plane chart is admitted");
    let legacy = legacy_triangle_net(a, b, c);
    let chart_patch = patch(&chart);
    let legacy_patch = patch(&legacy);
    let scale = a
        .iter()
        .chain(b.iter())
        .chain(c.iter())
        .fold(1.0_f64, |scale, value| scale.max(value.abs())); // H-3: relative bound scale
    let bound = 1.0e-12 * scale; // H-3: relative exactness bound
    for i in 0..=8usize {
        for j in 0..=8usize {
            let u = i as f64 / 8.0; // H-3: sampled chart parameter
            let v = j as f64 / 8.0; // H-3: sampled chart parameter
            if u < v || v >= 1.0 {
                continue;
            }
            let point = chart_patch.eval(u, v).expect("the chart evaluates");
            let denominator = 1.0 - v; // H-3: barycentric reparameterization
            if denominator <= 0.0 {
                continue;
            }
            let legacy_u = (u - v) / denominator; // H-3: same barycentric point in the legacy chart
            let legacy_point = legacy_patch
                .eval(legacy_u, v)
                .expect("the legacy chart evaluates");
            assert!(
                distance(point, legacy_point) <= bound,
                "chart image diverges at ({u}, {v}): {point:?} vs {legacy_point:?}"
            );
        }
    }
}

#[test]
fn the_cap_chart_carries_the_recorded_spline_edge() {
    let a = [0.0, -1.0, 0.0]; // H-3: sampled chart corner
    let b = [0.0, 0.0, 0.0]; // H-3: sampled chart corner
    let c = [1.0, 0.0, 0.0]; // H-3: sampled chart corner
    let controls = [[0.0, 0.0, 0.0], [0.3, 0.7, 0.0], [1.0, 0.0, 0.0]]; // H-3: recorded span
    let weights = [1.0, 1.0, 1.0]; // H-3: unit control weights
    let chart = triangle_chart([a, b, c], [(&[], &[]), (&controls, &weights), (&[], &[])])
        .expect("the spline chart is admitted");
    let chart_patch = patch(&chart);
    let bound = 1.0e-12; // H-3: relative exactness bound on the unit fixture
    for j in 0..=16usize {
        let v = j as f64 / 16.0; // H-3: sampled spline parameter
        let point = chart_patch.eval(1.0, v).expect("the spline edge evaluates");
        let s = 1.0 - v; // H-3: Bernstein complement
        let expected = [
            s * s * controls[0][0] + 2.0 * s * v * controls[1][0] + v * v * controls[2][0],
            s * s * controls[0][1] + 2.0 * s * v * controls[1][1] + v * v * controls[2][1],
            s * s * controls[0][2] + 2.0 * s * v * controls[1][2] + v * v * controls[2][2],
        ]; // H-3: degree-two Bernstein evaluation
        assert!(
            distance(point, expected) <= bound,
            "the chart edge misses the recorded span at v={v}: {point:?} vs {expected:?}"
        );
    }
}

#[test]
fn a_singular_cap_triangle_stays_a_typed_refusal() {
    let chart = triangle_chart(
        [
            [0.0, 0.0, 0.0], // H-3: collinear fixture
            [1.0, 0.0, 0.0], // H-3: collinear fixture
            [2.0, 0.0, 0.0], // H-3: collinear fixture
        ],
        [(&[], &[]), (&[], &[]), (&[], &[])],
    );
    assert!(chart.is_none(), "a collinear cap chart is not fabricated");
}

fn square(z: f64, side: f64) -> Vec<truck123d::ProfileEdge> {
    let h = side * 0.5; // H-3: fixture half-side
    vec![
        truck123d::ProfileEdge::Line {
            a: [-h, -h, z],
            b: [h, -h, z],
        },
        truck123d::ProfileEdge::Line {
            a: [h, -h, z],
            b: [h, h, z],
        },
        truck123d::ProfileEdge::Line {
            a: [h, h, z],
            b: [-h, h, z],
        },
        truck123d::ProfileEdge::Line {
            a: [-h, h, z],
            b: [-h, -h, z],
        },
    ]
}

fn identity_placement() -> csg::Placement {
    let value = serde_json::json!({
        "m": {
            "rows": [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]
        },
        "det_sign": 1,
    });
    serde_json::from_value(value).expect("identity placement")
}

#[test]
fn a_collapsed_fan_cap_crossed_by_a_box_is_decided() {
    // A square loft whose top cap (z = 0) the unit box crosses. The square cap
    // is two triangles sharing a diagonal: the old collapsed chart mapped that
    // diagonal to a parabola while the twin triangle mapped it straight, so the
    // cap refused at R2/R3. The exact chart maps every authored edge straight.
    let loft = truck123d::SolidSpec::Loft {
        sections: vec![square(-2.0, 3.0), square(0.0, 3.0)],
        closed: false,
        reconcile: true,
    };
    let loft_leaf = build_leaf(&csg::Recipe::Solid(loft), &identity_placement())
        .expect("the small loft leaf builds");
    let box_leaf = seam_analytic_box_leaf().expect("the analytic box leaf builds");
    let leaves = vec![loft_leaf, box_leaf];

    let contacts = nary_contact(&leaves).expect("the small case reaches R2");
    let upgraded = upgrade_contacts(&leaves, &contacts);
    let cover = upgraded.cover();
    let excluded: Vec<(usize, u32)> = cover
        .excluded()
        .iter()
        .map(|cell| (cell.leaf(), cell.face()))
        .collect();

    let cap_faces: Vec<u32> = leaves[0]
        .boundary()
        .faces()
        .iter()
        .enumerate()
        .filter_map(|(index, face)| {
            let top = face.loop_().iter().all(|vertex| {
                leaves[0]
                    .boundary()
                    .vertices()
                    .get(*vertex)
                    .is_some_and(|point| point[2] == 0.0)
            });
            top.then_some(index as u32)
        })
        .collect();
    assert!(!cap_faces.is_empty(), "the loft has a top cap");
    for face in cap_faces {
        assert!(
            !excluded.contains(&(0, face)),
            "cap face {face} is decided, not excluded: {excluded:?}"
        );
    }
}

#[test]
#[ignore = "measurement tier: the real row through the graded cover"]
fn the_headrest_row_decides_every_stage0_cell() {
    let leaves = row_leaves(ROW);
    let contacts = nary_contact(&leaves).expect("the row reaches R2");
    let upgraded = upgrade_contacts(&leaves, &contacts);
    let cells: Vec<(usize, u32, &'static str, String)> = upgraded
        .cover()
        .excluded()
        .iter()
        .map(|cell| {
            let detail = cell.witness().detail();
            (
                cell.leaf(),
                cell.face(),
                exclusion_class(detail),
                detail.to_string(),
            )
        })
        .collect();
    for (leaf, face, class, detail) in &cells {
        assert!(
            !STAGE0_CELLS.contains(&(*leaf, *face)),
            "Stage 0 cell {leaf}:{face} is still excluded ({class}): {detail}"
        );
    }
    match nary_split(&leaves, &upgraded) {
        Ok(_) => eprintln!("HEADREST1-ROW row={ROW} stage=R3 ok cells={cells:?}"),
        Err(cause) => eprintln!(
            "HEADREST1-ROW row={ROW} stage={:?} cause={:?} cells={cells:?}",
            cause.kind(),
            cause.evidence().predicate
        ),
    }
}

#[test]
#[ignore = "measurement tier: the mirror row through the graded cover"]
fn the_headrest_mirror_row_reports_its_first_refusing_stage() {
    let leaves = row_leaves(MIRROR);
    let contacts = nary_contact(&leaves).expect("the mirror reaches R2");
    let upgraded = upgrade_contacts(&leaves, &contacts);
    let cells: Vec<(usize, u32, &'static str, String)> = upgraded
        .cover()
        .excluded()
        .iter()
        .map(|cell| {
            let detail = cell.witness().detail();
            (
                cell.leaf(),
                cell.face(),
                exclusion_class(detail),
                detail.to_string(),
            )
        })
        .collect();
    match nary_split(&leaves, &upgraded) {
        Ok(_) => eprintln!("HEADREST1-MIRROR row={MIRROR} stage=R3 ok cells={cells:?}"),
        Err(cause) => eprintln!(
            "HEADREST1-MIRROR row={MIRROR} stage={:?} cause={:?} cells={cells:?}",
            cause.kind(),
            cause.evidence().predicate
        ),
    }
}

#[test]
#[ignore = "measurement tier: the monocoque cut counts"]
fn the_monocoque_cut_keeps_its_face_and_triangle_counts() {
    let tree = TreeNode::Boolean {
        boolean: BooleanNode {
            mode: truck123d::ModeValue::Subtract,
            a: Box::new(load_row_fixture(
                "corpus/ttc/trees/f1/fixtures/mono_skin.json",
            )),
            b: Box::new(load_row_fixture(
                "corpus/ttc/trees/f1/fixtures/mono_cavity.json",
            )),
            label: None,
            color: None,
        },
        placement: None,
    };
    let set = realize_tree(&tree).expect("the monocoque cut constructs");
    let boundary = set.assembled().expect("the cut is one assembled solid");
    let faces = boundary.faces().len();
    let triangles: usize = boundary
        .faces()
        .iter()
        .map(|face| face.loop_().len().saturating_sub(2))
        .sum();
    eprintln!("HEADREST1-MONOCOQUE faces={faces} triangles={triangles}");
    assert_eq!(faces, 3_570, "the cut keeps its face count");
    assert_eq!(triangles, 18_038, "the cut keeps its triangle count");
}
