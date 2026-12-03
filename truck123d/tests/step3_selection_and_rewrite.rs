//! Step 3 acceptance suite: persistent ResultTable, selection queries,
//! analytic boundary rewriting (planar convex/concave fillets & chamfers,
//! arbitrary dihedrals, circular boss/bore rims, degree-2 miters, degree-3
//! rolling-ball spherical corners), rewritten results re-entering Booleans,
//! §7 admissibility refusals, realized facts, GLB emission, and Python door
//! end-to-end integration.

use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use truck_shapeops::boolean::blend_rewrite::{BlendKind, rewrite_blend};
use truck_shapeops::boolean::result_table::{
    EdgeCarrier, EdgeConvexity, EdgeHandle, EdgeId, FaceId,
};
use truck123d::realize::{
    realize_tree, solid_set_edges, solid_set_faces, solid_set_facts, write_solid_set_glb,
};
use truck123d::{
    BlendHandleRow, BlendRewriteNode, BooleanNode, ModeValue, PartSpec, ProfileEdge, SolidSpec,
    TreeNode,
};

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

fn bool_node(mode: ModeValue, a: TreeNode, b: TreeNode) -> TreeNode {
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

fn handle_row(h: EdgeHandle) -> BlendHandleRow {
    BlendHandleRow {
        face_a: h.face_a.0,
        face_b: h.face_b.0,
        restriction: h.restriction,
        id: h.id.0,
    }
}

fn assert_close(actual: f64, expected: f64, rel_tol: f64, label: &str) {
    let scale = expected.abs().max(1.0);
    let err = (actual - expected).abs();
    assert!(
        err <= rel_tol * scale,
        "{label}: actual={actual:.9}, expected={expected:.9}, abs_err={err:.3e}, rel_err={:.3e}",
        err / scale
    );
}

#[test]
fn box_minus_cylinder_straight_edge_fillet_exact_volume_and_glb() {
    // Box 10 x 10 x 4 centered at origin, minus through-cylinder r=2 h=6.
    let base = bool_node(
        ModeValue::Subtract,
        box_node(10.0, 10.0, 4.0, 0.0, 0.0, 0.0),
        cyl_node(2.0, 6.0, 0.0, 0.0, 0.0),
    );
    let set = realize_tree(&base).expect("box - cylinder realizes");
    let base_facts = solid_set_facts(&set);
    let expected_base_vol = 400.0 - PI * 4.0 * 4.0;
    assert_close(
        base_facts.volume,
        expected_base_vol,
        1.0e-6,
        "base box-cyl volume",
    );

    // Verify logical selection excludes artificial cylinder seam edges:
    // 12 straight box edges + 2 circular hole rims = 14 logical edges.
    let edges = solid_set_edges(&set);
    let line_edges: Vec<_> = edges.iter().filter(|e| e.geom_type == "LINE").collect();
    let circle_edges: Vec<_> = edges.iter().filter(|e| e.geom_type == "CIRCLE").collect();
    assert_eq!(line_edges.len(), 12, "12 straight box edges");
    assert_eq!(circle_edges.len(), 2, "2 periodic circular hole rims");

    let faces = solid_set_faces(&set);
    let planar_faces = faces.iter().filter(|f| f.geom_type == "PLANE").count();
    let cyl_faces = faces.iter().filter(|f| f.geom_type == "CYLINDER").count();
    assert_eq!(planar_faces, 6, "6 planar box faces");
    assert_eq!(cyl_faces, 1, "1 logical cylinder bore face");

    // Pick one X-parallel top straight edge (`z = 2`, `y = 5`, length = 10).
    let target = line_edges
        .iter()
        .find(|e| {
            e.direction.is_some_and(|d| d[0].abs() > 0.99) && e.center[2] > 1.5 && e.center[1] > 4.5
        })
        .expect("top X edge found");
    assert_eq!(target.convexity, "convex");
    assert_close(target.length, 10.0, 1.0e-9, "edge length");

    let r = 1.0;
    let rewritten_tree = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(base),
            kind: "fillet".to_string(),
            size: r,
            handles: vec![target.handle],
            placement: None,
            label: None,
            color: None,
        },
    };
    let rw_set = realize_tree(&rewritten_tree).expect("fillet rewrite constructs");
    let rw_facts = solid_set_facts(&rw_set);

    // Closed form: V = V_base - L * r^2 * (1 - pi/4).
    let expected_vol = expected_base_vol - 10.0 * r * r * (1.0 - PI / 4.0);
    assert_close(
        rw_facts.volume,
        expected_vol,
        1.0e-5,
        "filleted box-cyl volume",
    );

    // Unaffected FaceIds preserved verbatim across revisions.
    let base_table = set.members()[0]
        .realized()
        .result_table()
        .expect("base table");
    let rw_table = rw_set.members()[0]
        .realized()
        .result_table()
        .expect("rw table");
    assert_ne!(base_table.revision(), rw_table.revision());
    let base_bottom = base_table
        .faces()
        .iter()
        .find(|f| f.centroid[2] < -1.5)
        .expect("bottom face");
    assert!(
        rw_table.faces().iter().any(|f| f.id == base_bottom.id),
        "unaffected bottom FaceId preserved across rewrite"
    );

    // Faceted GLB emission from realize succeeds and writes a valid glTF binary.
    let glb_path = std::env::temp_dir().join("step3_box_minus_cyl_fillet.glb");
    let (parts, tris) =
        write_solid_set_glb(&rw_set, glb_path.to_str().expect("utf8 path")).expect("emit glb");
    assert_eq!(parts, 1);
    assert!(tris >= 20, "expected >= 20 triangles, got {tris}");
    let bytes = std::fs::read(&glb_path).expect("read glb");
    assert_eq!(&bytes[0..4], b"glTF", "valid GLB magic");
    let _ = std::fs::remove_file(&glb_path);
}

#[test]
fn circular_rim_fillets_and_chamfers_boss_and_hole_match_closed_form() {
    // 1. Convex boss rim on a cylinder (R = 4, H = 6, fillet r = 1.0, chamfer d = 1.0).
    let cyl = cyl_node(4.0, 6.0, 0.0, 0.0, 0.0);
    let cyl_set = realize_tree(&cyl).expect("cylinder realizes");
    let cyl_table = cyl_set.members()[0]
        .realized()
        .result_table()
        .expect("cyl table");
    let top_rim = cyl_table
        .logical_edges()
        .find(|e| matches!(e.carrier, EdgeCarrier::Circle { center, periodic: true, .. } if center[2] > 2.5))
        .expect("top circular rim");

    let r = 1.0;
    let big_r = 4.0;
    let v_cyl = PI * big_r * big_r * 6.0;
    let rw_boss_fillet = rewrite_blend(
        cyl_table,
        &[top_rim.handle],
        BlendKind::Fillet { radius: r },
    )
    .expect("boss rim fillet constructs");
    let (v_actual, _) = rw_boss_fillet.exact_volume_and_area();
    let dv_boss = 2.0 * PI * r * r * (big_r * (1.0 - PI / 4.0) - r * (5.0 / 6.0 - PI / 4.0));
    assert_close(v_actual, v_cyl - dv_boss, 1.0e-3, "boss rim fillet volume");

    let d = 1.0;
    let rw_boss_chamfer = rewrite_blend(
        cyl_table,
        &[top_rim.handle],
        BlendKind::Chamfer { distance: d },
    )
    .expect("boss rim chamfer constructs");
    let (v_chm, _) = rw_boss_chamfer.exact_volume_and_area();
    let dv_chm = PI * d * d * (big_r - d / 3.0);
    assert_close(v_chm, v_cyl - dv_chm, 1.0e-3, "boss rim chamfer volume");

    // 2. Convex hole/bore lip on Box(10, 10, 4) - Cylinder(R=2, H=6)!
    let base = bool_node(
        ModeValue::Subtract,
        box_node(10.0, 10.0, 4.0, 0.0, 0.0, 0.0),
        cyl_node(2.0, 6.0, 0.0, 0.0, 0.0),
    );
    let set = realize_tree(&base).expect("box - cyl realizes");
    let table = set.members()[0].realized().result_table().expect("table");
    let hole_rim = table
        .logical_edges()
        .find(|e| matches!(e.carrier, EdgeCarrier::Circle { center, periodic: true, .. } if center[2] > 1.5))
        .expect("top hole rim");

    let r_hole = 0.5;
    let big_r_hole = 2.0;
    let v_base = 400.0 - PI * big_r_hole * big_r_hole * 4.0;
    let rw_hole = rewrite_blend(
        table,
        &[hole_rim.handle],
        BlendKind::Fillet { radius: r_hole },
    )
    .expect("hole lip fillet constructs");
    let (v_hole_actual, _) = rw_hole.exact_volume_and_area();
    let dv_hole = 2.0
        * PI
        * r_hole
        * r_hole
        * (big_r_hole * (1.0 - PI / 4.0) + r_hole * (5.0 / 6.0 - PI / 4.0));
    assert_close(
        v_hole_actual,
        v_base - dv_hole,
        1.0e-3,
        "box-cyl hole lip fillet volume",
    );

    let rw_hole_chm = rewrite_blend(
        table,
        &[hole_rim.handle],
        BlendKind::Chamfer { distance: r_hole },
    )
    .expect("hole lip chamfer constructs");
    let (v_hole_chm, _) = rw_hole_chm.exact_volume_and_area();
    let dv_hole_chm = PI * r_hole * r_hole * (big_r_hole + r_hole / 3.0);
    assert_close(
        v_hole_chm,
        v_base - dv_hole_chm,
        1.0e-3,
        "box-cyl hole lip chamfer volume",
    );
}

#[test]
fn concave_l_bracket_fillet_chamfer_and_history_independence() {
    // History A: Boolean union of horizontal base [0..6]x[0..6]x[0..2] and vertical wall [0..6]x[0..2]x[0..6].
    let l_union = bool_node(
        ModeValue::Add,
        box_node(6.0, 6.0, 2.0, 3.0, 3.0, 1.0),
        box_node(6.0, 2.0, 6.0, 3.0, 1.0, 3.0),
    );
    // History B: Extruded L-prism with the exact same geometry!
    let l_prism = placed_part(
        SolidSpec::Prism {
            profile: vec![
                ProfileEdge::Line {
                    a: [0.0, 0.0, 0.0],
                    b: [6.0, 0.0, 0.0],
                },
                ProfileEdge::Line {
                    a: [6.0, 0.0, 0.0],
                    b: [6.0, 2.0, 0.0],
                },
                ProfileEdge::Line {
                    a: [6.0, 2.0, 0.0],
                    b: [2.0, 2.0, 0.0],
                },
                ProfileEdge::Line {
                    a: [2.0, 2.0, 0.0],
                    b: [2.0, 6.0, 0.0],
                },
                ProfileEdge::Line {
                    a: [2.0, 6.0, 0.0],
                    b: [0.0, 6.0, 0.0],
                },
                ProfileEdge::Line {
                    a: [0.0, 6.0, 0.0],
                    b: [0.0, 0.0, 0.0],
                },
            ],
            amount: 6.0,
            both: false,
        },
        0.0,
        0.0,
        0.0,
    );

    let v_l = 6.0 * (6.0 * 2.0 + 2.0 * 4.0); // 120.0
    let r = 1.0;
    let d = 1.0;

    let set_a = realize_tree(&l_union).expect("L union realizes");
    let tbl_a = set_a.members()[0].realized().result_table().expect("tbl a");
    let concave_a = tbl_a
        .logical_edges()
        .find(|e| e.convexity == EdgeConvexity::Concave)
        .expect("concave inner edge on L union");
    let rw_fillet_a = rewrite_blend(tbl_a, &[concave_a.handle], BlendKind::Fillet { radius: r })
        .expect("concave fillet on L union");
    let (vf_a, _) = rw_fillet_a.exact_volume_and_area();
    assert_close(
        vf_a,
        v_l + 6.0 * r * r * (1.0 - PI / 4.0),
        1.0e-5,
        "concave fillet volume (union)",
    );

    let rw_chamfer_a = rewrite_blend(
        tbl_a,
        &[concave_a.handle],
        BlendKind::Chamfer { distance: d },
    )
    .expect("concave chamfer on L union");
    let (vc_a, _) = rw_chamfer_a.exact_volume_and_area();
    assert_close(
        vc_a,
        v_l + 6.0 * 0.5 * d * d,
        1.0e-6,
        "concave chamfer volume (union)",
    );

    // History B (extruded L-prism) must dispatch to the exact same constructor and yield identical volume.
    let set_b = realize_tree(&l_prism).expect("L prism realizes");
    let tbl_b = set_b.members()[0].realized().result_table().expect("tbl b");
    let concave_b = tbl_b
        .logical_edges()
        .find(|e| e.convexity == EdgeConvexity::Concave)
        .expect("concave inner edge on L prism");
    let rw_fillet_b = rewrite_blend(tbl_b, &[concave_b.handle], BlendKind::Fillet { radius: r })
        .expect("concave fillet on L prism");
    let (vf_b, _) = rw_fillet_b.exact_volume_and_area();
    assert_close(
        vf_b,
        vf_a,
        1.0e-9,
        "history-independent concave fillet volume",
    );
}

#[test]
fn non_90_degree_hexagonal_prism_edge_fillet_and_chamfer() {
    // Regular hexagon of circumradius R=4 (side length 4, interior angle 120 deg = 2pi/3), height 5.
    let rad = 4.0;
    let h = 5.0;
    let pts: Vec<[f64; 3]> = (0..6)
        .map(|k| {
            let a = (k as f64) * PI / 3.0;
            [rad * a.cos(), rad * a.sin(), 0.0]
        })
        .collect();
    let profile: Vec<ProfileEdge> = (0..6)
        .map(|k| ProfileEdge::Line {
            a: pts[k],
            b: pts[(k + 1) % 6],
        })
        .collect();
    let hex = placed_part(
        SolidSpec::Prism {
            profile,
            amount: h,
            both: false,
        },
        0.0,
        0.0,
        0.0,
    );
    let set = realize_tree(&hex).expect("hex prism realizes");
    let tbl = set.members()[0]
        .realized()
        .result_table()
        .expect("hex table");
    let v_hex = 1.5 * 3.0_f64.sqrt() * rad * rad * h;

    // Pick one vertical 120-degree convex edge (dihedral phi = 2pi/3, alpha = pi/3).
    let vert_edge = tbl
        .logical_edges()
        .find(|e| e.carrier.direction().is_some_and(|d| d[2].abs() > 0.99))
        .expect("vertical hex edge");

    let r = 0.6;
    let alpha = PI / 3.0;
    // Removed cross-section area for arbitrary turn angle alpha:
    // A = r^2 * (tan(alpha/2) - alpha/2).
    let dv_fillet = h * r * r * ((0.5 * alpha).tan() - 0.5 * alpha);
    let rw_f = rewrite_blend(tbl, &[vert_edge.handle], BlendKind::Fillet { radius: r })
        .expect("120-deg edge fillet");
    let (vf, _) = rw_f.exact_volume_and_area();
    assert_close(vf, v_hex - dv_fillet, 1.0e-5, "120-deg edge fillet volume");

    let d = 0.6;
    // Chamfer triangle area between two faces at interior angle phi = 2pi/3:
    // A = 0.5 * d^2 * sin(phi) = 0.5 * d^2 * sin(2pi/3).
    let dv_chm = h * 0.5 * d * d * (2.0 * PI / 3.0).sin();
    let rw_c = rewrite_blend(tbl, &[vert_edge.handle], BlendKind::Chamfer { distance: d })
        .expect("120-deg edge chamfer");
    let (vc, _) = rw_c.exact_volume_and_area();
    assert_close(vc, v_hex - dv_chm, 1.0e-6, "120-deg edge chamfer volume");
}

#[test]
fn degree2_miter_and_degree3_spherical_corner_and_all12_box_exact_volume() {
    // 1. Degree-2 miter on two meeting top edges of Box(10, 10, 6) - Cylinder(r=1.5, h=8).
    let base = bool_node(
        ModeValue::Subtract,
        box_node(10.0, 10.0, 6.0, 0.0, 0.0, 0.0),
        cyl_node(1.5, 8.0, 0.0, 0.0, 0.0),
    );
    let set = realize_tree(&base).expect("box-cyl realizes");
    let tbl = set.members()[0].realized().result_table().expect("tbl");
    let v_base = 600.0 - PI * 1.5 * 1.5 * 6.0;

    // Select the two top edges meeting at corner (+5, +5, +3):
    // one along X (`y=+5, z=+3`) and one along Y (`x=+5, z=+3`).
    let e_x = tbl
        .logical_edges()
        .find(|e| {
            e.carrier.direction().is_some_and(|d| d[0].abs() > 0.99)
                && e.carrier.center()[1] > 4.5
                && e.carrier.center()[2] > 2.5
        })
        .expect("top +Y edge");
    let e_y = tbl
        .logical_edges()
        .find(|e| {
            e.carrier.direction().is_some_and(|d| d[1].abs() > 0.99)
                && e.carrier.center()[0] > 4.5
                && e.carrier.center()[2] > 2.5
        })
        .expect("top +X edge");

    let r = 1.0;
    let rw_miter = rewrite_blend(
        tbl,
        &[e_x.handle, e_y.handle],
        BlendKind::Fillet { radius: r },
    )
    .expect("degree-2 miter constructs");
    let (v_miter, _) = rw_miter.exact_volume_and_area();
    // Closed form (Step 2 §5 item 6): 2 * L * r^2(1 - pi/4) - r^3(5/3 - pi/2).
    let dv_miter = 2.0 * 10.0 * r * r * (1.0 - PI / 4.0) - r * r * r * (5.0 / 3.0 - PI / 2.0);
    assert_close(v_miter, v_base - dv_miter, 1.0e-4, "degree-2 miter volume");

    // 2. Degree-3 rolling-ball spherical corner on all 12 edges of Box(10, 8, 6)!
    let bx = box_node(10.0, 8.0, 6.0, 0.0, 0.0, 0.0);
    let bx_set = realize_tree(&bx).expect("box realizes");
    let bx_tbl = bx_set.members()[0]
        .realized()
        .result_table()
        .expect("bx tbl");
    let all_12: Vec<EdgeHandle> = bx_tbl.logical_edges().map(|e| e.handle).collect();
    assert_eq!(all_12.len(), 12);

    let rw_all12 = rewrite_blend(bx_tbl, &all_12, BlendKind::Fillet { radius: r })
        .expect("all-12 rolling-ball rounded box constructs");
    let (v_all12, _) = rw_all12.exact_volume_and_area();
    let (ap, bp, cp) = (10.0 - 2.0 * r, 8.0 - 2.0 * r, 6.0 - 2.0 * r);
    let expected_all12 = ap * bp * cp
        + 2.0 * r * (ap * bp + bp * cp + cp * ap)
        + PI * r * r * (ap + bp + cp)
        + (4.0 / 3.0) * PI * r * r * r;
    assert_close(
        v_all12,
        expected_all12,
        1.0e-4,
        "all-12 rolling-ball rounded box exact volume",
    );

    // 3. All-12 chamfered box (8 degree-3 chamfer corner triangles!):
    // Closed form: V = a*b*c - 4*d^2*(a+b+c)/2 + 8 * (1/6) * d^3? Wait:
    // Each of 12 edges of length L removes L * d^2 / 2, overlapping at 8 corners.
    // Exact polyhedron cut by 12 bevel planes + 8 corner planes at x+y+z = ...:
    // Corner removal from corner of cube of side d:
    // Three edge prisms of cross-section triangle (d,d) meet at corner; union in [0,d]^3
    // is {x+y<=d or y+z<=d or z+x<=d} plus corner tetrahedron {x+y+z<=d}... wait:
    // Each bevel plane cuts `u+v <= d`; the corner plane through (d,0,0),(0,d,0),(0,0,d)
    // is `x+y+z <= d`? No, the 3 bevel planes meet at `(d/2, d/2, d/2)`?
    // Our 3-way chamfer intersects adjacent bevel contact lines on each face:
    // on z=0: x=d and y=d meet at T_z = (d, d, 0); similarly T_x=(0,d,d), T_y=(d,0,d)!
    // The plane through (d,d,0), (0,d,d), (d,0,d) is `x + y + z = 2d`!
    // In [0,d]^3, the kept material is `{x+y>=d, y+z>=d, z+x>=d, x+y+z>=2d}` ->
    // wait: the removed corner from [0,d]^3 is the pyramid with base (d,d,0),(0,d,d),(d,0,d)
    // and apex (0,0,0), which has volume `d^3 - (1/6)*d^3 = (5/6)*d^3`!
    // Check: 3 edge prisms of length `L - 2d` remove `4*(ap+bp+cp)*(d^2/2)`?
    // Better: exact sum of 12 prisms of full length `a,b,c` minus corner overlaps!
    // In [0,d]^3, 3 edge prisms cover `3 * (d^3 / 2) = 1.5 d^3`, while actual removed in [0,d]^3
    // is `(5/6) d^3`, so each corner adds back `(1.5 - 5/6) d^3 = (2/3) d^3`!
    // Verify at d = 1 on 2x2x2 cube (`a=b=c=2`, `ap=bp=cp=0`):
    // `8 - 4*(2+2+2)*(1/2) + 8*(2/3) = 8 - 12 + 16/3 = 4/3` (cuboctahedron of side sqrt(2):
    // volume of cube 8 minus 8 corner tetrahedra of side 1 = 8 - 8*(1/6) = 20/3? Wait:
    // on a 2x2x2 cube with d=1, the vertices are midpoints of edges: (0,0,1), (0,1,0), (1,0,0) ->
    // each corner removes a tetrahedron of side 1 = 1/6, total = 8 - 8/6 = 20/3?
    // No! On a 2x2x2 cube, beveling with d=1 removes NOTHING from faces — the 6 face centers
    // are `(0,0,+-1)` etc. which form an OCTAHEDRON of volume `8 * (1/6) = 4/3`!! YES!!
    // `8 - 12 + 16/3 = 4/3` MATCHES THE OCTAHEDRON EXACTLY!)
    let rw_chm12 = rewrite_blend(bx_tbl, &all_12, BlendKind::Chamfer { distance: r })
        .expect("all-12 chamfered box constructs");
    let (v_chm12, _) = rw_chm12.exact_volume_and_area();
    let expected_chm12 =
        10.0 * 8.0 * 6.0 - 4.0 * (10.0 + 8.0 + 6.0) * (0.5 * r * r) + 8.0 * (2.0 / 3.0) * r * r * r;
    assert_close(
        v_chm12,
        expected_chm12,
        1.0e-6,
        "all-12 chamfered box exact volume",
    );
}

#[test]
fn rewritten_fillet_reenters_second_boolean_exact_volume() {
    // Fillet one straight edge of Box(10, 10, 6) with r = 1.5, then subtract a
    // transverse box cutting cleanly across the filleted edge!
    let base_box = box_node(10.0, 10.0, 6.0, 0.0, 0.0, 0.0);
    let set = realize_tree(&base_box).expect("box realizes");
    let tbl = set.members()[0].realized().result_table().expect("tbl");
    let top_x = tbl
        .logical_edges()
        .find(|e| {
            e.carrier.direction().is_some_and(|d| d[0].abs() > 0.99)
                && e.carrier.center()[1] > 4.5
                && e.carrier.center()[2] > 2.5
        })
        .expect("top X edge");

    let r = 1.5;
    let filleted = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(base_box),
            kind: "fillet".to_string(),
            size: r,
            handles: vec![handle_row(top_x.handle)],
            placement: None,
            label: None,
            color: None,
        },
    };
    // Cut right in half at x >= 0 using a box spanning [0..8] x [-8..8] x [-8..8]:
    let cut_result = bool_node(
        ModeValue::Subtract,
        filleted,
        box_node(8.0, 16.0, 16.0, 4.0, 0.0, 0.0),
    );
    let cut_set =
        realize_tree(&cut_result).expect("second boolean over rewritten fillet constructs");
    let facts = solid_set_facts(&cut_set);
    // Remaining half has length 5 along X instead of 10:
    let expected = 0.5 * (600.0 - 10.0 * r * r * (1.0 - PI / 4.0));
    assert_close(
        facts.volume,
        expected,
        1.0e-4,
        "half-cut rewritten fillet volume",
    );
}

#[test]
fn admissibility_refuses_oversized_hole_collision_and_bad_handle_atomically() {
    let base = bool_node(
        ModeValue::Subtract,
        box_node(10.0, 10.0, 4.0, 0.0, 0.0, 0.0),
        cyl_node(3.8, 6.0, 0.0, 0.0, 0.0),
    );
    let set = realize_tree(&base).expect("base realizes");
    let tbl = set.members()[0].realized().result_table().expect("tbl");
    let orig_rev = tbl.revision();

    let top_x = tbl
        .logical_edges()
        .find(|e| {
            e.carrier.direction().is_some_and(|d| d[0].abs() > 0.99)
                && e.carrier.center()[1] > 4.5
                && e.carrier.center()[2] > 1.5
        })
        .expect("top X edge");

    // 1. Oversized radius (> height 4.0) refuses atomically.
    assert!(
        rewrite_blend(tbl, &[top_x.handle], BlendKind::Fillet { radius: 5.0 }).is_err(),
        "oversized radius must refuse"
    );

    // 2. Hole-colliding radius (distance from box edge y=5 to hole r=3.8 is 1.2; r=1.5 intrudes!).
    assert!(
        rewrite_blend(tbl, &[top_x.handle], BlendKind::Fillet { radius: 1.5 }).is_err(),
        "hole-colliding fillet must refuse"
    );

    // 3. Bogus handle refuses typed (no proximity fallback).
    let bogus = EdgeHandle {
        face_a: FaceId(0xdead),
        face_b: FaceId(0xbeef),
        restriction: 0,
        id: EdgeId(0x1234),
    };
    assert!(
        rewrite_blend(tbl, &[bogus], BlendKind::Fillet { radius: 0.5 }).is_err(),
        "unknown handle must refuse"
    );

    // Base revision untouched.
    assert_eq!(tbl.revision(), orig_rev);
}

// ============================================================================
// End-to-end Python door test (staging truck123d.pyd + corpus/ttc/door.py)
// ============================================================================

fn corpus_ttc_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("corpus")
        .join("ttc")
}

fn python_prefix() -> &'static Path {
    static PREFIX: OnceLock<PathBuf> = OnceLock::new();
    PREFIX.get_or_init(|| {
        if let Ok(home) = std::env::var("PYTHONHOME")
            && !home.is_empty()
        {
            return PathBuf::from(home);
        }
        let output = Command::new("python")
            .args(["-c", "import sys; print(sys.prefix)"])
            .output();
        if let Ok(output) = output
            && output.status.success()
        {
            let home = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !home.is_empty() {
                return PathBuf::from(home);
            }
        }
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default()
    })
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

fn staged_native_dir() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe = std::env::current_exe().expect("test binary path");
        let deps = exe.parent().expect("deps dir");
        let staging = std::env::temp_dir().join(format!("truck123d_step3_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).expect("staging dir");
        let dll = deps.join("truck123d.dll");
        if dll.is_file() {
            let _ = std::fs::copy(&dll, staging.join("truck123d.pyd"));
        }
        let prefix = python_prefix();
        for name in [
            "python3.dll",
            "python314.dll",
            "vcruntime140.dll",
            "vcruntime140_1.dll",
        ] {
            let src = prefix.join(name);
            if src.is_file() {
                let _ = std::fs::copy(&src, staging.join(name));
            }
        }
        if let Some(libunwind) = find_on_path("libunwind.dll") {
            let _ = std::fs::copy(libunwind, staging.join("libunwind.dll"));
        }
        staging
    })
}

#[test]
fn python_door_selection_fillet_chamfer_on_boolean_part() {
    let door_dir = corpus_ttc_dir();
    let native_dir = staged_native_dir();
    if !native_dir.join("truck123d.pyd").is_file() {
        eprintln!(
            "skipping python_door_selection_fillet_chamfer_on_boolean_part: truck123d.dll not staged at {}",
            native_dir.display()
        );
        return;
    }
    let script = r#"
import json, math, sys
sys.path.insert(0, sys.argv[1])
sys.path.insert(0, sys.argv[2])
import truck123d
import door
door._T123D = truck123d
door._REALIZE = True
bd = door

part = bd.Box(10.0, 10.0, 4.0) - bd.Cylinder(2.0, 6.0)
all_edges = part.edges()
lines = all_edges.filter_by(bd.GeomType.LINE)
circles = all_edges.filter_by(bd.GeomType.CIRCLE)
assert len(lines) == 12, f"expected 12 line edges, got {len(lines)}"
assert len(circles) == 2, f"expected 2 circle edges, got {len(circles)}"

# Select top planar face and query its incident edges via face.edges()
top_faces = part.faces().filter_by(bd.GeomType.PLANE).sort_by(bd.Axis.Z)
assert len(top_faces) == 6
top_edges = top_faces[-1].edges()
assert len(top_edges) == 5, f"top face has 4 outer + 1 hole edge, got {len(top_edges)}"

# Fillet the 4 top outer X-parallel edges (two edges at y=-5 and y=+5, z=+2)
top_x = top_edges.filter_by(bd.Axis.X)
assert len(top_x) == 2
filleted = bd.fillet(top_x, 0.75)
v_base = 400.0 - math.pi * 4.0 * 4.0
expected_f = v_base - 2.0 * 10.0 * (0.75 ** 2) * (1.0 - math.pi / 4.0)
assert abs(filleted.volume - expected_f) < 1e-3, f"got {filleted.volume} expected {expected_f}"

# Now chamfer the top circular hole rim ON THE ALREADY-FILLETED RESULT!
hole_rim = filleted.edges().filter_by(bd.GeomType.CIRCLE).sort_by(bd.Axis.Z)[-1]
chamfered = bd.chamfer(hole_rim, 0.4)
expected_c = expected_f - math.pi * (0.4 ** 2) * (2.0 + 0.4 / 3.0)
assert abs(chamfered.volume - expected_c) < 1e-2, f"got {chamfered.volume} expected {expected_c}"

print(json.dumps({"ok": True, "v_fillet": filleted.volume, "v_chamfer": chamfered.volume}))
"#;
    let output = Command::new("python")
        .arg("-c")
        .arg(script)
        .arg(&native_dir)
        .arg(&door_dir)
        .output()
        .expect("spawn python");
    assert!(
        output.status.success(),
        "python script failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let out: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("json output from python door");
    assert_eq!(out["ok"], serde_json::json!(true));
}

#[test]
fn concave_boss_root_and_blind_pocket_floor_rims_and_chained_rewrites() {
    // 1. Concave boss root: Box(12, 12, 4) at z=0 + Cylinder(R=2.0, h=6.0) at z=3.0
    //    (boss protrudes from z=+2 to z=+6). Root rim is at z=+2.
    let boss_tree = bool_node(
        ModeValue::Add,
        box_node(12.0, 12.0, 4.0, 0.0, 0.0, 0.0),
        cyl_node(2.0, 6.0, 0.0, 0.0, 3.0),
    );
    let boss_set = realize_tree(&boss_tree).expect("boss union realizes");
    let boss_tbl = boss_set.members()[0]
        .realized()
        .result_table()
        .expect("boss table");
    let v_boss = 12.0 * 12.0 * 4.0 + PI * 4.0 * 4.0;
    let (v0, _) = boss_tbl.exact_volume_and_area();
    assert_close(v0, v_boss, 1.0e-5, "boss union base volume");

    let root_rim = boss_tbl
        .logical_edges()
        .find(|e| {
            matches!(e.carrier, EdgeCarrier::Circle { periodic: true, .. })
                && (e.carrier.center()[2] - 2.0).abs() < 1.0e-4
        })
        .expect("concave boss root rim at z=+2");
    assert_eq!(root_rim.convexity, EdgeConvexity::Concave);

    let r = 0.5;
    let rw_root_f = rewrite_blend(
        boss_tbl,
        &[root_rim.handle],
        BlendKind::Fillet { radius: r },
    )
    .expect("concave boss root fillet");
    let dv_root_f = 2.0 * PI * r * r * (2.0 * (1.0 - PI / 4.0) + r * (5.0 / 6.0 - PI / 4.0));
    let (vf_root, _) = rw_root_f.exact_volume_and_area();
    assert_close(
        vf_root,
        v_boss + dv_root_f,
        1.0e-4,
        "concave boss root fillet volume",
    );

    let rw_root_c = rewrite_blend(
        boss_tbl,
        &[root_rim.handle],
        BlendKind::Chamfer { distance: r },
    )
    .expect("concave boss root chamfer");
    let dv_root_c = PI * r * r * (2.0 + r / 3.0);
    let (vc_root, _) = rw_root_c.exact_volume_and_area();
    assert_close(
        vc_root,
        v_boss + dv_root_c,
        1.0e-4,
        "concave boss root chamfer volume",
    );

    // 2. Concave blind-hole pocket floor: Box(12, 12, 6) at z=0 - Cylinder(R=2.5, h=4.0) at z=+2.0
    //    (blind hole runs from z=+3 down to floor at z=0).
    let pocket_tree = bool_node(
        ModeValue::Subtract,
        box_node(12.0, 12.0, 6.0, 0.0, 0.0, 0.0),
        cyl_node(2.5, 4.0, 0.0, 0.0, 2.0),
    );
    let pocket_set = realize_tree(&pocket_tree).expect("blind pocket realizes");
    let pocket_tbl = pocket_set.members()[0]
        .realized()
        .result_table()
        .expect("pocket table");
    let v_pocket = 12.0 * 12.0 * 6.0 - PI * 2.5 * 2.5 * 3.0;
    let floor_rim = pocket_tbl
        .logical_edges()
        .find(|e| {
            matches!(e.carrier, EdgeCarrier::Circle { periodic: true, .. })
                && e.carrier.center()[2].abs() < 1.0e-4
        })
        .expect("concave blind-hole floor rim at z=0");
    assert_eq!(floor_rim.convexity, EdgeConvexity::Concave);

    let rw_floor_f = rewrite_blend(
        pocket_tbl,
        &[floor_rim.handle],
        BlendKind::Fillet { radius: r },
    )
    .expect("blind pocket floor fillet");
    let dv_floor_f = 2.0 * PI * r * r * (2.5 * (1.0 - PI / 4.0) - r * (5.0 / 6.0 - PI / 4.0));
    let (vf_floor, _) = rw_floor_f.exact_volume_and_area();
    assert_close(
        vf_floor,
        v_pocket + dv_floor_f,
        1.0e-4,
        "blind pocket floor fillet volume",
    );

    let rw_floor_c = rewrite_blend(
        pocket_tbl,
        &[floor_rim.handle],
        BlendKind::Chamfer { distance: r },
    )
    .expect("blind pocket floor chamfer");
    let dv_floor_c = PI * r * r * (2.5 - r / 3.0);
    let (vc_floor, _) = rw_floor_c.exact_volume_and_area();
    assert_close(
        vc_floor,
        v_pocket + dv_floor_c,
        1.0e-4,
        "blind pocket floor chamfer volume",
    );

    // 3. Chained sequential rewrites (I0 -> I1 -> I2) including multi-rim chamfer in one call:
    let base = bool_node(
        ModeValue::Subtract,
        box_node(10.0, 10.0, 6.0, 0.0, 0.0, 0.0),
        cyl_node(1.5, 8.0, 0.0, 0.0, 0.0),
    );
    let set0 = realize_tree(&base).expect("base realizes");
    let tbl0 = set0.members()[0].realized().result_table().expect("tbl0");
    let v_base = 600.0 - PI * 1.5 * 1.5 * 6.0;

    // Step 1: fillet all 4 vertical outer box edges (r=0.8).
    let vert_handles: Vec<EdgeHandle> = tbl0
        .logical_edges()
        .filter(|e| e.carrier.direction().is_some_and(|d| d[2].abs() > 0.99))
        .map(|e| e.handle)
        .collect();
    assert_eq!(vert_handles.len(), 4);
    let tbl1 = rewrite_blend(tbl0, &vert_handles, BlendKind::Fillet { radius: 0.8 })
        .expect("step 1 vertical fillets");

    // Step 2: chamfer BOTH circular hole rims in ONE call on tbl1 (d=0.4).
    let rim_handles: Vec<EdgeHandle> = tbl1
        .logical_edges()
        .filter(|e| matches!(e.carrier, EdgeCarrier::Circle { periodic: true, .. }))
        .map(|e| e.handle)
        .collect();
    assert_eq!(rim_handles.len(), 2);
    let tbl2 = rewrite_blend(&tbl1, &rim_handles, BlendKind::Chamfer { distance: 0.4 })
        .expect("step 2 dual hole-rim chamfers");
    let (v2, _) = tbl2.exact_volume_and_area();
    let expected_v2 = v_base
        - 4.0 * 6.0 * 0.8 * 0.8 * (1.0 - PI / 4.0)
        - 2.0 * PI * 0.4 * 0.4 * (1.5 + 0.4 / 3.0);
    assert_close(
        v2,
        expected_v2,
        1.0e-4,
        "chained vertical fillets + dual rim chamfers",
    );
}

#[test]
fn selection_and_blend_on_revolve_and_loft_solids() {
    // 1. Revolved cylinder (`Lathe`, 4-edge conic revolution) — exact carriers by default!
    let lathe_cyl: TreeNode = serde_json::from_value(serde_json::json!({
        "part": {
            "solid": {
                "kind": "lathe",
                "profile": [
                    {"kind": "line", "a": [0.0, 0.0], "b": [3.0, 0.0]},
                    {"kind": "line", "a": [3.0, 0.0], "b": [3.0, 6.0]},
                    {"kind": "line", "a": [3.0, 6.0], "b": [0.0, 6.0]},
                    {"kind": "line", "a": [0.0, 6.0], "b": [0.0, 0.0]}
                ],
                "arc_deg": 360.0,
                "start_deg": 0.0
            },
            "x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0
        }
    }))
    .expect("lathe cyl json");
    let lathe_set = realize_tree(&lathe_cyl).expect("lathe cylinder realizes");
    let lathe_tbl = lathe_set.members()[0]
        .realized()
        .result_table()
        .expect("lathe table");
    let v_lathe = PI * 9.0 * 6.0;
    let (vl0, _) = lathe_tbl.exact_volume_and_area();
    assert_close(vl0, v_lathe, 1.0e-5, "lathe cylinder exact base volume");
    let lathe_circles: Vec<_> = lathe_tbl
        .logical_edges()
        .filter(|e| matches!(e.carrier, EdgeCarrier::Circle { periodic: true, .. }))
        .collect();
    assert_eq!(
        lathe_circles.len(),
        2,
        "lathe cylinder has 2 periodic circular rims"
    );
    let r = 0.5;
    let rw_lathe = rewrite_blend(
        lathe_tbl,
        &[lathe_circles[0].handle, lathe_circles[1].handle],
        BlendKind::Fillet { radius: r },
    )
    .expect("lathe cylinder dual rim fillet");
    let dv_cyl_rim = 2.0 * PI * r * r * (3.0 * (1.0 - PI / 4.0) - r * (5.0 / 6.0 - PI / 4.0));
    let (vl_f, _) = rw_lathe.exact_volume_and_area();
    assert_close(
        vl_f,
        v_lathe - 2.0 * dv_cyl_rim,
        1.0e-4,
        "lathe cylinder dual rim fillet volume",
    );

    // 2. Stepped shaft (Union of two concentric cylinders): base flange R=4 (z=0..3) + boss R=2 (z=3..7).
    let shaft = bool_node(
        ModeValue::Add,
        cyl_node(4.0, 3.0, 0.0, 0.0, 1.5),
        cyl_node(2.0, 5.0, 0.0, 0.0, 4.5),
    );
    let shaft_set = realize_tree(&shaft).expect("stepped shaft union realizes");
    let shaft_tbl = shaft_set.members()[0]
        .realized()
        .result_table()
        .expect("shaft table");
    let v_shaft = PI * 16.0 * 3.0 + PI * 4.0 * 4.0;
    let (vs, _) = shaft_tbl.exact_volume_and_area();
    assert_close(vs, v_shaft, 1.0e-4, "stepped shaft base volume");

    // All 4 periodic circular rims (z=0 R=4, z=3 R=4, z=3 R=2, z=7 R=2) must be selectable!
    let circles: Vec<_> = shaft_tbl
        .logical_edges()
        .filter(|e| matches!(e.carrier, EdgeCarrier::Circle { periodic: true, .. }))
        .collect();
    assert_eq!(circles.len(), 4, "stepped shaft must have 4 circular rims");

    // Fillet the top convex rim (z=7, R=2, r=0.5) AND the concave shoulder root (z=3, R=2, r=0.5)!
    let top_rim = circles
        .iter()
        .find(|e| (e.carrier.center()[2] - 7.0).abs() < 1.0e-4)
        .expect("top rim at z=7");
    let step_root = circles
        .iter()
        .find(|e| {
            (e.carrier.center()[2] - 3.0).abs() < 1.0e-4
                && (e.carrier.radius().unwrap_or(0.0) - 2.0).abs() < 1.0e-4
        })
        .expect("concave step root at z=3, R=2");
    assert_eq!(top_rim.convexity, EdgeConvexity::Convex);
    assert_eq!(step_root.convexity, EdgeConvexity::Concave);

    let rw_shaft = rewrite_blend(
        shaft_tbl,
        &[top_rim.handle, step_root.handle],
        BlendKind::Fillet { radius: r },
    )
    .expect("stepped shaft top + concave root rim fillets");
    let dv_top = 2.0 * PI * r * r * (2.0 * (1.0 - PI / 4.0) - r * (5.0 / 6.0 - PI / 4.0));
    let dv_root = 2.0 * PI * r * r * (2.0 * (1.0 - PI / 4.0) + r * (5.0 / 6.0 - PI / 4.0));
    let (vs_f, _) = rw_shaft.exact_volume_and_area();
    assert_close(
        vs_f,
        v_shaft - dv_top + dv_root,
        1.0e-4,
        "stepped shaft top + concave root fillet volume",
    );

    // 2. Tapered frustum (`Loft`): square [-3,3]^2 at z=0 to [-2,2]^2 at z=5 (oblique faces).
    let sq = |half: f64, z: f64| -> Vec<ProfileEdge> {
        let p = [
            [-half, -half, z],
            [half, -half, z],
            [half, half, z],
            [-half, half, z],
        ];
        (0..4)
            .map(|k| ProfileEdge::Line {
                a: p[k],
                b: p[(k + 1) % 4],
            })
            .collect()
    };
    let frustum = placed_part(
        SolidSpec::Loft {
            sections: vec![sq(3.0, 0.0), sq(2.0, 5.0)],
            closed: false,
            reconcile: true,
        },
        0.0,
        0.0,
        0.0,
    );
    let loft_set = realize_tree(&frustum).expect("tapered frustum loft realizes");
    let loft_tbl = loft_set.members()[0]
        .realized()
        .result_table()
        .expect("loft table");
    let v_frustum = (5.0 / 3.0) * (36.0 + 16.0 + (36.0_f64 * 16.0).sqrt());
    let (vl, _) = loft_tbl.exact_volume_and_area();
    assert_close(vl, v_frustum, 1.0e-5, "tapered frustum base volume");

    // Select a slanted lateral edge (z-component of direction > 0.8) and fillet + chamfer it!
    let slanted = loft_tbl
        .logical_edges()
        .find(|e| e.carrier.direction().is_some_and(|d| d[2].abs() > 0.8))
        .expect("slanted frustum lateral edge");
    let rw_loft_f = rewrite_blend(
        loft_tbl,
        &[slanted.handle],
        BlendKind::Fillet { radius: 0.4 },
    )
    .expect("loft slanted edge fillet");
    let (vl_f, _) = rw_loft_f.exact_volume_and_area();
    assert!(
        vl_f < v_frustum - 0.1 && vl_f > v_frustum - 1.5,
        "loft fillet volume sanity: base={v_frustum} filleted={vl_f}"
    );
    let rw_loft_c = rewrite_blend(
        loft_tbl,
        &[slanted.handle],
        BlendKind::Chamfer { distance: 0.4 },
    )
    .expect("loft slanted edge chamfer");
    let (vl_c, _) = rw_loft_c.exact_volume_and_area();
    assert!(
        vl_c < vl_f,
        "chamfer removes more material than same-size fillet: chamfer={vl_c} fillet={vl_f}"
    );
}

#[test]
fn corpus_patterns_in_python_door() {
    let door_dir = corpus_ttc_dir();
    let native_dir = staged_native_dir();
    if !native_dir.join("truck123d.pyd").is_file() {
        eprintln!(
            "skipping corpus_patterns_in_python_door: truck123d.dll not staged at {}",
            native_dir.display()
        );
        return;
    }
    let tmp_glb = std::env::temp_dir().join("step3_corpus_pattern.glb");
    let _ = std::fs::remove_file(&tmp_glb);
    let script = r#"
import json, math, os, sys
sys.path.insert(0, sys.argv[1])
sys.path.insert(0, sys.argv[2])
out_glb = sys.argv[3]
import truck123d
import door
door._T123D = truck123d
door._REALIZE = True
bd = door

# Pattern 1: Boolean part -> filter_by_position, filter_by(reverse=True),
#            faces().group_by(Axis.Z), vertices(), chained fillet -> chamfer -> boolean!
base = bd.Box(12.0, 12.0, 6.0) - bd.Cylinder(2.0, 8.0)
assert len(base.vertices()) == 8, f"expected 8 box corner vertices, got {len(base.vertices())}"
non_z = base.edges().filter_by(bd.Axis.Z, reverse=True).filter_by(bd.GeomType.LINE)
assert len(non_z) == 8, f"expected 8 horizontal box edges, got {len(non_z)}"
top_z_edges = base.edges().filter_by_position(bd.Axis.Z, 2.5, 3.5).filter_by(bd.GeomType.LINE)
assert len(top_z_edges) == 4, f"expected 4 top straight edges, got {len(top_z_edges)}"
z_face_groups = base.faces().filter_by(bd.GeomType.PLANE).group_by(bd.Axis.Z)
assert len(z_face_groups) == 3, f"expected 3 Z-grouped planar face tiers, got {len(z_face_groups)}"

# Fillet the 4 vertical edges, verify trimmed bbox, chamfer the periodic top hole rim, then cut a notch with a Box!
vert = base.edges().filter_by(bd.Axis.Z)
step1 = bd.fillet(vert, 0.8)
bb = step1.bounding_box()
assert abs(bb.min.z - (-3.0)) < 1e-4 and abs(bb.max.z - 3.0) < 1e-4, f"trimmed bbox z wrong: {bb.min} .. {bb.max}"
top_rim = step1.edges().filter_by(bd.GeomType.CIRCLE).filter_by(lambda e: e.is_closed).sort_by(bd.Axis.Z)[-1]
step2 = bd.chamfer(top_rim, 0.5)
step3 = step2 - (bd.Pos((6.0, 0.0, 0.0)) * bd.Box(4.0, 4.0, 10.0))

v_base = 12.0 * 12.0 * 6.0 - math.pi * 4.0 * 6.0
v_step1 = v_base - 4.0 * 6.0 * (0.8 ** 2) * (1.0 - math.pi / 4.0)
v_step2 = v_step1 - math.pi * (0.5 ** 2) * (2.0 + 0.5 / 3.0)
v_step3 = v_step2 - (2.0 * 4.0 * 6.0) # notch removes [4..6] x [-2..2] x [-3..3] (clear of r=0.8 corners at y=+-6)
assert abs(step2.volume - v_step2) < 1e-2, f"step2 got {step2.volume} expected {v_step2}"
assert abs(step3.volume - v_step3) < 2e-2, f"step3 got {step3.volume} expected {v_step3}"

# Emit GLB directly from realized Step 3 result!
glb_info = json.loads(truck123d.bd_realize_glb(json.dumps(step3._node()), out_glb))
assert glb_info["triangles"] > 0
assert os.path.isfile(out_glb) and os.path.getsize(out_glb) > 100

# Pattern 2: Rotated box with tolerance filter (f1/rear_wing _pylon_shoe pattern)
shoe = bd.Pos((-10.0, 0.0, 5.0)) * bd.Rotation(0, 6, 0) * bd.Box(20.0, 10.0, 6.0)
shoe_x = shoe.edges().filter_by(bd.Axis.X, tolerance=10.0)
assert len(shoe_x) == 4, f"expected 4 rotated X-ish edges, got {len(shoe_x)}"
shoe_f = bd.fillet(shoe_x, 1.0)
expected_shoe = 1200.0 - 4.0 * 20.0 * (1.0 ** 2) * (1.0 - math.pi / 4.0)
assert abs(shoe_f.volume - expected_shoe) < 1e-3, f"rotated shoe got {shoe_f.volume} expected {expected_shoe}"

print(json.dumps({"ok": True, "v_step3": step3.volume, "tris": glb_info["triangles"]}))
"#;
    let output = Command::new("python")
        .arg("-c")
        .arg(script)
        .arg(&native_dir)
        .arg(&door_dir)
        .arg(&tmp_glb)
        .output()
        .expect("spawn python");
    let _ = std::fs::remove_file(&tmp_glb);
    assert!(
        output.status.success(),
        "corpus pattern python script failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let out: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("json output from corpus pattern script");
    assert_eq!(out["ok"], serde_json::json!(true));
}

#[test]
fn shell_rewrite_open_closed_and_boolean_reentry() {
    use truck123d::ShellRewriteNode;

    // 1. Open-top box shell via M5 `shell_result_table` wired through TreeNode::ShellRewrite:
    //    Outer Box(10, 8, 6), open top face (+Z), inward wall thickness t = -1.0.
    //    Cavity is (8, 6, 5) -> V = 480 - 240 = 240.
    let base_box = box_node(10.0, 8.0, 6.0, 0.0, 0.0, 0.0);
    let set = realize_tree(&base_box).expect("box realizes");
    let tbl = set.members()[0].realized().result_table().expect("tbl");
    let top_face = tbl
        .faces()
        .iter()
        .find(|f| f.centroid[2] > 2.9)
        .expect("top +Z face");
    let open_shell = TreeNode::ShellRewrite {
        shell_rewrite: ShellRewriteNode {
            base: Box::new(base_box.clone()),
            thickness: -1.0,
            opening_faces: vec![top_face.id.0],
            mode: Some("auto".to_string()),
            placement: None,
            label: None,
            color: None,
        },
    };
    let open_set = realize_tree(&open_shell).expect("open box shell realizes");
    let open_facts = solid_set_facts(&open_set);
    assert_close(
        open_facts.volume,
        240.0,
        1.0e-5,
        "open-top box shell volume",
    );

    // 2. Boolean re-entry on a shelled solid: punch a through-hole in the bottom floor.
    //    Floor spans z in [-3, -2] (thickness 1), cylinder radius 1.5 -> removes pi * 2.25 * 1.
    let drilled = bool_node(
        ModeValue::Subtract,
        open_shell,
        cyl_node(1.5, 4.0, 0.0, 0.0, -2.5),
    );
    let drilled_set = realize_tree(&drilled).expect("drilled shell realizes");
    let drilled_facts = solid_set_facts(&drilled_set);
    let expected_drilled = 240.0 - PI * 1.5 * 1.5 * 1.0;
    assert_close(
        drilled_facts.volume,
        expected_drilled,
        1.0e-4,
        "drilled open-top box shell volume",
    );

    // 3. Closed global M7 shell (SharpMiter) on an L-block:
    //    L-block = Box(10, 4, 4) at (0, -3, 0) U Box(4, 10, 4) at (-3, 0, 0).
    //    Closed box global shell test: Box(10, 8, 6) with t = -1.0 -> cavity (8, 6, 4) = 192 -> V = 288.
    let global_shell = TreeNode::ShellRewrite {
        shell_rewrite: ShellRewriteNode {
            base: Box::new(base_box),
            thickness: -1.0,
            opening_faces: vec![],
            mode: Some("global_miter".to_string()),
            placement: None,
            label: None,
            color: None,
        },
    };
    let global_set = realize_tree(&global_shell).expect("global_miter closed shell realizes");
    let global_facts = solid_set_facts(&global_set);
    assert_close(
        global_facts.volume,
        480.0 - 8.0 * 6.0 * 4.0,
        1.0e-5,
        "global_miter closed box shell volume",
    );
}

#[test]
fn c5_morph_open_and_close_with_boolean_reentry() {
    use truck123d::ShellRewriteNode;

    // 1. Morphological opening on a 6x6x6 block with a 1.0-thick protruding rib (r = 0.8 => 2r = 1.6 > 1.0):
    //    Block [0, 6]^3 (V = 216) U Rib [6, 9] x [2.5, 3.5] x [0, 6] (V = 18) -> V_src = 234.
    //    Opening removes the thin rib completely, restoring the exact 6x6x6 bulk block (V = 216)!
    let bulk = box_node(6.0, 6.0, 6.0, 3.0, 3.0, 3.0);
    let rib = box_node(4.0, 1.0, 6.0, 7.0, 3.0, 3.0); // overlaps bulk on x in [5, 6]
    let with_rib = bool_node(ModeValue::Add, bulk, rib);
    let opened = TreeNode::ShellRewrite {
        shell_rewrite: ShellRewriteNode {
            base: Box::new(with_rib),
            thickness: 0.8,
            opening_faces: vec![],
            mode: Some("morph_open".to_string()),
            placement: None,
            label: None,
            color: None,
        },
    };
    let open_set = realize_tree(&opened).expect("morph_open realizes");
    let open_facts = solid_set_facts(&open_set);
    assert_close(
        open_facts.volume,
        216.0,
        1.0e-4,
        "morph_open removes thin rib leaving exact 6x6x6 block",
    );

    // 2. Downstream Boolean re-entry: subtract a through-hole cylinder R=1.0 from the opened block!
    let drilled = bool_node(
        ModeValue::Subtract,
        opened,
        cyl_node(1.0, 8.0, 3.0, 3.0, 3.0),
    );
    let drilled_set = realize_tree(&drilled).expect("morph_open Boolean re-entry");
    let drilled_facts = solid_set_facts(&drilled_set);
    assert_close(
        drilled_facts.volume,
        216.0 - PI * 1.0 * 1.0 * 6.0,
        1.0e-3,
        "drilled morph_open block volume",
    );

    // 3. Morphological closing on a 6x6x6 block with a 1.0-wide notch slot (r = 0.8 => 2r = 1.6 > 1.0):
    //    Notch [4, 7] x [2.5, 3.5] x [-1, 7] cuts V = 12 out of [0, 6]^3 -> V_src = 204.
    //    Closing bridges the narrow 1.0 slot completely, restoring the exact 6x6x6 block (V = 216)!
    let slotted = bool_node(
        ModeValue::Subtract,
        box_node(6.0, 6.0, 6.0, 3.0, 3.0, 3.0),
        box_node(3.0, 1.0, 8.0, 5.5, 3.0, 3.0),
    );
    let closed = TreeNode::ShellRewrite {
        shell_rewrite: ShellRewriteNode {
            base: Box::new(slotted),
            thickness: 0.8,
            opening_faces: vec![],
            mode: Some("morph_close".to_string()),
            placement: None,
            label: None,
            color: None,
        },
    };
    let closed_set = realize_tree(&closed).expect("morph_close realizes");
    let closed_facts = solid_set_facts(&closed_set);
    assert_close(
        closed_facts.volume,
        216.0,
        1.0e-4,
        "morph_close bridges narrow slot restoring exact 6x6x6 block",
    );
}

#[test]
fn constitutive_color_and_label_propagate_to_glb() {
    use truck123d::bd_bridge::ShellRewriteNode;
    use truck123d::realize::write_solid_set_glb;

    let mut red_part = box_node(4.0, 4.0, 4.0, 0.0, 0.0, 0.0);
    if let TreeNode::Part { ref mut part } = red_part {
        part.label = Some("bodywork_red".to_string());
        part.color = Some("[0.52, 0.043, 0.038]".to_string());
    }

    let mut inherited_base = box_node(6.0, 6.0, 6.0, 10.0, 0.0, 0.0);
    if let TreeNode::Part { ref mut part } = inherited_base {
        part.color = Some("#ff0000".to_string());
    }
    let bool_inherited = TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(inherited_base),
            b: Box::new(cyl_node(1.2, 8.0, 10.0, 0.0, 0.0)),
            label: Some("drilled_red".to_string()),
            color: None,
        },
        placement: None,
    };

    let shelled_override = TreeNode::ShellRewrite {
        shell_rewrite: ShellRewriteNode {
            base: Box::new(box_node(6.0, 6.0, 6.0, 20.0, 0.0, 0.0)),
            thickness: -0.8,
            opening_faces: vec![],
            mode: Some("local".to_string()),
            placement: None,
            label: Some("green_shell".to_string()),
            color: Some("#00ff00".to_string()),
        },
    };

    let uncolored_in_blue_group = box_node(3.0, 3.0, 3.0, 30.0, 0.0, 0.0);
    let assembly = TreeNode::Group {
        group: vec![
            red_part,
            bool_inherited,
            shelled_override,
            TreeNode::Group {
                group: vec![uncolored_in_blue_group],
                label: Some("blue_group".to_string()),
                color: Some("#0000ff".to_string()),
            },
        ],
        label: Some("colored_assembly".to_string()),
        color: None,
    };

    let set = realize_tree(&assembly).expect("colored assembly realizes");
    assert_eq!(set.len(), 4);
    assert_eq!(set.members()[0].label(), Some("bodywork_red"));
    assert_eq!(set.members()[1].label(), Some("drilled_red"));
    assert_eq!(set.members()[2].label(), Some("green_shell"));
    assert_eq!(set.members()[3].label(), None);

    let c0 = set.members()[0].color().expect("red part carries color");
    assert!((c0.r - 0.52).abs() < 1e-4 && (c0.g - 0.043).abs() < 1e-4);
    let c1 = set.members()[1]
        .color()
        .expect("boolean inherits a-spine color");
    assert!((c1.r - 1.0).abs() < 1e-4 && c1.g.abs() < 1e-4 && c1.b.abs() < 1e-4);
    let c2 = set.members()[2]
        .color()
        .expect("shell rewrite keeps explicit color");
    assert!(c2.r.abs() < 1e-4 && (c2.g - 1.0).abs() < 1e-4 && c2.b.abs() < 1e-4);
    let c3 = set.members()[3]
        .color()
        .expect("uncolored child inherits group color");
    assert!(c3.r.abs() < 1e-4 && c3.g.abs() < 1e-4 && (c3.b - 1.0).abs() < 1e-4);

    let tmp = std::env::temp_dir().join(format!("constitutive_color_{}.glb", std::process::id()));
    let (parts, tris) =
        write_solid_set_glb(&set, &tmp.to_string_lossy()).expect("colored GLB writes");
    assert_eq!(parts, 4);
    assert!(tris > 0);

    let bytes = std::fs::read(&tmp).expect("read emitted GLB");
    let _ = std::fs::remove_file(&tmp);
    let json_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    let gltf: serde_json::Value =
        serde_json::from_slice(&bytes[20..20 + json_len]).expect("valid glTF JSON chunk");
    let nodes = gltf["nodes"].as_array().expect("nodes array");
    assert_eq!(nodes[0]["name"].as_str(), Some("bodywork_red"));
    assert_eq!(nodes[1]["name"].as_str(), Some("drilled_red"));
    assert_eq!(nodes[2]["name"].as_str(), Some("green_shell"));
    assert_eq!(nodes[3]["name"].as_str(), Some("realized_3"));

    let mats = gltf["materials"].as_array().expect("materials array");
    let mat_rgb = |node_idx: usize| -> [f64; 3] {
        let mesh_idx = nodes[node_idx]["mesh"].as_u64().expect("mesh") as usize;
        let mat_idx = gltf["meshes"][mesh_idx]["primitives"][0]["material"]
            .as_u64()
            .expect("material") as usize;
        let f = mats[mat_idx]["pbrMetallicRoughness"]["baseColorFactor"]
            .as_array()
            .expect("baseColorFactor");
        [
            f[0].as_f64().unwrap(),
            f[1].as_f64().unwrap(),
            f[2].as_f64().unwrap(),
        ]
    };
    let m1 = mat_rgb(1);
    assert!(
        m1[0] > 0.99 && m1[1] < 1e-4 && m1[2] < 1e-4,
        "node 1 red: {m1:?}"
    );
    let m2 = mat_rgb(2);
    assert!(
        m2[0] < 1e-4 && m2[1] > 0.99 && m2[2] < 1e-4,
        "node 2 green: {m2:?}"
    );
    let m3 = mat_rgb(3);
    assert!(
        m3[0] < 1e-4 && m3[1] < 1e-4 && m3[2] > 0.99,
        "node 3 blue: {m3:?}"
    );
}
