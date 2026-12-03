//! G-6: mixed line/spline loft leaves carry face nets.
//!
//! Stage 0 measures the 13 mono-downstream bodies that refuse ALONE at R2 and
//! the `track_rod_left` group. The cause is the carrier/net alignment at a
//! recorded run boundary: the ring builder stores one carrier per point, so the
//! trailing carrier of a run is one slot behind the segment that reads it. A
//! mixed section's line segment was therefore read as a spline span that does
//! not exist and stayed `Missing`; reconciliation inserted no point (all
//! sections share one point count).
//!
//! The fix aligns the net and carrier arrays with the recorded edge list: a
//! segment is a line exactly when its endpoints are a recorded line edge, and a
//! spline exactly when they are a consecutive sample pair of a recorded spline.
//! Every net is the exact restriction of a recorded net; nothing is resampled
//! (D9). The final assertions pin the after state, the controls, the exactness
//! control and determinism.

#![allow(
    clippy::result_large_err,
    reason = "test helpers forward the kernel's own `Result<LeafSolid, Cause>`; the size is the API's, not the test's"
)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use truck_epistemics::realize::{Cause, CauseInfo};
use truck_shapeops::boolean::nary::carrier_bspline::RationalPatch;
use truck_shapeops::boolean::nary::{CarrierClass, LeafSolid, nary_contact};
use truck123d::test_internals::{bd_bridge::TreeNode, csg, leaf::build_leaf};

const MIXED: &[&str] = &[
    "wb_lower_fwd",
    "wb_lower_fwd_mirror",
    "wb_lower_aft",
    "wb_lower_aft_mirror",
    "wb_upper_fwd",
    "wb_upper_fwd_mirror",
    "wb_upper_aft",
    "wb_upper_aft_mirror",
    "rack",
    "rack_mirror",
    "hoop",
    "hoop_stay",
    "hoop_stay_mirror",
];

/// The four already-building all-spline bodies (and the two mono controls) pin
/// their pre-fix witnesses: the fix must not change a built leaf.
/// Re-pinned for HEADREST-1 (owner-approved 2026-11-06): its cap charts change every
/// capped leaf's witness on purpose. On the monocoque, all 4,008 faces kept the same
/// fragments, areas and labels (loop/geomap/f1__grown__headrest_shoulder_skin/headrest1.json).
const CONTROLS: &[(&str, u64)] = &[
    ("mono_downstream/blister", 4243447917997298067),
    ("mono_downstream/rim_bead", 10888751710439556528),
    ("mono_downstream/headrest_shoulder", 9276906015093118571),
    (
        "mono_downstream/headrest_shoulder_mirror",
        13569331861109336509,
    ),
    ("mono_skin", 864921054138745566),
    ("mono_cavity", 1110295807538917684),
];

fn fixture_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
        .join("trees")
        .join("f1")
        .join("fixtures")
        .join(relative)
}

fn load_relative(relative: &str) -> TreeNode {
    let path = if Path::new(relative).extension().is_some() {
        fixture_path(relative)
    } else {
        fixture_path(&format!("{relative}.json"))
    };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn load(name: &str) -> TreeNode {
    load_relative(&format!("mono_downstream/{name}"))
}

fn build_node(node: &TreeNode, label: &str) -> Result<LeafSolid, Cause> {
    let normalized = csg::normalize_tree(node).unwrap_or_else(|e| panic!("{label}: {e:?}"));
    match normalized {
        csg::Csg::Leaf { recipe, place, .. } => build_leaf(&recipe, &place),
        other => panic!("{label} is not a leaf: {other:?}"),
    }
}

fn build(name: &str) -> Result<LeafSolid, Cause> {
    build_node(&load(name), name)
}

fn build_relative(relative: &str) -> Result<LeafSolid, Cause> {
    build_node(&load_relative(relative), relative)
}

/// `(spline_faces, with_net, missing)` over one leaf's authored faces.
fn census(leaf: &LeafSolid) -> (usize, usize, usize) {
    let mut spline = 0usize;
    let mut with_net = 0usize;
    let mut missing = 0usize;
    for face in leaf.boundary().faces() {
        if !face.carriers().contains(&CarrierClass::Spline) {
            continue;
        }
        spline += 1;
        if face.net().is_some() {
            with_net += 1;
        } else {
            missing += 1;
        }
    }
    (spline, with_net, missing)
}

fn r2_verdict(leaf: &LeafSolid) -> Result<(), String> {
    match nary_contact(std::slice::from_ref(leaf)) {
        Ok(_) => Ok(()),
        Err(cause) => Err(format!(
            "backing={:?} kind={:?} predicate={:?}",
            cause.backing(),
            cause.kind(),
            cause.evidence().predicate
        )),
    }
}

/// Every leaf part under a recorded node, depth-first in script order, with a
/// path label for the report.
fn collect_parts(node: &TreeNode, path: &str, out: &mut Vec<(String, TreeNode)>) {
    match node {
        TreeNode::Part { .. } => out.push((path.to_string(), node.clone())),
        TreeNode::Group { group, .. } => {
            for (index, child) in group.iter().enumerate() {
                collect_parts(child, &format!("{path}/{index}"), out);
            }
        }
        TreeNode::Boolean { boolean, .. } => {
            collect_parts(&boolean.a, &format!("{path}/a"), out);
            collect_parts(&boolean.b, &format!("{path}/b"), out);
        }
        TreeNode::Fillet { fillet } => {
            collect_parts(&fillet.base, &format!("{path}/base"), out);
        }
        TreeNode::BlendRewrite { blend_rewrite } => {
            collect_parts(&blend_rewrite.base, &format!("{path}/base"), out);
        }
        TreeNode::ShellRewrite { shell_rewrite } => {
            collect_parts(&shell_rewrite.base, &format!("{path}/base"), out);
        }
        TreeNode::SkipMarker { .. } => {}
    }
}

/// L4: every net evaluates back to the authored loop vertices at its own
/// `loop_uv` corners. Returns the maximum relative deviation over the leaf.
fn net_corner_deviation(leaf: &LeafSolid) -> f64 {
    let vertices = leaf.boundary().vertices();
    let mut scale = 1.0f64;
    for vertex in vertices {
        for coordinate in vertex {
            scale = scale.max(coordinate.abs());
        }
    }
    let mut worst = 0.0f64;
    for face in leaf.boundary().faces() {
        let Some(net) = face.net() else {
            continue;
        };
        let (degree_u, degree_v) = net.degrees();
        let patch = RationalPatch::new(
            net.points().to_vec(),
            net.weights().to_vec(),
            degree_u,
            degree_v,
        )
        .expect("the authored band net admits a rational patch");
        for (slot, uv) in net.loop_uv().iter().enumerate() {
            let expected = vertices[face.loop_()[slot]];
            let actual = patch
                .eval(uv[0], uv[1])
                .expect("the authored net evaluates");
            let distance = ((actual[0] - expected[0]).powi(2)
                + (actual[1] - expected[1]).powi(2)
                + (actual[2] - expected[2]).powi(2))
            .sqrt();
            worst = worst.max(distance / scale);
        }
    }
    worst
}

#[test]
fn the_13_mixed_bodies_build_with_exact_nets_and_the_controls_are_unchanged() {
    let mut stage0 = Vec::new();
    for name in MIXED {
        let leaf = build(name).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let (spline, with_net, missing) = census(&leaf);
        assert_eq!(
            missing, 0,
            "{name}: {spline} spline faces, {with_net} with net, {missing} missing"
        );
        assert_eq!(spline, with_net, "{name}: every spline face carries a net");
        let verdict = r2_verdict(&leaf);
        assert!(
            verdict.is_ok(),
            "{name}: R2 single-leaf refused: {verdict:?}"
        );

        // Determinism 2x (L5).
        let again = build(name).unwrap_or_else(|e| panic!("{name} second build: {e:?}"));
        assert_eq!(again.witness(), leaf.witness(), "{name}: witness is stable");
        assert_eq!(census(&again), census(&leaf), "{name}: census is stable");

        // L4 exactness: the band net reproduces the authored loop corners.
        let deviation = net_corner_deviation(&leaf);
        assert!(
            deviation <= 1.0e-12, // H-3: exactness bound (L4)
            "{name}: net corner deviation {deviation:e} exceeds 1e-12"  // H-3: exactness bound (L4)
        );

        stage0.push(format!(
            "{name}: spline_faces={spline} with_net={with_net} missing={missing} \
             r2=CONSTRUCTED witness={} deviation={deviation:e}",
            leaf.witness()
        ));
    }
    for line in &stage0 {
        eprintln!("G6 {}", line);
    }

    for (relative, expected) in CONTROLS {
        let leaf = build_relative(relative).unwrap_or_else(|e| panic!("{relative}: {e:?}"));
        let (spline, with_net, missing) = census(&leaf);
        assert_eq!(
            missing, 0,
            "{relative}: a control leaf gained a missing net"
        );
        assert_eq!(spline, with_net, "{relative}: control net census");
        assert!(r2_verdict(&leaf).is_ok(), "{relative}: control R2 refused");
        if *expected != 0 {
            assert_eq!(
                leaf.witness(),
                *expected,
                "{relative}: a built leaf's witness changed"
            );
        }
        eprintln!(
            "G6 control {relative}: spline_faces={spline} with_net={with_net} missing={missing} \
             witness={}",
            leaf.witness()
        );
    }
}

#[test]
fn a_synthetic_netless_spline_ring_still_refuses() {
    // D9 negative control: a spline recorded only as interpolation samples
    // (no net) is ring-closed by the authored chord but its spline faces stay
    // netless, so R2 still names the missing field. Nothing is re-derived.
    let tree: TreeNode = serde_json::from_value(serde_json::json!({
        "part": {
            "solid": {
                "kind": "loft",
                "closed": false,
                "sections": [
                    [{"kind": "spline", "points": [
                        [-1.0, -1.0, 0.0], [1.0, -1.0, 0.0],
                        [1.0, 1.0, 0.0], [-1.0, 0.0, 0.0]
                    ]}],
                    [{"kind": "spline", "points": [
                        [-1.0, -1.0, 2.0], [1.0, -1.0, 2.0],
                        [1.0, 1.0, 2.0], [-1.0, 0.0, 2.0]
                    ]}]
                ]
            },
            "x": 0.0,
            "y": 0.0,
            "z": 0.0
        }
    }))
    .expect("the synthetic tree parses");
    let leaf = build_node(&tree, "synthetic-netless").expect("the authored chord closes the ring");
    let (spline, with_net, missing) = census(&leaf);
    assert!(spline > 0, "the synthetic ring has spline faces");
    assert!(
        missing > 0,
        "the netless band spline faces stay missing (spline={spline} with_net={with_net})"
    );
    let refusal = r2_verdict(&leaf).expect_err("a netless spline ring must still refuse");
    assert!(
        refusal.contains("missing field") && refusal.contains("rational control net"),
        "the refusal names the missing field: {refusal}"
    );
    eprintln!("G6 negative control: {refusal}");
}

#[test]
fn the_track_rod_group_leaves_no_missing_net() {
    let tree = load_relative("track_rod_left");
    let mut parts = Vec::new();
    collect_parts(&tree, "track_rod_left", &mut parts);
    assert!(!parts.is_empty(), "the recorded group has parts");
    let mut with_spline = 0usize;
    for (label, part) in &parts {
        let leaf = build_node(part, label).unwrap_or_else(|e| panic!("{label}: {e:?}"));
        let (spline, with_net, missing) = census(&leaf);
        if spline == 0 {
            continue;
        }
        with_spline += 1;
        assert_eq!(
            missing, 0,
            "{label}: spline_faces={spline} with_net={with_net} missing={missing}"
        );
        let verdict = r2_verdict(&leaf);
        assert!(
            verdict.is_ok(),
            "{label}: R2 single-leaf refused: {verdict:?}"
        );
        let again = build_node(part, label).unwrap_or_else(|e| panic!("{label} second: {e:?}"));
        assert_eq!(
            again.witness(),
            leaf.witness(),
            "{label}: witness is stable"
        );
        assert_eq!(census(&again), census(&leaf), "{label}: census is stable");
        let deviation = net_corner_deviation(&leaf);
        assert!(
            deviation <= 1.0e-12, // H-3: exactness bound (L4)
            "{label}: net corner deviation {deviation:e} exceeds 1e-12"  // H-3: exactness bound (L4)
        );
        eprintln!(
            "G6 track {label}: spline_faces={spline} with_net={with_net} missing={missing} \
             r2=CONSTRUCTED witness={} deviation={deviation:e}",
            leaf.witness()
        );
    }
    assert!(with_spline > 0, "the group contains a spline leaf");
}
