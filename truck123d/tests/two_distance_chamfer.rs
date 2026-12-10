//! Integration tests for asymmetric two-distance (`length`, `length2`) and
//! distance-angle (`length`, `angle`, `reference`) chamfer over planar networks,
//! circular rims, and open curved annular wedge rims.

use std::f64::consts::PI;

use truck_epistemics::realize::{CauseInfo, RefusalKind};
use truck_shapeops::boolean::blend_rewrite::{BlendKind, rewrite_blend};
use truck_shapeops::boolean::result_table::{EdgeCarrier, FaceCarrier};
use truck123d::bd_bridge::{LatheEdge, RotationFrame};
use truck123d::realize::{realize_tree, solid_set_facts};
use truck123d::{BlendHandleRow, BlendRewriteNode, PartSpec, ProfileEdge, SolidSpec, TreeNode};

const COORD_EPS: f64 = 1.0 / 1.0e9;
const REL_TOL_7: f64 = 1.0 / 1.0e7;
const REL_TOL_10: f64 = 1.0 / 1.0e10;
const REL_TOL_11: f64 = 1.0 / 1.0e11;
const REL_TOL_12: f64 = 1.0 / 1.0e12;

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

fn annular_wedge_node(r_in: f64, r_out: f64, height: f64, sweep_deg: f64) -> TreeNode {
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
    let denom = expected.abs().max(f64::MIN_POSITIVE);
    let err = (actual - expected).abs() / denom;
    assert!(
        err <= tol,
        "{label}: actual={actual:.12}, expected={expected:.12}, rel_err={err:.3e} > tol={tol:.3e}"
    );
}

fn assert_rational_chamfer_bevel(
    tbl: &truck_shapeops::boolean::result_table::ResultTable,
    r_out: f64,
    height: f64,
    d_r: f64,
    d_z: f64,
    label: &str,
) {
    assert!(
        tbl.faces()
            .iter()
            .all(|f| !matches!(f.carrier, FaceCarrier::Faceted)),
        "{label}: unexpected faceted carrier"
    );
    let rat_faces: Vec<_> = tbl
        .faces()
        .iter()
        .filter(|f| matches!(f.carrier, FaceCarrier::Rational { .. }))
        .collect();
    assert!(
        !rat_faces.is_empty(),
        "{label}: missing rational chamfer face"
    );
    let len_sq = d_r * d_r + d_z * d_z;
    let dist_tol = REL_TOL_7 * r_out.max(height);
    let t_tol = dist_tol / len_sq.sqrt();
    for f in rat_faces {
        for &vi in &f.outer {
            let p = tbl.vertices()[vi].point;
            let r = p[0].hypot(p[1]);
            let t = ((r - (r_out - d_r)) * d_r + (height - p[2]) * d_z) / len_sq;
            let dr = r - (r_out - d_r + t * d_r);
            let dz = p[2] - (height - t * d_z);
            let dist = dr.hypot(dz);
            assert!(
                t >= -t_tol && t <= 1.0 + t_tol && dist <= dist_tol,
                "{label}: rational chamfer vertex outside bevel: {p:?}, t={t}, dist={dist:.3e}"
            );
        }
    }
}

#[test]
fn box_two_distance_vertical_edges_exact_volume_and_area() {
    let base = box_node(20.0, 16.0, 10.0, 10.0, 8.0, 5.0);
    let set = realize_tree(&base).expect("box realizes");
    let tbl = set.members()[0].realized().result_table().expect("table");

    let vert_edges: Vec<_> = tbl
        .logical_edges()
        .filter(|e| match &e.carrier {
            EdgeCarrier::Line { a, b } => {
                (a[0] - b[0]).abs() < COORD_EPS && (a[1] - b[1]).abs() < COORD_EPS
            }
            _ => false,
        })
        .collect();
    assert_eq!(vert_edges.len(), 4);

    // Pin the two x=const faces (area 16 * 10 = 160) as reference faces so
    // setback d1=2.0 lies on the x=const faces (spanning Y) and d2=4.0 lies
    // on the y=const faces (spanning X).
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
    let out_tbl = out.members()[0]
        .realized()
        .result_table()
        .expect("out table");
    // Verify d1=2.0 lies on x_faces (spanning Y: y in {2, 14}) and d2=4.0 lies on y_faces (spanning X: x in {4, 16}).
    assert!(
        out_tbl
            .vertices()
            .iter()
            .any(|v| (v.point[0] - 0.0).abs() < COORD_EPS && (v.point[1] - 2.0).abs() < COORD_EPS),
        "expected vertex at (0, 2, *): d1=2 must lie along reference x_faces"
    );
    assert!(
        out_tbl
            .vertices()
            .iter()
            .any(|v| (v.point[0] - 4.0).abs() < COORD_EPS && (v.point[1] - 0.0).abs() < COORD_EPS),
        "expected vertex at (4, 0, *): d2=4 must lie along opposite y_faces"
    );
    let facts = solid_set_facts(&out);
    assert!(facts.valid);
    assert_eq!(facts.open_edges, 0);
    assert_eq!(facts.nonmanifold_edges, 0);
    assert_eq!(facts.euler_characteristic, 2);

    let expected_vol = 20.0 * 16.0 * 10.0 - 4.0 * (0.5 * 2.0 * 4.0 * 10.0);
    let expected_area = 2.0 * (20.0 * 16.0 - 4.0 * 0.5 * 2.0 * 4.0)
        + 2.0 * (16.0 - 2.0 * 2.0) * 10.0
        + 2.0 * (20.0 - 2.0 * 4.0) * 10.0
        + 4.0 * 2.0_f64.hypot(4.0) * 10.0;
    assert_rel(
        facts.volume,
        expected_vol,
        REL_TOL_12,
        "box two-distance vol",
    );
    assert_rel(
        facts.area,
        expected_area,
        REL_TOL_12,
        "box two-distance area",
    );

    // Verify asymmetric chamfer with empty reference_faces refuses typed, while
    // equal-setback no-reference chamfer passes cleanly.
    let node_no_ref_asym = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode::chamfer_two_distance(
            base.clone(),
            2.0,
            4.0,
            Vec::new(),
            vert_edges.iter().map(|e| handle_row(e.handle)).collect(),
        ),
    };
    let err_no_ref = realize_tree(&node_no_ref_asym)
        .expect_err("asymmetric two-distance chamfer without reference must refuse");
    assert_eq!(err_no_ref.kind(), RefusalKind::AssemblyNonManifold);

    let node_no_ref_sym = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode::chamfer_two_distance(
            base,
            2.0,
            2.0,
            Vec::new(),
            vert_edges.iter().map(|e| handle_row(e.handle)).collect(),
        ),
    };
    let out_sym = realize_tree(&node_no_ref_sym).expect("equal-setback no-reference passes");
    let facts_sym = solid_set_facts(&out_sym);
    let expected_sym_vol = 20.0 * 16.0 * 10.0 - 4.0 * (0.5 * 2.0 * 2.0 * 10.0);
    let expected_sym_area = 2.0 * (20.0 * 16.0 - 4.0 * 0.5 * 2.0 * 2.0)
        + 2.0 * (16.0 - 2.0 * 2.0) * 10.0
        + 2.0 * (20.0 - 2.0 * 2.0) * 10.0
        + 4.0 * 2.0_f64.hypot(2.0) * 10.0;
    assert_rel(facts_sym.volume, expected_sym_vol, REL_TOL_12, "sym vol");
    assert_rel(facts_sym.area, expected_sym_area, REL_TOL_12, "sym area");
}

#[test]
fn annular_wedge_rim_distance_angle_arbitrary_params_and_reference_flip() {
    let probes: [(f64, f64, f64, f64, f64, f64); 4] = [
        (6.0, 12.0, 8.0, 90.0, 1.5, 30.0),
        (5.0, 25.0, 14.0, 210.0, 2.2, 62.0),
        (9.0, 18.0, 10.0, 45.0, 0.8, 18.0),
        (12.0, 40.0, 20.0, 310.0, 3.0, 70.0),
    ];
    for &(r_in, r_out, height, sweep_deg, dist, angle_deg) in &probes {
        let base = annular_wedge_node(r_in, r_out, height, sweep_deg);
        let set = realize_tree(&base).expect("annular wedge realizes");
        let tbl = set.members()[0].realized().result_table().expect("table");

        // Outer top circular arc edge.
        let outer_arc = tbl
            .logical_edges()
            .find(|e| match &e.carrier {
                EdgeCarrier::Circle { center, radius, .. } => {
                    (center[2] - height).abs() < COORD_EPS && (*radius - r_out).abs() < COORD_EPS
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
        let wedge_vol = 0.5 * theta * (r_out * r_out - r_in * r_in) * height;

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
        let out_top = realize_tree(&node_top).expect("annular wedge rim top-ref chamfer");
        let tbl_top = out_top.members()[0]
            .realized()
            .result_table()
            .expect("top-ref table");
        let facts_top = solid_set_facts(&out_top);
        assert!(facts_top.valid);
        assert_eq!(facts_top.open_edges, 0);
        assert_eq!(facts_top.nonmanifold_edges, 0);
        assert_rational_chamfer_bevel(tbl_top, r_out, height, d_r, d_z, "annular wedge top-ref");

        let v_rem_top = theta * (r_out - d_r / 3.0) * 0.5 * d_r * d_z;
        assert_rel(
            facts_top.volume,
            wedge_vol - v_rem_top,
            REL_TOL_7,
            "annular wedge top-ref vol",
        );

        // 2. Reference = outer cylinder (flipped): d_cyl = dist, d_plane = dist * tan(angle).
        if d_z < (r_out - r_in) - 0.001 && d_r < height - 0.001 {
            let node_cyl = TreeNode::BlendRewrite {
                blend_rewrite: BlendRewriteNode::chamfer_distance_angle(
                    base.clone(),
                    dist,
                    angle_deg,
                    vec![outer_cyl_id],
                    vec![handle_row(outer_arc.handle)],
                ),
            };
            let out_cyl = realize_tree(&node_cyl).expect("annular wedge rim cyl-ref chamfer");
            let tbl_cyl = out_cyl.members()[0]
                .realized()
                .result_table()
                .expect("cyl-ref table");
            let facts_cyl = solid_set_facts(&out_cyl);
            let d_r2 = d_z;
            let d_z2 = d_r;
            assert_rational_chamfer_bevel(
                tbl_cyl,
                r_out,
                height,
                d_r2,
                d_z2,
                "annular wedge cyl-ref",
            );
            let v_rem_cyl = theta * (r_out - d_r2 / 3.0) * 0.5 * d_r2 * d_z2;
            assert_rel(
                facts_cyl.volume,
                wedge_vol - v_rem_cyl,
                REL_TOL_7,
                "annular wedge cyl-ref vol",
            );
            assert!(
                (facts_top.volume - facts_cyl.volume).abs() > 0.001,
                "reference flip must change geometry when angle != 45 deg"
            );

            // 3. Empty reference_faces on asymmetric angle (!= 45 deg) must refuse typed;
            //    45 deg on a 90 deg wedge has equal setbacks and passes without a reference.
            let node_no_ref_asym = TreeNode::BlendRewrite {
                blend_rewrite: BlendRewriteNode::chamfer_distance_angle(
                    base.clone(),
                    dist,
                    angle_deg,
                    Vec::new(),
                    vec![handle_row(outer_arc.handle)],
                ),
            };
            let err_no_ref = realize_tree(&node_no_ref_asym)
                .expect_err("asymmetric distance-angle chamfer without reference must refuse");
            assert_eq!(err_no_ref.kind(), RefusalKind::AssemblyNonManifold);

            let node_no_ref_sym = TreeNode::BlendRewrite {
                blend_rewrite: BlendRewriteNode::chamfer_distance_angle(
                    base.clone(),
                    dist,
                    45.0,
                    Vec::new(),
                    vec![handle_row(outer_arc.handle)],
                ),
            };
            let out_sym = realize_tree(&node_no_ref_sym)
                .expect("45 deg distance-angle without reference passes on 90 deg wedge");
            let facts_sym = solid_set_facts(&out_sym);
            let v_rem_sym = theta * (r_out - dist / 3.0) * 0.5 * dist * dist;
            assert_rel(
                facts_sym.volume,
                wedge_vol - v_rem_sym,
                REL_TOL_7,
                "annular wedge 45 deg no-ref vol",
            );
        }
    }
}

#[test]
fn box_degree2_and_degree3_asymmetric_corners_and_non_orthogonal_angle() {
    // Degree-3 corner on a box: chamfer 3 edges meeting at (10, 8, 6).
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
                (p[0] - 10.0).abs() < COORD_EPS
                    && (p[1] - 8.0).abs() < COORD_EPS
                    && (p[2] - 6.0).abs() < COORD_EPS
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

    // 3-way degree-3 chamfer corner at (10, 8, 6).
    // Passing `reference_faces: vec![top_id]` on all 3 edges refuses because edge
    // (back, right) does not border top; empty `reference_faces` refuses asymmetric
    // setbacks (`1.0 != 2.0`), while equal setbacks (`1.5, 1.5`) succeed.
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

    let deg3_no_ref_asym = rewrite_blend(
        tbl,
        &deg3_handles,
        BlendKind::ChamferTwoDistance {
            distance1: 1.0,
            distance2: 2.0,
            reference_faces: Vec::new(),
        },
    )
    .expect_err("no-reference asymmetric degree-3 corner must refuse");
    assert_eq!(deg3_no_ref_asym.kind(), RefusalKind::AssemblyNonManifold);

    let deg3_sym = rewrite_blend(
        tbl,
        &deg3_handles,
        BlendKind::ChamferTwoDistance {
            distance1: 1.5,
            distance2: 1.5,
            reference_faces: Vec::new(),
        },
    )
    .expect("equal-setback degree-3 corner succeeds without reference");
    assert_eq!(deg3_sym.topology_summary().open_edges, 0);
    assert_eq!(deg3_sym.topology_summary().euler_characteristic, 2);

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
            EdgeCarrier::Line { a, b } => {
                (a[0] - b[0]).abs() < COORD_EPS && (a[1] - b[1]).abs() < COORD_EPS
            }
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
    assert_rel(
        r_facts.volume,
        expected_vol,
        REL_TOL_11,
        "rigid transform vol",
    );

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
                (a[0].abs() < COORD_EPS && a[1].abs() < COORD_EPS)
                    && (b[0].abs() < COORD_EPS && b[1].abs() < COORD_EPS)
            }
            _ => false,
        })
        .expect("origin vertical edge");
    // Wedge angle beta = pi/3 (60 deg). Choose d1 = 1.5, angle = 30 deg:
    // d2 = 1.5 * sin(30) / sin(60 + 30) = 1.5 * 0.5 / 1.0 = 0.75.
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
        REL_TOL_11,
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
    let rim_z = top_rim.carrier.center()[2];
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
    let cone_faces: Vec<_> = out
        .faces()
        .iter()
        .filter_map(|f| match f.carrier {
            FaceCarrier::Cone {
                apex, half_angle, ..
            } => Some((apex, half_angle)),
            _ => None,
        })
        .collect();
    assert!(!cone_faces.is_empty());
    let expected_half_angle = d_plane.atan2(d_cyl);
    let expected_apex_z = rim_z + d_cyl * (5.0 - d_plane) / d_plane;
    for (apex, half_angle) in cone_faces {
        assert_rel(
            half_angle,
            expected_half_angle,
            REL_TOL_12,
            "cone half_angle",
        );
        assert_rel(apex[2], expected_apex_z, REL_TOL_12, "cone apex z");
    }
    let v_cyl = PI * 25.0 * 12.0;
    let v_rem = 2.0 * PI * (5.0 - d_plane / 3.0) * 0.5 * d_plane * d_cyl;
    assert_rel(
        out.exact_volume_and_area().0,
        v_cyl - v_rem,
        REL_TOL_12,
        "periodic rim cone volume",
    );
}

#[test]
fn box_two_distance_scale_invariance_1e_minus_3_and_1e3() {
    for scale in [0.001_f64, 1000.0_f64] {
        let base = box_node(
            20.0 * scale,
            16.0 * scale,
            10.0 * scale,
            10.0 * scale,
            8.0 * scale,
            5.0 * scale,
        );
        let set = realize_tree(&base).expect("scaled box realizes");
        let tbl = set.members()[0].realized().result_table().expect("table");
        let vert_handles: Vec<_> = tbl
            .logical_edges()
            .filter(|e| match &e.carrier {
                EdgeCarrier::Line { a, b } => {
                    (a[0] - b[0]).abs() < COORD_EPS * scale
                        && (a[1] - b[1]).abs() < COORD_EPS * scale
                }
                _ => false,
            })
            .map(|e| handle_row(e.handle))
            .collect();
        assert_eq!(vert_handles.len(), 4);

        let x_faces: Vec<u64> = tbl
            .logical_faces()
            .iter()
            .filter(|f| f.normal.is_some_and(|n| n[0].abs() > 0.9))
            .map(|f| f.id.0)
            .collect();
        assert_eq!(x_faces.len(), 2);

        let d1 = 2.0 * scale;
        let d2 = 4.0 * scale;
        let node = TreeNode::BlendRewrite {
            blend_rewrite: BlendRewriteNode::chamfer_two_distance(
                base,
                d1,
                d2,
                x_faces,
                vert_handles,
            ),
        };
        let out = realize_tree(&node).expect("scaled two-distance chamfer realizes");
        let facts = solid_set_facts(&out);
        assert!(facts.valid);
        assert_eq!(facts.open_edges, 0);
        assert_eq!(facts.nonmanifold_edges, 0);
        let expected_vol = (20.0 * 16.0 * 10.0 - 4.0 * (0.5 * 2.0 * 4.0 * 10.0)) * scale.powi(3);
        let err = (facts.volume - expected_vol).abs() / expected_vol;
        assert!(
            err <= REL_TOL_10,
            "scale {scale}: actual={}, expected={}, rel_err={err:.3e}",
            facts.volume,
            expected_vol
        );
    }
}

#[test]
fn overrun_and_invalid_params_emit_typed_r6_refusals() {
    let base = box_node(20.0, 16.0, 10.0, 10.0, 8.0, 5.0);
    let set = realize_tree(&base).expect("box");
    let tbl = set.members()[0].realized().result_table().expect("table");
    let vert_handles: Vec<_> = tbl
        .logical_edges()
        .filter(|e| match &e.carrier {
            EdgeCarrier::Line { a, b } => {
                (a[0] - b[0]).abs() < COORD_EPS && (a[1] - b[1]).abs() < COORD_EPS
            }
            _ => false,
        })
        .map(|e| e.handle)
        .collect();
    let y_faces: Vec<u64> = tbl
        .logical_faces()
        .iter()
        .filter(|f| f.normal.is_some_and(|n| n[1].abs() > 0.9))
        .map(|f| f.id.0)
        .collect();
    let vert_rows: Vec<_> = vert_handles.iter().copied().map(handle_row).collect();

    // 1. Box overrun: d1=2.0 on y_faces (along X, 20.0), d2=9.0 on x_faces (along Y, 2 * 9.0 = 18.0 > 16.0).
    let err = rewrite_blend(
        tbl,
        &vert_handles,
        BlendKind::ChamferTwoDistance {
            distance1: 2.0,
            distance2: 9.0,
            reference_faces: y_faces.clone(),
        },
    )
    .expect_err("box Y overrun must refuse");
    assert_eq!(err.kind(), RefusalKind::AssemblyNonManifold);

    // Opposite-face box overrun via realize_tree (d1 = 11.0 along X => 2 * 11.0 > 20.0).
    let err_tree_x = realize_tree(&TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode::chamfer_two_distance(
            base.clone(),
            11.0,
            2.0,
            y_faces.clone(),
            vert_rows.clone(),
        ),
    })
    .expect_err("box X overrun via realize_tree must refuse");
    assert_eq!(err_tree_x.kind(), RefusalKind::AssemblyNonManifold);

    // Zero, negative, and non-finite box parameters must refuse without clamping.
    for &(d1, d2) in &[(0.0, 2.0), (-1.0, 2.0), (2.0, -0.5), (f64::NAN, 2.0)] {
        let err_bad = rewrite_blend(
            tbl,
            &vert_handles,
            BlendKind::ChamferTwoDistance {
                distance1: d1,
                distance2: d2,
                reference_faces: y_faces.clone(),
            },
        )
        .expect_err("invalid two-distance params must refuse");
        assert_eq!(err_bad.kind(), RefusalKind::AssemblyNonManifold);
    }

    // 2. Invalid box angles (<= 0, >= 90 deg on right-angle corner, NaN).
    for bad_ang in [0.0, -15.0, 90.0, 95.0, 180.0, f64::NAN] {
        let err_ang = rewrite_blend(
            tbl,
            &vert_handles,
            BlendKind::ChamferDistanceAngle {
                distance: 1.0,
                angle_deg: bad_ang,
                reference_faces: y_faces.clone(),
            },
        )
        .expect_err("out-of-range angle on right corner must refuse");
        assert_eq!(err_ang.kind(), RefusalKind::AssemblyNonManifold);
    }

    // 3. Annular wedge rim height overrun (d_cyl > height).
    let wedge = annular_wedge_node(6.0, 12.0, 4.0, 90.0);
    let sset = realize_tree(&wedge).expect("annular wedge");
    let stbl = sset.members()[0].realized().result_table().expect("stbl");
    let outer_arc = stbl
        .logical_edges()
        .find(|e| match &e.carrier {
            EdgeCarrier::Circle { center, radius, .. } => {
                (center[2] - 4.0).abs() < COORD_EPS && (*radius - 12.0).abs() < COORD_EPS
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
    let err_wedge_h = rewrite_blend(
        stbl,
        &[outer_arc.handle],
        BlendKind::ChamferDistanceAngle {
            distance: 3.0,
            angle_deg: 75.0, // d_cyl = 3 * tan(75) = 11.2 > height=4.0
            reference_faces: vec![top_plane],
        },
    )
    .expect_err("annular wedge height overrun must refuse");
    assert_eq!(err_wedge_h.kind(), RefusalKind::AssemblyNonManifold);

    // 4. Annular wedge rim radial overrun (d_plane > r_out - r_in, never clamped).
    let thin_wedge = annular_wedge_node(6.0, 8.0, 20.0, 90.0);
    let tset = realize_tree(&thin_wedge).expect("thin annular wedge");
    let ttbl = tset.members()[0].realized().result_table().expect("ttbl");
    let thin_arc = ttbl
        .logical_edges()
        .find(|e| match &e.carrier {
            EdgeCarrier::Circle { center, radius, .. } => {
                (center[2] - 20.0).abs() < COORD_EPS && (*radius - 8.0).abs() < COORD_EPS
            }
            _ => false,
        })
        .expect("thin outer arc");
    let thin_top = ttbl
        .logical_faces()
        .iter()
        .find(|f| f.normal.is_some_and(|n| n[2] > 0.99))
        .expect("thin top")
        .id
        .0;
    let err_wedge_r = realize_tree(&TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode::chamfer_distance_angle(
            thin_wedge.clone(),
            2.5, // d_plane = 2.5 > wall width (8.0 - 6.0 = 2.0)
            30.0,
            vec![thin_top],
            vec![handle_row(thin_arc.handle)],
        ),
    })
    .expect_err("annular wedge radial overrun must refuse");
    assert_eq!(err_wedge_r.kind(), RefusalKind::AssemblyNonManifold);

    // 5. Annular wedge rim invalid distance/angle must refuse without clamping.
    for &(dist, ang) in &[(0.0, 30.0), (-0.5, 30.0), (1.0, 0.0), (1.0, 95.0)] {
        let err_wedge_bad = rewrite_blend(
            ttbl,
            &[thin_arc.handle],
            BlendKind::ChamferDistanceAngle {
                distance: dist,
                angle_deg: ang,
                reference_faces: vec![thin_top],
            },
        )
        .expect_err("invalid annular wedge distance-angle params must refuse");
        assert_eq!(err_wedge_bad.kind(), RefusalKind::AssemblyNonManifold);
    }

    // Verify no faceted fallback was ever created on valid FaceCarriers.
    assert!(
        tbl.faces()
            .iter()
            .all(|f| !matches!(f.carrier, FaceCarrier::Faceted))
    );
}

#[test]
fn no_reference_asymmetric_chamfer_refuses_while_symmetric_and_explicit_pass() {
    // 1. Box top edges: chamfer(top_edges, 1, 2) and distance-angle != 45 deg
    //    must refuse without a reference face, while equal setbacks and explicit
    //    reference pass with exact closed-form volume and area.
    let (l, w, h) = (12.0, 10.0, 8.0);
    let base = box_node(l, w, h, 6.0, 5.0, 4.0);
    let set = realize_tree(&base).expect("box realizes");
    let tbl = set.members()[0].realized().result_table().expect("table");
    let top_id = tbl
        .logical_faces()
        .iter()
        .find(|f| f.normal.is_some_and(|n| n[2] > 0.99))
        .expect("top face")
        .id
        .0;
    let top_edges: Vec<_> = tbl
        .logical_edges()
        .filter(|e| match &e.carrier {
            EdgeCarrier::Line { a, b } => {
                (a[2] - h).abs() < COORD_EPS && (b[2] - h).abs() < COORD_EPS
            }
            _ => false,
        })
        .map(|e| e.handle)
        .collect();
    assert_eq!(top_edges.len(), 4);

    for bad_kind in [
        BlendKind::ChamferTwoDistance {
            distance1: 1.0,
            distance2: 2.0,
            reference_faces: Vec::new(),
        },
        BlendKind::ChamferDistanceAngle {
            distance: 1.0,
            angle_deg: 30.0,
            reference_faces: Vec::new(),
        },
    ] {
        let err = rewrite_blend(tbl, &top_edges, bad_kind)
            .expect_err("no-reference asymmetric box chamfer must refuse");
        assert_eq!(err.kind(), RefusalKind::AssemblyNonManifold);
    }

    for (kind, d_top, d_side) in [
        (
            BlendKind::ChamferTwoDistance {
                distance1: 1.5,
                distance2: 1.5,
                reference_faces: Vec::new(),
            },
            1.5,
            1.5,
        ),
        (
            BlendKind::ChamferDistanceAngle {
                distance: 1.5,
                angle_deg: 45.0,
                reference_faces: Vec::new(),
            },
            1.5,
            1.5,
        ),
        (
            BlendKind::ChamferTwoDistance {
                distance1: 1.0,
                distance2: 2.0,
                reference_faces: vec![top_id],
            },
            1.0,
            2.0,
        ),
    ] {
        let out = rewrite_blend(tbl, &top_edges, kind)
            .expect("equal-setback or explicit-reference box chamfer passes");
        assert_eq!(out.topology_summary().open_edges, 0);
        assert_eq!(out.topology_summary().euler_characteristic, 2);
        let (vol, area) = out.exact_volume_and_area();
        let expected_vol = l * w * h - d_side * ((l + w) * d_top - (4.0 / 3.0) * d_top * d_top);
        let expected_area = l * w
            + (l - 2.0 * d_top) * (w - 2.0 * d_top)
            + 2.0 * (l + w) * (h - d_side)
            + 2.0 * (l + w - 2.0 * d_top) * d_top.hypot(d_side);
        assert_rel(vol, expected_vol, REL_TOL_12, "box top chamfer vol");
        assert_rel(area, expected_area, REL_TOL_12, "box top chamfer area");
        // Verify d_top setback lies on top_face (z = h) and d_side runs down side faces (z = h - d_side).
        assert!(
            out.vertices().iter().any(|v| {
                (v.point[0] - d_top).abs() < COORD_EPS
                    && (v.point[1] - d_top).abs() < COORD_EPS
                    && (v.point[2] - h).abs() < COORD_EPS
            }),
            "top face vertex must be inset by d_top={d_top}"
        );
        assert!(
            out.vertices().iter().any(|v| {
                v.point[0].abs() < COORD_EPS
                    && v.point[1].abs() < COORD_EPS
                    && (v.point[2] - (h - d_side)).abs() < COORD_EPS
            }),
            "side face chamfer vertex must sit at z={}",
            h - d_side
        );
    }

    // 2. Periodic cylinder rim: asymmetric without reference refuses; equal
    //    setbacks without reference and explicit reference pass.
    let cyl = cyl_node(5.0, 12.0, 0.0, 0.0, 0.0);
    let cset = realize_tree(&cyl).expect("cyl");
    let ctbl = cset.members()[0]
        .realized()
        .result_table()
        .expect("cyl table");
    let cyl_top = ctbl
        .logical_faces()
        .iter()
        .find(|f| f.normal.is_some_and(|n| n[2] > 0.99))
        .expect("cyl top")
        .id
        .0;
    let cyl_rim = ctbl
        .logical_edges()
        .find(|e| e.periodic && e.carrier.center()[2] > 5.0)
        .expect("cyl top rim")
        .handle;

    for bad_kind in [
        BlendKind::ChamferTwoDistance {
            distance1: 1.0,
            distance2: 2.0,
            reference_faces: Vec::new(),
        },
        BlendKind::ChamferDistanceAngle {
            distance: 1.0,
            angle_deg: 30.0,
            reference_faces: Vec::new(),
        },
    ] {
        let err = rewrite_blend(ctbl, &[cyl_rim], bad_kind)
            .expect_err("no-reference asymmetric cylinder rim chamfer must refuse");
        assert_eq!(err.kind(), RefusalKind::AssemblyNonManifold);
    }

    for (kind, d_plane, d_cyl) in [
        (
            BlendKind::ChamferTwoDistance {
                distance1: 1.0,
                distance2: 1.0,
                reference_faces: Vec::new(),
            },
            1.0,
            1.0,
        ),
        (
            BlendKind::ChamferDistanceAngle {
                distance: 1.0,
                angle_deg: 45.0,
                reference_faces: Vec::new(),
            },
            1.0,
            1.0,
        ),
        (
            BlendKind::ChamferTwoDistance {
                distance1: 1.0,
                distance2: 2.0,
                reference_faces: vec![cyl_top],
            },
            1.0,
            2.0,
        ),
    ] {
        let out = rewrite_blend(ctbl, &[cyl_rim], kind)
            .expect("equal-setback or explicit-reference cylinder rim passes");
        let v_rem = 2.0 * PI * (5.0 - d_plane / 3.0) * 0.5 * d_plane * d_cyl;
        assert_rel(
            out.exact_volume_and_area().0,
            PI * 25.0 * 12.0 - v_rem,
            REL_TOL_12,
            "cyl rim vol",
        );
    }

    // 3. Curved annular wedge rim: asymmetric two-distance without reference refuses;
    //    equal two-distance setbacks without reference passes.
    let wedge = annular_wedge_node(6.0, 12.0, 8.0, 90.0);
    let wset = realize_tree(&wedge).expect("wedge");
    let wtbl = wset.members()[0]
        .realized()
        .result_table()
        .expect("wedge table");
    let outer_arc = wtbl
        .logical_edges()
        .find(|e| match &e.carrier {
            EdgeCarrier::Circle { center, radius, .. } => {
                (center[2] - 8.0).abs() < COORD_EPS && (*radius - 12.0).abs() < COORD_EPS
            }
            _ => false,
        })
        .expect("wedge outer arc")
        .handle;
    let err_wedge = rewrite_blend(
        wtbl,
        &[outer_arc],
        BlendKind::ChamferTwoDistance {
            distance1: 1.0,
            distance2: 2.0,
            reference_faces: Vec::new(),
        },
    )
    .expect_err("no-reference asymmetric curved rim two-distance chamfer must refuse");
    assert_eq!(err_wedge.kind(), RefusalKind::AssemblyNonManifold);

    let ok_wedge = rewrite_blend(
        wtbl,
        &[outer_arc],
        BlendKind::ChamferTwoDistance {
            distance1: 1.2,
            distance2: 1.2,
            reference_faces: Vec::new(),
        },
    )
    .expect("equal-setback curved rim two-distance chamfer passes without reference");
    let theta = 90.0_f64.to_radians();
    let wedge_vol = 0.5 * theta * (144.0 - 36.0) * 8.0;
    let v_rem = theta * (12.0 - 1.2 / 3.0) * 0.5 * 1.2 * 1.2;
    assert_rel(
        ok_wedge.exact_volume_and_area().0,
        wedge_vol - v_rem,
        REL_TOL_7,
        "wedge equal-setback vol",
    );
}

#[test]
fn sub_unit_1e_minus_3_planar_and_curved_chamfers() {
    let s: f64 = 0.001;

    // 1. Planar box (20e-3 x 16e-3 x 10e-3) translated off-origin with distance-angle chamfer.
    let (l, w, h) = (20.0 * s, 16.0 * s, 10.0 * s);
    let (cx, cy, cz) = (50.0, -30.0, 20.0);
    let box_part = box_node(l, w, h, cx, cy, cz);
    let bset = realize_tree(&box_part).expect("scaled box");
    let btbl = bset.members()[0]
        .realized()
        .result_table()
        .expect("box table");
    let top_z = cz + 0.5 * h;
    let top_id = btbl
        .logical_faces()
        .iter()
        .find(|f| f.normal.is_some_and(|n| n[2] > 0.99))
        .expect("top face")
        .id
        .0;
    let top_edges: Vec<_> = btbl
        .logical_edges()
        .filter(|e| match &e.carrier {
            EdgeCarrier::Line { a, b } => {
                (a[2] - top_z).abs() < COORD_EPS * s && (b[2] - top_z).abs() < COORD_EPS * s
            }
            _ => false,
        })
        .map(|e| handle_row(e.handle))
        .collect();
    assert_eq!(top_edges.len(), 4);

    let d_top = 1.5 * s;
    let ang_deg: f64 = 30.0;
    let d_side = d_top * ang_deg.to_radians().tan();
    let box_out = realize_tree(&TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode::chamfer_distance_angle(
            box_part,
            d_top,
            ang_deg,
            vec![top_id],
            top_edges,
        ),
    })
    .expect("sub-unit planar distance-angle box chamfer");
    let bfacts = solid_set_facts(&box_out);
    assert!(bfacts.valid);
    assert_eq!(bfacts.open_edges, 0);
    assert_eq!(bfacts.nonmanifold_edges, 0);
    let expected_box_vol = l * w * h - d_side * ((l + w) * d_top - (4.0 / 3.0) * d_top * d_top);
    let expected_box_area = l * w
        + (l - 2.0 * d_top) * (w - 2.0 * d_top)
        + 2.0 * (l + w) * (h - d_side)
        + 2.0 * (l + w - 2.0 * d_top) * d_top.hypot(d_side);
    assert_rel(
        bfacts.volume,
        expected_box_vol,
        REL_TOL_10,
        "0.001 planar box vol",
    );
    assert_rel(
        bfacts.area,
        expected_box_area,
        REL_TOL_10,
        "0.001 planar box area",
    );

    // 2. Planar 60 deg prism at 0.001 scale with distance-angle chamfer.
    let tri_h = 5.0 * 3.0_f64.sqrt() * s;
    let prism_h = 8.0 * s;
    let tri = placed_part(
        SolidSpec::Prism {
            profile: vec![
                ProfileEdge::Line {
                    a: [0.0, 0.0, 0.0],
                    b: [10.0 * s, 0.0, 0.0],
                },
                ProfileEdge::Line {
                    a: [10.0 * s, 0.0, 0.0],
                    b: [5.0 * s, tri_h, 0.0],
                },
                ProfileEdge::Line {
                    a: [5.0 * s, tri_h, 0.0],
                    b: [0.0, 0.0, 0.0],
                },
            ],
            amount: prism_h,
            both: false,
        },
        0.0,
        0.0,
        0.0,
    );
    let ptbl_set = realize_tree(&tri).expect("scaled prism");
    let ptbl = ptbl_set.members()[0]
        .realized()
        .result_table()
        .expect("prism table");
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
                (a[0].abs() < COORD_EPS * s && a[1].abs() < COORD_EPS * s)
                    && (b[0].abs() < COORD_EPS * s && b[1].abs() < COORD_EPS * s)
            }
            _ => false,
        })
        .expect("origin vertical edge");
    let chm_tri = rewrite_blend(
        ptbl,
        &[edge_0.handle],
        BlendKind::ChamferDistanceAngle {
            distance: 1.5 * s,
            angle_deg: 30.0,
            reference_faces: vec![front_id],
        },
    )
    .expect("0.001 non-orthogonal planar distance-angle chamfer");
    let prism_vol = 0.5 * (10.0 * s) * tri_h * prism_h;
    let removed_tri_area = 0.5 * (1.5 * s) * (0.75 * s) * (std::f64::consts::FRAC_PI_3).sin();
    assert_rel(
        chm_tri.exact_volume_and_area().0,
        prism_vol - removed_tri_area * prism_h,
        REL_TOL_10,
        "0.001 non-orthogonal prism vol",
    );

    // 3. Periodic cylinder rim at 0.001 scale (two-distance and distance-angle).
    let (cyl_r, cyl_h) = (5.0 * s, 12.0 * s);
    let cyl = cyl_node(cyl_r, cyl_h, 0.0, 0.0, 0.0);
    let cset = realize_tree(&cyl).expect("scaled cyl");
    let ctbl = cset.members()[0]
        .realized()
        .result_table()
        .expect("cyl table");
    let cyl_top = ctbl
        .logical_faces()
        .iter()
        .find(|f| f.normal.is_some_and(|n| n[2] > 0.99))
        .expect("cyl top")
        .id
        .0;
    let cyl_rim = ctbl
        .logical_edges()
        .find(|e| e.periodic && e.carrier.center()[2] > 0.0)
        .expect("cyl top rim")
        .handle;
    let cyl_vol = PI * cyl_r * cyl_r * cyl_h;
    let d_p = 1.2 * s;
    let d_c = 2.4 * s;
    let cyl_two = rewrite_blend(
        ctbl,
        &[cyl_rim],
        BlendKind::ChamferTwoDistance {
            distance1: d_p,
            distance2: d_c,
            reference_faces: vec![cyl_top],
        },
    )
    .expect("0.001 periodic cylinder rim two-distance");
    assert_rel(
        cyl_two.exact_volume_and_area().0,
        cyl_vol - 2.0 * PI * (cyl_r - d_p / 3.0) * 0.5 * d_p * d_c,
        REL_TOL_10,
        "0.001 cyl two-distance vol",
    );

    let d_c_ang = d_p * 60.0_f64.to_radians().tan();
    let cyl_ang = rewrite_blend(
        ctbl,
        &[cyl_rim],
        BlendKind::ChamferDistanceAngle {
            distance: d_p,
            angle_deg: 60.0,
            reference_faces: vec![cyl_top],
        },
    )
    .expect("0.001 periodic cylinder rim distance-angle");
    assert_rel(
        cyl_ang.exact_volume_and_area().0,
        cyl_vol - 2.0 * PI * (cyl_r - d_p / 3.0) * 0.5 * d_p * d_c_ang,
        REL_TOL_10,
        "0.001 cyl distance-angle vol",
    );

    // 4. Curved annular wedge rim at 0.001 scale (two-distance and distance-angle).
    let (r_in, r_out, wh, sweep_deg) = (6.0 * s, 12.0 * s, 8.0 * s, 90.0);
    let wedge = annular_wedge_node(r_in, r_out, wh, sweep_deg);
    let wset = realize_tree(&wedge).expect("scaled wedge");
    let wtbl = wset.members()[0]
        .realized()
        .result_table()
        .expect("wedge table");
    let outer_arc = wtbl
        .logical_edges()
        .find(|e| match &e.carrier {
            EdgeCarrier::Circle { center, radius, .. } => {
                (center[2] - wh).abs() < COORD_EPS * s && (*radius - r_out).abs() < COORD_EPS * s
            }
            _ => false,
        })
        .expect("scaled outer arc");
    let w_top = wtbl
        .logical_faces()
        .iter()
        .find(|f| f.normal.is_some_and(|n| n[2] > 0.99))
        .expect("wedge top")
        .id
        .0;
    let w_cyl = if outer_arc.face_group_left.0 == w_top {
        outer_arc.face_group_right.0
    } else {
        outer_arc.face_group_left.0
    };
    let theta = sweep_deg.to_radians();
    let wedge_vol = 0.5 * theta * (r_out * r_out - r_in * r_in) * wh;

    let (d_wr, d_wz) = (1.0 * s, 2.0 * s);
    let wedge_two = realize_tree(&TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode::chamfer_two_distance(
            wedge.clone(),
            d_wr,
            d_wz,
            vec![w_top],
            vec![handle_row(outer_arc.handle)],
        ),
    })
    .expect("0.001 curved annular wedge two-distance");
    let wt_tbl = wedge_two.members()[0]
        .realized()
        .result_table()
        .expect("wt_tbl");
    let wt_facts = solid_set_facts(&wedge_two);
    assert!(wt_facts.valid);
    assert_eq!(wt_facts.open_edges, 0);
    assert_eq!(wt_facts.nonmanifold_edges, 0);
    assert_rational_chamfer_bevel(wt_tbl, r_out, wh, d_wr, d_wz, "0.001 curved two-distance");
    assert_rel(
        wt_facts.volume,
        wedge_vol - theta * (r_out - d_wr / 3.0) * 0.5 * d_wr * d_wz,
        REL_TOL_7,
        "0.001 curved two-distance vol",
    );

    let d_ang_r = 1.5 * s;
    let d_ang_z = d_ang_r * 30.0_f64.to_radians().tan();
    let wedge_ang_top = realize_tree(&TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode::chamfer_distance_angle(
            wedge.clone(),
            d_ang_r,
            30.0,
            vec![w_top],
            vec![handle_row(outer_arc.handle)],
        ),
    })
    .expect("0.001 curved annular wedge distance-angle top-ref");
    let wat_tbl = wedge_ang_top.members()[0]
        .realized()
        .result_table()
        .expect("wat_tbl");
    let wat_facts = solid_set_facts(&wedge_ang_top);
    assert!(wat_facts.valid);
    assert_rational_chamfer_bevel(
        wat_tbl,
        r_out,
        wh,
        d_ang_r,
        d_ang_z,
        "0.001 curved distance-angle top-ref",
    );
    assert_rel(
        wat_facts.volume,
        wedge_vol - theta * (r_out - d_ang_r / 3.0) * 0.5 * d_ang_r * d_ang_z,
        REL_TOL_7,
        "0.001 curved distance-angle top-ref vol",
    );

    let wedge_ang_cyl = realize_tree(&TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode::chamfer_distance_angle(
            wedge,
            d_ang_r,
            30.0,
            vec![w_cyl],
            vec![handle_row(outer_arc.handle)],
        ),
    })
    .expect("0.001 curved annular wedge distance-angle cyl-ref");
    let wac_tbl = wedge_ang_cyl.members()[0]
        .realized()
        .result_table()
        .expect("wac_tbl");
    let wac_facts = solid_set_facts(&wedge_ang_cyl);
    assert!(wac_facts.valid);
    assert_rational_chamfer_bevel(
        wac_tbl,
        r_out,
        wh,
        d_ang_z,
        d_ang_r,
        "0.001 curved distance-angle cyl-ref",
    );
    assert_rel(
        wac_facts.volume,
        wedge_vol - theta * (r_out - d_ang_z / 3.0) * 0.5 * d_ang_z * d_ang_r,
        REL_TOL_7,
        "0.001 curved distance-angle cyl-ref vol",
    );
}
