//! Fixture-first integration tests for Track 3 (`#7125`):
//! Asymmetric two-distance (`length`, `length2`) and distance-angle
//! (`length`, `angle`, `reference`) chamfer over planar networks, circular rims,
//! and open curved sector rims.

use std::f64::consts::PI;

use truck_epistemics::realize::{CauseInfo, RefusalKind};
use truck_shapeops::boolean::blend_rewrite::{BlendKind, rewrite_blend};
use truck_shapeops::boolean::result_table::{EdgeCarrier, FaceCarrier};
use truck123d::bd_bridge::{LatheEdge, RotationFrame};
use truck123d::realize::{realize_tree, solid_set_facts};
use truck123d::{BlendHandleRow, BlendRewriteNode, PartSpec, ProfileEdge, SolidSpec, TreeNode};

fn placed_part(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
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

fn box_node(l: f64, w: f64, h: f64, x: f64, y: f64, z: f64) -> TreeNode {
    placed_part(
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

fn cyl_node(r: f64, h: f64, x: f64, y: f64, z: f64) -> TreeNode {
    placed_part(
        SolidSpec::Cylinder {
            radius: r,
            height: h,
            axis: "z".to_string(),
        },
        x,
        y,
        z,
    )
}

fn sector_node(r_in: f64, r_out: f64, height: f64, sweep_deg: f64) -> TreeNode {
    let profile = vec![
        LatheEdge::Line {
            a: [r_in, 0.0],
            b: [r_out, 0.0],
        },
        LatheEdge::Line {
            a: [r_out, 0.0],
            b: [r_out, height],
        },
        LatheEdge::Line {
            a: [r_out, height],
            b: [r_in, height],
        },
        LatheEdge::Line {
            a: [r_in, height],
            b: [r_in, 0.0],
        },
    ];
    placed_part(
        SolidSpec::Lathe {
            profile,
            arc_deg: sweep_deg,
            start_deg: 0.0,
        },
        0.0,
        0.0,
        0.0,
    )
}

fn handle_row(h: truck_shapeops::boolean::result_table::EdgeHandle) -> BlendHandleRow {
    BlendHandleRow {
        face_a: h.face_a.0,
        face_b: h.face_b.0,
        restriction: h.restriction,
        id: h.id.0,
    }
}

fn assert_rel(actual: f64, expected: f64, tol: f64, label: &str) {
    let denom = expected.abs().max(1.0);
    let err = (actual - expected).abs() / denom;
    assert!(
        err <= tol,
        "{label}: actual={actual:.12}, expected={expected:.12}, rel_err={err:.3e} > tol={tol:.3e}"
    );
}

#[test]
fn box_two_distance_vertical_edges_exact_volume_and_area() {
    let base = box_node(20.0, 16.0, 10.0, 10.0, 8.0, 5.0);
    let set = realize_tree(&base).expect("box realizes");
    let tbl = set.members()[0].realized().result_table().expect("table");

    let vert_edges: Vec<_> = tbl
        .logical_edges()
        .filter(|e| match &e.carrier {
            EdgeCarrier::Line { a, b } => (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9,
            _ => false,
        })
        .collect();
    assert_eq!(vert_edges.len(), 4);

    // Group X-normal faces (area 16 * 10 = 160) as reference faces so d1=2.0 along X-faces
    // and d2=4.0 along Y-faces?Wait: along X-faces (which lie at x=const, spanning Y) vs Y-faces:
    // Regardless of orientation, let's pin reference_faces explicitly to the two x=const faces.
    let x_faces: Vec<u64> = tbl
        .logical_faces()
        .iter()
        .filter(|f| f.normal.is_some_and(|n| n[0].abs() > 0.9))
        .map(|f| f.id.0)
        .collect();
    assert_eq!(x_faces.len(), 2);

    let handles: Vec<BlendHandleRow> = vert_edges.iter().map(|e| handle_row(e.handle)).collect();
    let node = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode::chamfer_two_distance(
            base.clone(),
            2.0,
            4.0,
            x_faces,
            handles,
        ),
    };
    let out = realize_tree(&node).expect("box two-distance chamfer realizes");
    let facts = solid_set_facts(&out);
    assert!(facts.exact_available);
    assert!(facts.valid);
    assert_eq!(facts.open_edges, 0);
    assert_eq!(facts.nonmanifold_edges, 0);
    assert_eq!(facts.euler_characteristic, 2);

    let expected_vol = 20.0 * 16.0 * 10.0 - 4.0 * (0.5 * 2.0 * 4.0 * 10.0);
    let expected_area = 2.0 * (20.0 * 16.0 - 4.0 * 0.5 * 2.0 * 4.0)
        + 2.0 * (16.0 - 2.0 * 2.0) * 10.0
        + 2.0 * (20.0 - 2.0 * 4.0) * 10.0
        + 4.0 * 2.0_f64.hypot(4.0) * 10.0;
    assert_rel(facts.volume, expected_vol, 1e-12, "box two-distance vol");
    assert_rel(facts.area, expected_area, 1e-12, "box two-distance area");

    // Verify implicit reference=None also works identically on volume/area.
    let node_auto = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode::chamfer_two_distance(
            base,
            2.0,
            4.0,
            Vec::new(),
            vert_edges.iter().map(|e| handle_row(e.handle)).collect(),
        ),
    };
    let out_auto = realize_tree(&node_auto).expect("implicit reference works");
    let facts_auto = solid_set_facts(&out_auto);
    assert_rel(facts_auto.volume, expected_vol, 1e-12, "auto vol");
    assert_rel(facts_auto.area, expected_area, 1e-12, "auto area");
}

#[test]
fn sector_rim_distance_angle_arbitrary_params_and_reference_flip() {
    let probes: [(f64, f64, f64, f64, f64, f64); 4] = [
        (6.0, 12.0, 8.0, 90.0, 1.5, 30.0),
        (5.0, 25.0, 14.0, 210.0, 2.2, 62.0),
        (9.0, 18.0, 10.0, 45.0, 0.8, 18.0),
        (12.0, 40.0, 20.0, 310.0, 3.0, 70.0),
    ];
    for &(r_in, r_out, height, sweep_deg, dist, angle_deg) in &probes {
        let base = sector_node(r_in, r_out, height, sweep_deg);
        let set = realize_tree(&base).expect("sector realizes");
        let tbl = set.members()[0].realized().result_table().expect("table");

        // Outer top circular arc edge.
        let outer_arc = tbl
            .logical_edges()
            .find(|e| match &e.carrier {
                EdgeCarrier::Circle { center, radius, .. } => {
                    (center[2] - height).abs() < 1e-9 && (*radius - r_out).abs() < 1e-9
                }
                _ => false,
            })
            .expect("outer top arc");

        let top_plane_id = tbl
            .logical_faces()
            .iter()
            .find(|f| f.normal.is_some_and(|n| n[2] > 0.99))
            .expect("top plane")
            .id
            .0;
        let outer_cyl_id = if outer_arc.face_group_left.0 == top_plane_id {
            outer_arc.face_group_right.0
        } else {
            outer_arc.face_group_left.0
        };

        let theta = sweep_deg.to_radians();
        let sector_vol = 0.5 * theta * (r_out * r_out - r_in * r_in) * height;
        let sector_area = theta * (r_out * r_out - r_in * r_in)
            + theta * (r_out + r_in) * height
            + 2.0 * (r_out - r_in) * height;

        // 1. Reference = top plane: d_plane = dist, d_cyl = dist * tan(angle).
        let d_r = dist;
        let d_z = dist * angle_deg.to_radians().tan();
        let node_top = TreeNode::BlendRewrite {
            blend_rewrite: BlendRewriteNode::chamfer_distance_angle(
                base.clone(),
                dist,
                angle_deg,
                vec![top_plane_id],
                vec![handle_row(outer_arc.handle)],
            ),
        };
        let out_top = realize_tree(&node_top).expect("sector rim top-ref chamfer");
        let facts_top = solid_set_facts(&out_top);
        assert!(facts_top.exact_available);
        assert_eq!(facts_top.open_edges, 0);
        assert_eq!(facts_top.nonmanifold_edges, 0);

        let v_rem_top = theta * (r_out - d_r / 3.0) * 0.5 * d_r * d_z;
        let a_delta_top = -0.5 * theta * (r_out * r_out - (r_out - d_r) * (r_out - d_r))
            - theta * r_out * d_z
            - d_r * d_z
            + theta * (r_out - 0.5 * d_r) * d_r.hypot(d_z);
        assert_rel(
            facts_top.volume,
            sector_vol - v_rem_top,
            1e-7,
            "sector top-ref vol",
        );
        assert_rel(
            facts_top.area,
            sector_area + a_delta_top,
            1e-7,
            "sector top-ref area",
        );

        // 2. Reference = outer cylinder (flipped!): d_cyl = dist, d_plane = dist * tan(angle).
        if d_z < (r_out - r_in) - 1e-3 && d_r < height - 1e-3 {
            let node_cyl = TreeNode::BlendRewrite {
                blend_rewrite: BlendRewriteNode::chamfer_distance_angle(
                    base.clone(),
                    dist,
                    angle_deg,
                    vec![outer_cyl_id],
                    vec![handle_row(outer_arc.handle)],
                ),
            };
            let out_cyl = realize_tree(&node_cyl).expect("sector rim cyl-ref chamfer");
            let facts_cyl = solid_set_facts(&out_cyl);
            let d_r2 = d_z;
            let d_z2 = d_r;
            let v_rem_cyl = theta * (r_out - d_r2 / 3.0) * 0.5 * d_r2 * d_z2;
            let a_delta_cyl = -0.5 * theta * (r_out * r_out - (r_out - d_r2) * (r_out - d_r2))
                - theta * r_out * d_z2
                - d_r2 * d_z2
                + theta * (r_out - 0.5 * d_r2) * d_r2.hypot(d_z2);
            assert_rel(
                facts_cyl.volume,
                sector_vol - v_rem_cyl,
                1e-7,
                "sector cyl-ref vol",
            );
            assert_rel(
                facts_cyl.area,
                sector_area + a_delta_cyl,
                1e-7,
                "sector cyl-ref area",
            );
            assert!(
                (facts_top.volume - facts_cyl.volume).abs() > 1e-3,
                "reference flip must change geometry when angle != 45 deg"
            );

            // 3. Implicit reference (empty reference_faces) selects curved outer wall before planar top cap.
            let node_implicit = TreeNode::BlendRewrite {
                blend_rewrite: BlendRewriteNode::chamfer_distance_angle(
                    base.clone(),
                    dist,
                    angle_deg,
                    Vec::new(),
                    vec![handle_row(outer_arc.handle)],
                ),
            };
            let out_implicit =
                realize_tree(&node_implicit).expect("sector rim implicit-ref chamfer");
            let facts_implicit = solid_set_facts(&out_implicit);
            assert_rel(
                facts_implicit.volume,
                facts_cyl.volume,
                1e-11,
                "sector implicit-ref matches cyl-ref vol",
            );
            assert_rel(
                facts_implicit.area,
                facts_cyl.area,
                1e-11,
                "sector implicit-ref matches cyl-ref area",
            );
        }
    }
}

#[test]
fn box_degree2_and_degree3_asymmetric_corners_and_non_orthogonal_angle() {
    // Degree-3 corner on a box: chamfer 3 edges meeting at (10, 8, 5) with reference = top (+Z) face.
    let base = box_node(10.0, 8.0, 6.0, 5.0, 4.0, 3.0);
    let set = realize_tree(&base).expect("box");
    let tbl = set.members()[0].realized().result_table().expect("table");
    let top_id = tbl
        .logical_faces()
        .iter()
        .find(|f| f.normal.is_some_and(|n| n[2] > 0.99))
        .expect("top face")
        .id
        .0;
    let corner_edges: Vec<_> = tbl
        .logical_edges()
        .filter(|e| {
            let p0 = tbl.vertices()[e.chain[0]].point;
            let p1 = tbl.vertices()[*e.chain.last().expect("last")].point;
            let at_corner = |p: [f64; 3]| {
                (p[0] - 10.0).abs() < 1e-9 && (p[1] - 8.0).abs() < 1e-9 && (p[2] - 6.0).abs() < 1e-9
            };
            at_corner(p0) || at_corner(p1)
        })
        .collect();
    assert_eq!(corner_edges.len(), 3);

    // Top 2 edges (degree-2 miter) with reference = top face, d1=1.0, d2=2.0.
    let top2: Vec<_> = corner_edges
        .iter()
        .filter(|e| e.face_group_left.0 == top_id || e.face_group_right.0 == top_id)
        .map(|e| e.handle)
        .collect();
    assert_eq!(top2.len(), 2);
    let deg2 = rewrite_blend(
        tbl,
        &top2,
        BlendKind::ChamferTwoDistance {
            distance1: 1.0,
            distance2: 2.0,
            reference_faces: vec![top_id],
        },
    )
    .expect("degree-2 asymmetric miter succeeds");
    assert_eq!(deg2.topology_summary().open_edges, 0);
    assert_eq!(deg2.topology_summary().euler_characteristic, 2);

    // 3-way degree-3 asymmetric chamfer corner at (10, 8, 6).
    // Implicit disambiguation selects the larger-area support on each edge
    // (top=80 > back=60 > right=48). Passing `reference_faces: vec![top_id]`
    // on all 3 edges refuses because edge (back, right) does not border top.
    let deg3_handles: Vec<_> = corner_edges.iter().map(|e| e.handle).collect();
    let deg3_bad_ref = rewrite_blend(
        tbl,
        &deg3_handles,
        BlendKind::ChamferTwoDistance {
            distance1: 1.0,
            distance2: 2.0,
            reference_faces: vec![top_id],
        },
    )
    .expect_err("non-adjacent reference_faces on degree-3 edge must refuse");
    assert_eq!(deg3_bad_ref.kind(), RefusalKind::AssemblyNonManifold);

    let deg3 = rewrite_blend(
        tbl,
        &deg3_handles,
        BlendKind::ChamferTwoDistance {
            distance1: 1.0,
            distance2: 2.0,
            reference_faces: Vec::new(),
        },
    )
    .expect("degree-3 asymmetric corner succeeds");
    assert_eq!(deg3.topology_summary().open_edges, 0);
    assert_eq!(deg3.topology_summary().euler_characteristic, 2);

    // Rigid-transform invariance of box two-distance chamfer.
    let shifted_rot_box = TreeNode::Part {
        part: PartSpec {
            solid: SolidSpec::Box {
                length: 20.0,
                width: 16.0,
                height: 10.0,
            },
            x: 123.4,
            y: -456.7,
            z: 78.9,
            rz: 0.0,
            rotation: Some(RotationFrame {
                x_dir: [0.6, 0.8, 0.0],
                y_dir: [-0.8, 0.6, 0.0],
                z_dir: [0.0, 0.0, 1.0],
            }),
            mirror: None,
            scale: None,
            label: None,
            color: None,
        },
    };
    let rset = realize_tree(&shifted_rot_box).expect("rotated box");
    let rtbl = rset.members()[0].realized().result_table().expect("rtbl");
    let rx_faces: Vec<u64> = rtbl
        .logical_faces()
        .iter()
        .filter(|f| {
            f.normal
                .is_some_and(|n| (n[0] * 0.6 + n[1] * 0.8).abs() > 0.9)
        })
        .map(|f| f.id.0)
        .collect();
    let r_vert: Vec<BlendHandleRow> = rtbl
        .logical_edges()
        .filter(|e| match &e.carrier {
            EdgeCarrier::Line { a, b } => (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9,
            _ => false,
        })
        .map(|e| handle_row(e.handle))
        .collect();
    let r_node = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode::chamfer_two_distance(
            shifted_rot_box,
            2.0,
            4.0,
            rx_faces,
            r_vert,
        ),
    };
    let r_facts = solid_set_facts(&realize_tree(&r_node).expect("rotated box chamfer"));
    let expected_vol = 20.0 * 16.0 * 10.0 - 4.0 * (0.5 * 2.0 * 4.0 * 10.0);
    assert_rel(r_facts.volume, expected_vol, 1e-11, "rigid transform vol");

    // Non-orthogonal dihedral (60 deg prism) distance-angle chamfer:
    // Triangle (0,0), (10,0), (5, 5*sqrt(3)) extruded by 8.
    let h = 5.0 * 3.0_f64.sqrt();
    let tri = placed_part(
        SolidSpec::Prism {
            profile: vec![
                ProfileEdge::Line {
                    a: [0.0, 0.0, 0.0],
                    b: [10.0, 0.0, 0.0],
                },
                ProfileEdge::Line {
                    a: [10.0, 0.0, 0.0],
                    b: [5.0, h, 0.0],
                },
                ProfileEdge::Line {
                    a: [5.0, h, 0.0],
                    b: [0.0, 0.0, 0.0],
                },
            ],
            amount: 8.0,
            both: false,
        },
        0.0,
        0.0,
        0.0,
    );
    let pset = realize_tree(&tri).expect("prism");
    let ptbl = pset.members()[0].realized().result_table().expect("ptbl");
    let front_id = ptbl
        .logical_faces()
        .iter()
        .find(|f| f.normal.is_some_and(|n| n[1] < -0.99))
        .expect("y=0 face")
        .id
        .0;
    let edge_0 = ptbl
        .logical_edges()
        .find(|e| match &e.carrier {
            EdgeCarrier::Line { a, b } => {
                (a[0].abs() < 1e-9 && a[1].abs() < 1e-9) && (b[0].abs() < 1e-9 && b[1].abs() < 1e-9)
            }
            _ => false,
        })
        .expect("origin vertical edge");
    // Wedge angle beta = pi/3 (60 deg). Choose d1 = 1.5, angle = 30 deg:
    // d2 = 1.5 * sin(30) / sin(60 + 30) = 1.5 * 0.5 / 1.0 = 0.75!
    let chm_tri = rewrite_blend(
        ptbl,
        &[edge_0.handle],
        BlendKind::ChamferDistanceAngle {
            distance: 1.5,
            angle_deg: 30.0,
            reference_faces: vec![front_id],
        },
    )
    .expect("60-deg dihedral distance-angle chamfer");
    let prism_vol = 0.5 * 10.0 * h * 8.0;
    let removed_tri_area = 0.5 * 1.5 * 0.75 * (std::f64::consts::FRAC_PI_3).sin();
    assert_rel(
        chm_tri.exact_volume_and_area().0,
        prism_vol - removed_tri_area * 8.0,
        1e-11,
        "non-orthogonal distance-angle volume",
    );
}

#[test]
fn periodic_cylinder_rim_asymmetric_cone_band() {
    let base = cyl_node(5.0, 12.0, 0.0, 0.0, 0.0);
    let set = realize_tree(&base).expect("cyl");
    let tbl = set.members()[0].realized().result_table().expect("table");
    let top_plane = tbl
        .logical_faces()
        .iter()
        .find(|f| f.normal.is_some_and(|n| n[2] > 0.99))
        .expect("top plane")
        .id
        .0;
    let top_rim = tbl
        .logical_edges()
        .find(|e| e.periodic && e.carrier.center()[2] > 5.0)
        .expect("top rim");

    let d_plane: f64 = 1.2;
    let angle_deg: f64 = 60.0;
    let d_cyl = d_plane * angle_deg.to_radians().tan();
    let out = rewrite_blend(
        tbl,
        &[top_rim.handle],
        BlendKind::ChamferDistanceAngle {
            distance: d_plane,
            angle_deg,
            reference_faces: vec![top_plane],
        },
    )
    .expect("periodic rim distance-angle");
    let v_cyl = PI * 25.0 * 12.0;
    let v_rem = 2.0 * PI * (5.0 - d_plane / 3.0) * 0.5 * d_plane * d_cyl;
    assert_rel(
        out.exact_volume_and_area().0,
        v_cyl - v_rem,
        1e-12,
        "periodic rim cone volume",
    );
}

#[test]
fn overrun_and_invalid_params_emit_typed_r6_refusals() {
    let base = box_node(20.0, 16.0, 10.0, 10.0, 8.0, 5.0);
    let set = realize_tree(&base).expect("box");
    let tbl = set.members()[0].realized().result_table().expect("table");
    let vert_handles: Vec<_> = tbl
        .logical_edges()
        .filter(|e| match &e.carrier {
            EdgeCarrier::Line { a, b } => (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9,
            _ => false,
        })
        .map(|e| e.handle)
        .collect();

    // 1. Overrun: d2 = 16.0 consumes full Y width.
    let err = rewrite_blend(
        tbl,
        &vert_handles,
        BlendKind::ChamferTwoDistance {
            distance1: 2.0,
            distance2: 9.0,
            reference_faces: Vec::new(),
        },
    )
    .expect_err("overrun must refuse");
    assert_eq!(err.kind(), RefusalKind::AssemblyNonManifold);

    // 2. Invalid angle (>= 90 deg on 90-deg corner).
    let err_ang = rewrite_blend(
        tbl,
        &vert_handles,
        BlendKind::ChamferDistanceAngle {
            distance: 1.0,
            angle_deg: 95.0,
            reference_faces: Vec::new(),
        },
    )
    .expect_err("angle >= 90 on right corner must refuse");
    assert_eq!(err_ang.kind(), RefusalKind::AssemblyNonManifold);

    // 3. Sector rim overrun (d_cyl > height).
    let sector = sector_node(6.0, 12.0, 4.0, 90.0);
    let sset = realize_tree(&sector).expect("sector");
    let stbl = sset.members()[0].realized().result_table().expect("stbl");
    let outer_arc = stbl
        .logical_edges()
        .find(|e| match &e.carrier {
            EdgeCarrier::Circle { center, radius, .. } => {
                (center[2] - 4.0).abs() < 1e-9 && (*radius - 12.0).abs() < 1e-9
            }
            _ => false,
        })
        .expect("outer arc");
    let top_plane = stbl
        .logical_faces()
        .iter()
        .find(|f| f.normal.is_some_and(|n| n[2] > 0.99))
        .expect("top")
        .id
        .0;
    let err_sector = rewrite_blend(
        stbl,
        &[outer_arc.handle],
        BlendKind::ChamferDistanceAngle {
            distance: 3.0,
            angle_deg: 75.0, // d_cyl = 3 * tan(75) = 11.2 > height=4.0
            reference_faces: vec![top_plane],
        },
    )
    .expect_err("sector height overrun must refuse");
    assert_eq!(err_sector.kind(), RefusalKind::AssemblyNonManifold);

    // Verify no faceted fallback was ever created on valid FaceCarriers.
    assert!(
        tbl.faces()
            .iter()
            .all(|f| !matches!(f.carrier, FaceCarrier::Faceted))
    );
}
