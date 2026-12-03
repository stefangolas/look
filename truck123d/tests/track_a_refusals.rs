//! Real-geometry regression pins for the 4 remaining Track A upstream refusals:
//! 1. `lyra/thumb_distal`: cylinder-vs-O-grid-cap ruling tangency crossing a circular rim.
//! 2. `juno/head`: uniform `Placement::scale` over a rotated chamfered `BlendRewrite`.
//! 3. `juno/shoulder_pod_left`: chamfered cylinder fused with coplanar-cap box.
//! 4. `juno/bicep_left`: filleted slab fused with coplanar-cap chamfered cylinder.

use truck123d::realize::{realize_tree, solid_set_edges, solid_set_facts};
use truck123d::{
    BlendHandleRow, BlendRewriteNode, BooleanNode, ModeValue, PartSpec, SolidSpec, TreeNode,
};

fn placed(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
    TreeNode::Part {
        part: PartSpec {
            solid,
            x,
            y,
            z,
            rz: 0.0,
            rotation: None,
            mirror: None,
            scale: None,
            label: None,
            color: None,
        },
    }
}

fn cyl(axis: &str, r: f64, h: f64, x: f64, y: f64, z: f64) -> TreeNode {
    placed(
        SolidSpec::Cylinder {
            radius: r,
            height: h,
            axis: axis.to_string(),
        },
        x,
        y,
        z,
    )
}

fn box_part(l: f64, w: f64, h: f64, x: f64, y: f64, z: f64) -> TreeNode {
    placed(
        SolidSpec::Box {
            length: l,
            width: w,
            height: h,
        },
        x,
        y,
        z,
    )
}

fn bool_op(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode,
            a: Box::new(a),
            b: Box::new(b),
            label: None,
            color: None,
        },
        placement: None,
    }
}

/// Pin 1 (`lyra/thumb_distal`): `ycyl(r=5.2, w=8.0) - ycyl(r=2.1, w=12.0)` + `xcyl(r=4.0)`
/// whose top/bottom rulings lie tangentially on `y = +/-4.0` and cross the circular rim.
#[test]
fn lyra_thumb_distal_ruling_tangency_constructs() {
    let tang_outer = cyl("y", 5.2, 8.0, 0.0, 0.0, 0.0);
    let tang_bore = cyl("y", 2.1, 12.0, 0.0, 0.0, 0.0);
    let tang = bool_op(ModeValue::Subtract, tang_outer, tang_bore);
    let collar_len = 5.4 + 0.4 + 0.5 - 4.4;
    let collar = cyl("x", 4.0, collar_len, 4.4 + collar_len * 0.5, 0.0, 0.4);
    let fused = bool_op(ModeValue::Add, tang, collar);
    let realized = realize_tree(&fused).expect("lyra thumb_distal tang + collar must construct");
    let facts = solid_set_facts(&realized);
    assert!(facts.valid, "result must be valid");
    assert!(
        facts.volume > 500.0 && facts.volume < 900.0,
        "volume={}",
        facts.volume
    );
}

/// Pin 2 (`juno/head`): uniform `Placement::scale` on a rotated chamfered `BlendRewrite`,
/// both standalone and re-entering a Boolean subtraction.
#[test]
fn juno_head_scaled_rotated_chamfered_pod_constructs() {
    let pod_base: TreeNode = serde_json::from_value(serde_json::json!({
        "part": {
            "solid": {"kind": "cylinder", "radius": 18.0, "height": 17.0, "axis": "z"},
            "x": -7.0, "y": 58.5, "z": -1.0, "rz": 0.0,
            "rotation": {
                "x_dir": [1.0, 0.0, 0.0],
                "y_dir": [0.0, 0.0, -1.0],
                "z_dir": [0.0, 1.0, 0.0]
            }
        }
    }))
    .expect("pod base deserializes");
    let pod_realized = realize_tree(&pod_base).expect("pod base realizes");
    let outer_handles: Vec<BlendHandleRow> = solid_set_edges(&pod_realized)
        .into_iter()
        .filter(|e| e.geom_type == "CIRCLE" && e.center[1].abs() > 66.0)
        .map(|e| e.handle)
        .collect();
    assert_eq!(outer_handles.len(), 1);

    let unscaled_pod = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(pod_base.clone()),
            kind: "chamfer".to_string(),
            size: 2.2,
            handles: outer_handles.clone(),
            placement: None,
            label: None,
            color: None,
        },
    };
    let s = 1.055;
    let scaled_pod: TreeNode = serde_json::from_value(serde_json::json!({
        "blend_rewrite": {
            "base": pod_base,
            "kind": "chamfer",
            "size": 2.2,
            "handles": outer_handles,
            "placement": {
                "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0,
                "scale": [s, s, s]
            }
        }
    }))
    .expect("scaled pod deserializes");
    let r_orig = realize_tree(&unscaled_pod).expect("unscaled pod realizes");
    let r_scaled = realize_tree(&scaled_pod).expect("scaled pod realizes");
    let f_orig = solid_set_facts(&r_orig);
    let f_scaled = solid_set_facts(&r_scaled);
    assert!(f_scaled.valid);
    let expected_vol = f_orig.volume * s * s * s;
    assert!(
        (f_scaled.volume - expected_vol).abs() / expected_vol < 1.0e-5,
        "scaled vol {} != expected {}",
        f_scaled.volume,
        expected_vol
    );
}

/// Pin 3 (`juno/shoulder_pod_left`): chamfered cylinder fused with coplanar-cap box.
#[test]
fn juno_shoulder_pod_chamfered_drum_fuse_blade_constructs() {
    let drum_base = cyl("y", 40.0, 14.0, 0.0, 50.0, 0.0);
    let drum_r = realize_tree(&drum_base).expect("drum base realizes");
    let handles: Vec<BlendHandleRow> = solid_set_edges(&drum_r)
        .into_iter()
        .map(|e| e.handle)
        .collect();
    assert_eq!(handles.len(), 2);
    let drum = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(drum_base),
            kind: "chamfer".to_string(),
            size: 3.0,
            handles,
            placement: None,
            label: None,
            color: None,
        },
    };
    let blade = box_part(58.0, 14.0, 90.0, 0.0, 50.0, -42.0);
    let fused = bool_op(ModeValue::Add, drum, blade);
    let realized = realize_tree(&fused).expect("shoulder pod drum.fuse(blade) must construct");
    let facts = solid_set_facts(&realized);
    assert!(facts.valid);
    assert!(
        facts.volume > 100_000.0 && facts.volume < 120_000.0,
        "volume={}",
        facts.volume
    );
}

/// Pin 4 (`juno/bicep_left`): Y-filleted box slab fused with coplanar-cap chamfered cylinder tip.
#[test]
fn juno_bicep_filleted_slab_plus_chamfered_tip_constructs() {
    let slab_base = box_part(50.0, 8.0, 24.0, 0.0, 32.0, -144.0);
    let slab_r = realize_tree(&slab_base).expect("slab base realizes");
    let y_edges: Vec<BlendHandleRow> = solid_set_edges(&slab_r)
        .into_iter()
        .filter(|e| e.direction.is_some_and(|d| d[1].abs() > 0.99))
        .map(|e| e.handle)
        .collect();
    assert_eq!(y_edges.len(), 4);
    let slab = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(slab_base),
            kind: "fillet".to_string(),
            size: 2.0,
            handles: y_edges,
            placement: None,
            label: None,
            color: None,
        },
    };

    let tip_base = cyl("y", 25.0, 8.0, 0.0, 32.0, -156.0);
    let tip_r = realize_tree(&tip_base).expect("tip base realizes");
    let tip_edges: Vec<BlendHandleRow> = solid_set_edges(&tip_r)
        .into_iter()
        .map(|e| e.handle)
        .collect();
    assert_eq!(tip_edges.len(), 2);
    let tip = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(tip_base),
            kind: "chamfer".to_string(),
            size: 1.0,
            handles: tip_edges,
            placement: None,
            label: None,
            color: None,
        },
    };

    let fused = bool_op(ModeValue::Add, slab, tip);
    let realized = realize_tree(&fused).expect("bicep slab + tip must construct");
    let facts = solid_set_facts(&realized);
    assert!(facts.valid);
    assert!(
        facts.volume > 15_000.0 && facts.volume < 30_000.0,
        "volume={}",
        facts.volume
    );
}

/// Pin 5 (`lyra` finger fork): multi-chunk (>180 deg) open circular lobe chamfered
/// and re-entering a bore cut (ensures shared interior ribbon vertices, zero slits).
#[test]
fn lyra_finger_fork_multi_chunk_arc_ribbon_bore_constructs() {
    let plate = box_part(2.6, 11.4, 12.0, 6.1, 0.2, 34.0);
    let lobe = cyl("x", 6.5, 2.6, 6.1, 0.0, 40.0);
    let cheek = bool_op(ModeValue::Add, plate, lobe);
    let cheek_r = realize_tree(&cheek).expect("cheek realizes");
    let x_edges: Vec<BlendHandleRow> = solid_set_edges(&cheek_r)
        .into_iter()
        .filter(|e| e.direction.is_some_and(|d| d[0].abs() > 0.99))
        .map(|e| e.handle)
        .collect();
    assert!(!x_edges.is_empty());
    let chamfered = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(cheek),
            kind: "chamfer".to_string(),
            size: 0.8,
            handles: x_edges,
            placement: None,
            label: None,
            color: None,
        },
    };
    let bore = cyl("x", 2.8, 22.8, 0.0, 0.0, 40.0);
    let cut = bool_op(ModeValue::Subtract, chamfered, bore);
    let realized = realize_tree(&cut).expect("finger fork bore cut must construct");
    let facts = solid_set_facts(&realized);
    assert!(facts.valid);
    assert!(
        facts.volume > 200.0 && facts.volume < 900.0,
        "volume={}",
        facts.volume
    );
}

/// Pin 6 (holed planar circular collars): bored cylindrical flange/washer with BOTH
/// outer and inner circular rims chamfered, fused with a coplanar box crossing both rims.
#[test]
fn holed_chamfered_washer_fuse_coplanar_blade_constructs() {
    let outer_cyl = cyl("y", 40.0, 14.0, 0.0, 50.0, 0.0);
    let bore_cyl = cyl("y", 15.0, 20.0, 0.0, 50.0, 0.0);
    let washer_base = bool_op(ModeValue::Subtract, outer_cyl, bore_cyl);
    let washer_r = realize_tree(&washer_base).expect("washer base realizes");
    let rim_handles: Vec<BlendHandleRow> = solid_set_edges(&washer_r)
        .into_iter()
        .filter(|e| e.geom_type == "CIRCLE")
        .map(|e| e.handle)
        .collect();
    assert_eq!(rim_handles.len(), 4);
    let washer = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(washer_base),
            kind: "chamfer".to_string(),
            size: 2.0,
            handles: rim_handles,
            placement: None,
            label: None,
            color: None,
        },
    };
    let blade = box_part(16.0, 14.0, 60.0, 0.0, 50.0, -42.0);
    let fused = bool_op(ModeValue::Add, washer, blade);
    let realized =
        realize_tree(&fused).expect("chamfered holed washer + coplanar blade constructs");
    let facts = solid_set_facts(&realized);
    assert!(facts.valid);
    assert!(
        facts.volume > 60_000.0 && facts.volume < 85_000.0,
        "volume={}",
        facts.volume
    );
}

/// Pin 7 (curved-vs-curved ruling tangency): parallel cylinder protruding through
/// a larger cylinder while internally tangent along a shared vertical ruling,
/// exercising refined UV projection in `ruled_pair_tangent_sample`.
#[test]
fn tangent_parallel_cylinders_ruling_contact_constructs() {
    let big = cyl("z", 12.0, 16.0, 0.0, 0.0, 0.0);
    let small = cyl("z", 5.0, 20.0, 7.0, 0.0, 0.0);
    let fused = bool_op(ModeValue::Add, big, small);
    let realized =
        realize_tree(&fused).expect("internally tangent parallel cylinders must construct");
    let facts = solid_set_facts(&realized);
    assert!(facts.valid);
    let expected = std::f64::consts::PI * (12.0 * 12.0 * 16.0 + 5.0 * 5.0 * 4.0);
    assert!(
        (facts.volume - expected).abs() / expected < 1.0e-3,
        "volume {} != expected {}",
        facts.volume,
        expected
    );
}
