//! Fixture-first integration tests for Wave 5 Packet W5-1A (Epic #7121):
//! R6 `AssemblyNonManifold` at degenerate fillet and chamfer limits.
//!
//! Covers:
//! 1. AC-1: Chamfer running to a point (triangular wedge bevel face & corner-vertex snapping).
//! 2. AC-2: Meeting rounds (pinched trapezoidal strip, all-12-edge half-height slab,
//!    and `CurvedTripleCorner::spherical_patch_net` exact rational sphere patch).
//! 3. AC-3: Fillet/chamfer consuming an entire face (`W/2` stadium, `H/2` slab,
//!    circular rim pole collapse to hemisphere/cone, cylinder wall consumption).
//! 4. AC-5: Rigid-transform invariance (`id` vs `far_rot`) and A7 refusal attribution
//!    (`Proposition::SolidAdmissible` + `Backing::Disproven` on overrun vs
//!    `Backing::NotBuilt` on unsupported configurations).

use std::f64::consts::{PI, SQRT_2};

use truck_epistemics::realize::{Backing, Proposition, RefusalKind};
use truck_epistemics::{P2GradeRequirement, Policy, Requirement, with_construction_policy};
use truck_shapeops::boolean::blend_curved::procedural::CurvedTripleCorner;
use truck_shapeops::boolean::blend_rewrite::{BlendKind, rewrite_blend};
use truck_shapeops::boolean::proc_geom::{AnalyticSurface, SurfaceDag};
use truck_shapeops::boolean::result_table::{EdgeCarrier, EdgeConvexity, FaceCarrier, ResultTable};
use truck_shapeops::boolean::shell_rewrite::{shell_result_table, shell_result_table_stage};
use truck123d::bd_bridge::{
    BooleanNode, PartSpec, ProfileEdge, RotationFrame, SolidSpec, TreeNode,
};
use truck123d::realize::{realize_tree, solid_set_facts};
use truck123d::{BlendHandleRow, BlendRewriteNode};

const REL_TOL: f64 = 1.0e-7; // H-3: test relative accuracy tolerance
const FAR_SHIFT: [f64; 3] = [1234.5678, -2345.6789, 3456.7891];

fn far_rot_matrix() -> [[f64; 3]; 3] {
    let inv = 1.0 / (1.0_f64 + 4.0 + 9.0).sqrt();
    let (kx, ky, kz) = (1.0 * inv, 2.0 * inv, 3.0 * inv);
    let (c, s) = (0.7371_f64.cos(), 0.7371_f64.sin());
    let omc = 1.0 - c;
    [
        [
            c + kx * kx * omc,
            kx * ky * omc - kz * s,
            kx * kz * omc + ky * s,
        ],
        [
            ky * kx * omc + kz * s,
            c + ky * ky * omc,
            ky * kz * omc - kx * s,
        ],
        [
            kz * kx * omc - ky * s,
            kz * ky * omc + kx * s,
            c + kz * kz * omc,
        ],
    ]
}

fn mat_vec(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn apply_far_rot(node: &TreeNode) -> TreeNode {
    let m = far_rot_matrix();
    match node {
        TreeNode::Part { part } => {
            let mut out = part.clone();
            let pos = mat_vec(&m, [part.x, part.y, part.z]);
            out.x = pos[0] + FAR_SHIFT[0];
            out.y = pos[1] + FAR_SHIFT[1];
            out.z = pos[2] + FAR_SHIFT[2];
            let base_rot = match part.rotation {
                Some(r) => r,
                None => {
                    let (s, c) = part.rz.to_radians().sin_cos();
                    RotationFrame {
                        x_dir: [c, s, 0.0],
                        y_dir: [-s, c, 0.0],
                        z_dir: [0.0, 0.0, 1.0],
                    }
                }
            };
            out.rz = 0.0;
            out.rotation = Some(RotationFrame {
                x_dir: mat_vec(&m, base_rot.x_dir),
                y_dir: mat_vec(&m, base_rot.y_dir),
                z_dir: mat_vec(&m, base_rot.z_dir),
            });
            TreeNode::Part { part: out }
        }
        TreeNode::Boolean { boolean, placement } => {
            assert!(placement.is_none());
            TreeNode::Boolean {
                boolean: BooleanNode {
                    mode: boolean.mode,
                    a: Box::new(apply_far_rot(&boolean.a)),
                    b: Box::new(apply_far_rot(&boolean.b)),
                    label: boolean.label.clone(),
                    color: boolean.color.clone(),
                },
                placement: None,
            }
        }
        other => panic!("unsupported node in apply_far_rot: {other:?}"),
    }
}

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

fn box_node(l: f64, w: f64, h: f64, x: f64, y: f64, z: f64) -> TreeNode {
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

fn cyl_node(r: f64, h: f64, x: f64, y: f64, z: f64) -> TreeNode {
    placed(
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

fn prism_from_2d(pts: &[[f64; 2]], amount: f64) -> TreeNode {
    let mut profile = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        profile.push(ProfileEdge::Line {
            a: [a[0], a[1], 0.0],
            b: [b[0], b[1], 0.0],
        });
    }
    placed(
        SolidSpec::Prism {
            profile,
            amount,
            both: false,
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

fn realize_table(node: &TreeNode) -> ResultTable {
    let set = realize_tree(node).expect("base solid realizes");
    assert_eq!(set.members().len(), 1);
    set.members()[0]
        .realized()
        .result_table()
        .expect("result table present")
        .clone()
}

fn assert_rel(actual: f64, expected: f64, tol: f64, label: &str) {
    let denom = expected.abs().max(1.0);
    let err = (actual - expected).abs() / denom;
    assert!(
        err <= tol,
        "{label}: actual={actual:.12}, expected={expected:.12}, rel_err={err:.3e} > tol={tol:.3e}"
    );
}

fn assert_table_facts(tbl: &ResultTable, exp_vol: f64, exp_area: f64, label: &str) {
    let (vol, area) = tbl.exact_volume_and_area();
    assert_rel(vol, exp_vol, REL_TOL, &format!("{label}.volume"));
    assert_rel(area, exp_area, REL_TOL, &format!("{label}.area"));
}

#[test]
fn chamfer_running_to_point_wedge_triangle_exact() {
    let wedge = placed(
        SolidSpec::Polyhedron {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [10.0, 8.0, 0.0],
                [0.0, 8.0, 0.0],
                [5.0, 0.0, 6.0],
            ],
            faces: vec![
                vec![0, 3, 2, 1],
                vec![0, 1, 4],
                vec![3, 4, 2],
                vec![0, 4, 3],
                vec![1, 2, 4],
            ],
            nets: Vec::new(),
            face_nets: Vec::new(),
        },
        0.0,
        0.0,
        0.0,
    );

    let exp_vol = 40.0;
    let exp_area = 70.0 + 30.0 * SQRT_2 + 2.0 * 61.0_f64.sqrt();

    for (tag, node) in [("id", wedge.clone()), ("far_rot", apply_far_rot(&wedge))] {
        let tbl = realize_table(&node);
        // Pick the bottom-front edge of length 10 where the quad base meets the vertical
        // triangular front face at 90 degrees (`cos(angle) == 0`).
        let target = tbl
            .logical_edges()
            .find(|e| {
                let fl = &tbl.faces()[e.face_left];
                let fr = &tbl.faces()[e.face_right];
                let a = tbl.vertices()[e.chain[0]].point;
                let b = tbl.vertices()[*e.chain.last().expect("end")].point;
                let len =
                    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
                let (FaceCarrier::Plane { normal: nl, .. }, FaceCarrier::Plane { normal: nr, .. }) =
                    (&fl.carrier, &fr.carrier)
                else {
                    return false;
                };
                let dot_n = nl[0] * nr[0] + nl[1] * nr[1] + nl[2] * nr[2];
                ((fl.outer.len() == 3 && fr.outer.len() == 4)
                    || (fl.outer.len() == 4 && fr.outer.len() == 3))
                    && (len - 10.0).abs() < 1.0e-6 // H-3: test edge length selector
                    && dot_n.abs() < 1.0e-6 // H-3: test normal dot selector
            })
            .expect("base-front edge on wedge");

        let out = rewrite_blend(&tbl, &[target.handle], BlendKind::Chamfer { distance: 6.0 })
            .expect("chamfer running to apex point succeeds");
        assert_eq!(
            out.faces().len(),
            5,
            "{tag}: consumed triangle + 3-gon bevel leaves 5 faces"
        );
        assert!(
            out.faces().iter().any(|f| f.outer.len() == 3),
            "{tag}: bevel face must collapse to a 3-vertex triangle"
        );
        assert_table_facts(&out, exp_vol, exp_area, &format!("wedge_tri_{tag}"));
    }
}

#[test]
fn fillet_half_width_exact_stadium_and_far_rot() {
    let base = box_node(20.0, 16.0, 10.0, 10.0, 8.0, 5.0);
    let exp_vol = 4.0 * 16.0 * 10.0 + PI * 64.0 * 10.0;
    let exp_area = 2.0 * (4.0 * 16.0 + PI * 64.0) + 2.0 * 4.0 * 10.0 + 2.0 * PI * 8.0 * 10.0;

    for (tag, node) in [("id", base.clone()), ("far_rot", apply_far_rot(&base))] {
        let tbl = realize_table(&node);
        // Find the 4 edges of length 10 (the height of the box).
        let vert_edges: Vec<_> = tbl
            .logical_edges()
            .filter(|e| {
                let a = tbl.vertices()[e.chain[0]].point;
                let b = tbl.vertices()[*e.chain.last().expect("end")].point;
                let len =
                    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
                (len - 10.0).abs() < 1.0e-6 // H-3: test edge length selector
            })
            .map(|e| e.handle)
            .collect();
        assert_eq!(vert_edges.len(), 4);

        let out = rewrite_blend(&tbl, &vert_edges, BlendKind::Fillet { radius: 8.0 })
            .expect("W/2 stadium fillet succeeds");
        // Two consumed width-16 planar faces vanish, leaving 2 caps + 2 length-20 sides + 4 cylinders = 8 faces.
        assert_eq!(out.faces().len(), 8, "{tag}: stadium has 8 faces");
        assert_table_facts(&out, exp_vol, exp_area, &format!("stadium_{tag}"));
    }
}

#[test]
fn fillet_all_12_edges_half_height_exact_slab() {
    let base = box_node(20.0, 16.0, 10.0, 10.0, 8.0, 5.0);
    let r = 5.0;
    let (a, b, c) = (20.0 - 2.0 * r, 16.0 - 2.0 * r, 10.0 - 2.0 * r);
    let exp_vol = a * b * c
        + 2.0 * r * (a * b + b * c + c * a)
        + PI * r * r * (a + b + c)
        + (4.0 / 3.0) * PI * r.powi(3);
    let exp_area = 2.0 * a * b + 2.0 * PI * r * (a + b) + 4.0 * PI * r * r;

    for (tag, node) in [("id", base.clone()), ("far_rot", apply_far_rot(&base))] {
        let tbl = realize_table(&node);
        let all_edges: Vec<_> = tbl.logical_edges().map(|e| e.handle).collect();
        assert_eq!(all_edges.len(), 12);

        let out = rewrite_blend(&tbl, &all_edges, BlendKind::Fillet { radius: r })
            .expect("all-12-edge H/2 slab succeeds");
        assert_table_facts(&out, exp_vol, exp_area, &format!("slab_h2_{tag}"));
    }
}

#[test]
fn circular_rim_pole_collapse_and_cylinder_consumption() {
    // 1. Top rim fillet r = R (hemisphere dome, top plane consumed to pole).
    let cyl = cyl_node(10.0, 20.0, 0.0, 0.0, 10.0);
    let exp_hemi_vol = PI * 100.0 * 10.0 + (2.0 / 3.0) * PI * 1000.0;
    let exp_hemi_area = PI * 100.0 + 2.0 * PI * 10.0 * 10.0 + 2.0 * PI * 100.0;

    for (tag, node) in [("id", cyl.clone()), ("far_rot", apply_far_rot(&cyl))] {
        let tbl = realize_table(&node);
        let rims: Vec<_> = tbl
            .logical_edges()
            .filter(|e| matches!(e.carrier, EdgeCarrier::Circle { periodic: true, .. }))
            .collect();
        assert_eq!(rims.len(), 2);
        let top_h = rims[0].handle;

        let hemi = rewrite_blend(&tbl, &[top_h], BlendKind::Fillet { radius: 10.0 })
            .expect("full hemisphere rim fillet succeeds");
        assert_table_facts(&hemi, exp_hemi_vol, exp_hemi_area, &format!("hemi_{tag}"));

        // 2. Top rim chamfer c = R (full cone cap, top plane consumed to apex pole).
        let exp_cone_vol = PI * 100.0 * 10.0 + (1.0 / 3.0) * PI * 100.0 * 10.0;
        let exp_cone_area = PI * 100.0 + 2.0 * PI * 10.0 * 10.0 + PI * 10.0 * (10.0 * SQRT_2);
        let cone = rewrite_blend(&tbl, &[top_h], BlendKind::Chamfer { distance: 10.0 })
            .expect("full cone rim chamfer succeeds");
        assert_table_facts(&cone, exp_cone_vol, exp_cone_area, &format!("cone_{tag}"));
    }

    // 3. Cylinder h = 12, fillet top r = 6 then bottom r = 6 (consumes cylinder wall cleanly).
    let short_cyl = cyl_node(10.0, 12.0, 0.0, 0.0, 6.0);
    let tbl_short = realize_table(&short_cyl);
    let rim_a = tbl_short
        .logical_edges()
        .find(|e| e.carrier.center()[2] > 6.0)
        .expect("top rim")
        .handle;
    let mid = rewrite_blend(&tbl_short, &[rim_a], BlendKind::Fillet { radius: 6.0 })
        .expect("first rim succeeds");
    let rim_b = mid
        .logical_edges()
        .find(|e| {
            matches!(e.carrier, EdgeCarrier::Circle { periodic: true, .. })
                && e.carrier.center()[2] < 1.0
        })
        .expect("bottom rim")
        .handle;
    let pill = rewrite_blend(&mid, &[rim_b], BlendKind::Fillet { radius: 6.0 })
        .expect("second rim consuming cylinder wall succeeds");
    assert!(
        !pill
            .faces()
            .iter()
            .any(|f| matches!(f.carrier, FaceCarrier::Cylinder { .. })),
        "consumed cylinder wall must be pruned"
    );
    let exp_pill_vol = 2.0 * (PI * 16.0 * 6.0 + 18.0 * PI * (4.0 * PI + 8.0));
    let exp_pill_area = 2.0 * PI * 16.0 + 2.0 * (2.0 * PI * (4.0 + 12.0 / PI) * (3.0 * PI));
    assert_table_facts(&pill, exp_pill_vol, exp_pill_area, "pill_cyl_consumed");
}

#[test]
fn meeting_rounds_trapezoid_and_curved_triple_corner() {
    // 1. Trapezoidal prism where the two top-edge fillets kiss at (6, 4) consuming the width-6 face.
    let trap = prism_from_2d(&[[0.0, 0.0], [12.0, 0.0], [9.0, 4.0], [3.0, 4.0]], 6.0);
    let tbl = realize_table(&trap);
    let top_edges: Vec<_> = tbl
        .logical_edges()
        .filter(|e| {
            let a = tbl.vertices()[e.chain[0]].point;
            let b = tbl.vertices()[*e.chain.last().expect("end")].point;
            (a[0] - b[0]).abs() < 1.0e-9 && (a[1] - b[1]).abs() < 1.0e-9 && a[1] > 3.5 // H-3: test edge selector
        })
        .map(|e| e.handle)
        .collect();
    assert_eq!(top_edges.len(), 2);

    let chamfered = rewrite_blend(&tbl, &top_edges, BlendKind::Chamfer { distance: 3.0 })
        .expect("meeting chamfers on narrow face succeed");
    // Trapezoid area = 0.5*(12+6)*4 = 36, vol = 36*6 = 216.
    // Each chamfer removes triangle between (3,4), (6,4), and (0.6, 0.8)? Check exact perpendicular setback 3.0:
    // Left slope normal is (-4/5, 3/5), edge from (3,4) to (0,0) has length 5, setback 3.0 from (3,4) along slope
    // reaches (3 - 1.8, 4 - 2.4) = (1.2, 1.6); intersection with y=4 at (6,4):
    // bevel triangle at z=const has vertices (3,4), (6,4), (1.2, 1.6): area = 0.5 * 3.0 * 2.4 = 3.6 each!
    let exp_chm_vol = (36.0 - 2.0 * 3.6) * 6.0;
    let bevel_len = (4.8_f64.powi(2) + 2.4_f64.powi(2)).sqrt();
    let base_area = 36.0 - 2.0 * 3.6;
    let exp_chm_area = 2.0 * base_area + (12.0 + 2.0 * 2.0 + 2.0 * bevel_len) * 6.0;
    assert_table_facts(
        &chamfered,
        exp_chm_vol,
        exp_chm_area,
        "trap_meeting_chamfer",
    );

    let filleted = rewrite_blend(&tbl, &top_edges, BlendKind::Fillet { radius: 6.0 })
        .expect("meeting rounds on narrow face succeed");
    let (v_f, a_f) = filleted.exact_volume_and_area();
    assert!(v_f > 0.0 && v_f < 216.0 && a_f > 0.0);

    // 2. Non-orthogonal CurvedTripleCorner::spherical_patch_net exact sphere & boundary match.
    let mut dag = SurfaceDag::new();
    let pl_z = dag.add_analytic(AnalyticSurface::Plane {
        origin: [0.0, 0.0, 0.0],
        normal: [0.0, 0.0, -1.0],
        u_axis: [1.0, 0.0, 0.0],
        v_axis: [0.0, 1.0, 0.0],
    });
    let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
        origin: [0.0, 0.0, 0.0],
        axis: [0.0, 0.0, 1.0],
        u_axis: [1.0, 0.0, 0.0],
        v_axis: [0.0, 1.0, 0.0],
        radius: 10.0,
        outward_radial: true,
    });
    let pl_oblique = dag.add_analytic(AnalyticSurface::Plane {
        origin: [6.0, 0.0, 0.0],
        normal: [0.8, 0.0, 0.6],
        u_axis: [0.0, 1.0, 0.0],
        v_axis: [-0.6, 0.0, 0.8],
    });
    let triple = CurvedTripleCorner::build(
        &dag,
        [pl_z, cyl, pl_oblique],
        [-1.0, -1.0, -1.0],
        2.0,
        [[4.0, 6.5], [1.0, 2.0], [6.5, 2.0]],
        1.0e-12, // H-3: test triple corner solver tol
    )
    .expect("oblique curved triple corner");
    let net = triple
        .spherical_patch_net(8)
        .expect("non-orthogonal stereographic spherical patch net");
    assert_eq!(net.loop_uv().len(), 24);
    for uv in net.loop_uv() {
        let p = net.eval_uv(*uv).expect("eval boundary");
        let dist = ((p[0] - triple.corner.center[0]).powi(2)
            + (p[1] - triple.corner.center[1]).powi(2)
            + (p[2] - triple.corner.center[2]).powi(2))
        .sqrt();
        assert!((dist - 2.0).abs() < 1.0e-10); // H-3: test sphere distance tolerance
    }
}

#[test]
fn overrun_refusals_emit_solid_admissible_p2() {
    // 1. Fillet radius > W/2 (degenerate/fillet-over-limit-r6) via realize_tree:
    //    must refuse with AssemblyNonManifold, Backing::Disproven, Proposition::SolidAdmissible.
    let base = box_node(20.0, 16.0, 10.0, 10.0, 8.0, 5.0);
    let tbl = realize_table(&base);
    let vert_handles: Vec<_> = tbl
        .logical_edges()
        .filter(|e| {
            let a = tbl.vertices()[e.chain[0]].point;
            let b = tbl.vertices()[*e.chain.last().expect("end")].point;
            (a[0] - b[0]).abs() < 1.0e-9 && (a[1] - b[1]).abs() < 1.0e-9 // H-3: test edge selector
        })
        .map(|e| handle_row(e.handle))
        .collect();
    assert_eq!(vert_handles.len(), 4);

    let overrun_node = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(base),
            kind: "fillet".to_string(),
            size: 8.5,
            handles: vert_handles,
            placement: None,
            label: None,
            color: None,
        },
    };
    let refusal = realize_tree(&overrun_node).expect_err("overrun must refuse");
    assert_eq!(refusal.kind(), RefusalKind::AssemblyNonManifold);
    assert_eq!(refusal.backing(), Backing::Disproven);
    assert_eq!(refusal.subject(), Proposition::SolidAdmissible);

    // 2. Circular rim radius > R must also refuse with Proposition::SolidAdmissible.
    let cyl = cyl_node(10.0, 20.0, 0.0, 0.0, 10.0);
    let cyl_tbl = realize_table(&cyl);
    let top_rim = cyl_tbl
        .logical_edges()
        .find(|e| matches!(e.carrier, EdgeCarrier::Circle { periodic: true, .. }))
        .expect("rim")
        .handle;
    let rim_overrun = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(cyl),
            kind: "fillet".to_string(),
            size: 10.5,
            handles: vec![handle_row(top_rim)],
            placement: None,
            label: None,
            color: None,
        },
    };
    let rim_refusal = realize_tree(&rim_overrun).expect_err("rim overrun must refuse");
    assert_eq!(rim_refusal.kind(), RefusalKind::AssemblyNonManifold);
    assert_eq!(rim_refusal.backing(), Backing::Disproven);
    assert_eq!(rim_refusal.subject(), Proposition::SolidAdmissible);

    // 3. Unsupported mixed convex/concave degree-2 corner refuses as NotBuilt (P3).
    let l_shape = prism_from_2d(
        &[
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 4.0],
            [4.0, 4.0],
            [4.0, 10.0],
            [0.0, 10.0],
        ],
        6.0,
    );
    let l_tbl = realize_table(&l_shape);
    let concave = l_tbl
        .logical_edges()
        .find(|e| e.convexity == EdgeConvexity::Concave)
        .expect("concave edge");
    let convex = l_tbl
        .logical_edges()
        .find(|e| {
            e.convexity == EdgeConvexity::Convex
                && e.chain.iter().any(|v| concave.chain.contains(v))
        })
        .expect("adjacent convex edge");
    let not_built_node = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(l_shape),
            kind: "fillet".to_string(),
            size: 1.0,
            handles: vec![handle_row(concave.handle), handle_row(convex.handle)],
            placement: None,
            label: None,
            color: None,
        },
    };
    let nb_refusal = realize_tree(&not_built_node).expect_err("mixed miter refuses");
    assert_eq!(nb_refusal.kind(), RefusalKind::AssemblyNonManifold);
    assert_eq!(nb_refusal.backing(), Backing::NotBuilt);
    assert_eq!(nb_refusal.subject(), Proposition::SolidConstructed);

    // Silence unused-import warning when checking `solid_set_facts` presence.
    let _ = solid_set_facts;
}

#[test]
fn l_prism_convex_edges_horn_torus_exact_and_invariant() {
    const SCALE_MICRO: f64 = 1.0e-3; // H-3: dimensionless scale probe
    let base_pts = [
        [0.0, 0.0],
        [9.0, 0.0],
        [9.0, 3.0],
        [3.0, 3.0],
        [3.0, 7.0],
        [0.0, 7.0],
    ];
    for (tag, scale, rigid) in [
        ("micro", SCALE_MICRO, false),
        ("unit", 1.0_f64, false),
        ("macro", 1.0e3_f64, false),
        ("far_rot", 1.0_f64, true),
    ] {
        let scaled_pts: Vec<[f64; 2]> = base_pts
            .iter()
            .map(|p| [p[0] * scale, p[1] * scale])
            .collect();
        let mut node = prism_from_2d(&scaled_pts, 5.0 * scale);
        if rigid {
            node = apply_far_rot(&node);
        }
        let tbl = realize_table(&node);
        let convex_handles: Vec<_> = tbl
            .logical_edges()
            .filter(|e| e.convexity == EdgeConvexity::Convex)
            .map(|e| e.handle)
            .collect();
        assert_eq!(
            convex_handles.len(),
            17,
            "{tag}: L-prism must have 17 convex edges"
        );
        let out = rewrite_blend(
            &tbl,
            &convex_handles,
            BlendKind::Fillet {
                radius: 1.0 * scale,
            },
        )
        .unwrap_or_else(|e| panic!("l-prism convex edges {tag} failed: {e:?}"));
        let exp_v = 177.423_886_618_713_28 * scale.powi(3);
        let exp_a = 198.607_359_769_007_87 * scale.powi(2);
        assert_table_facts(&out, exp_v, exp_a, &format!("l_prism_convex_{tag}"));
    }
}

#[test]
fn shell_curved_openings_and_multi_rim_holes_exact() {
    for (tag, scale, rigid) in [
        ("micro", 1.0e-3_f64, false), // H-3: dimensionless test scale
        ("unit", 1.0_f64, false),
        ("macro", 1.0e3_f64, false),
        ("far_rot", 1.0_f64, true),
    ] {
        // `shell/cylinder-side-open` (`R=5, H=10, open=cylinder, t=-1`).
        let cyl_raw = placed(
            SolidSpec::Cylinder {
                radius: 5.0 * scale,
                height: 10.0 * scale,
                axis: "z".to_string(),
            },
            0.0,
            0.0,
            5.0 * scale,
        );
        let cyl_node = if rigid {
            apply_far_rot(&cyl_raw)
        } else {
            cyl_raw
        };
        let cyl_tbl = realize_table(&cyl_node);
        let cyl_side = cyl_tbl
            .faces()
            .iter()
            .find(|f| matches!(f.carrier, FaceCarrier::Cylinder { .. }))
            .expect("cyl side")
            .id;
        let (cyl_sh, _) = shell_result_table(&cyl_tbl, -1.0 * scale, &[cyl_side])
            .unwrap_or_else(|e| panic!("cylinder side open {tag} failed: {e:?}"));
        assert_eq!(cyl_sh.topology_summary().shells, 2);
        assert_table_facts(
            &cyl_sh,
            50.0 * PI * scale.powi(3),
            120.0 * PI * scale.powi(2),
            &format!("cyl_side_open_{tag}"),
        );
    }

    // `shell/oblate-spheroid-hollowed` + `CertifiedMinimum` refusal check.
    let obl = TreeNode::Part {
        part: PartSpec {
            solid: SolidSpec::Sphere { radius: 1.0 },
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rz: 0.0,
            rotation: None,
            mirror: None,
            scale: Some([5.0, 5.0, 3.0]),
            label: None,
            color: None,
        },
    };
    let obl_tbl = realize_table(&obl);
    let (obl_sh, rep_o) =
        shell_result_table(&obl_tbl, -1.0, &[]).expect("oblate spheroid hollowed");
    assert_eq!(obl_sh.topology_summary().open_edges, 0);
    assert_eq!(obl_sh.topology_summary().shells, 2);
    assert_ne!(*rep_o.grade.worst(), truck_epistemics::P2Grade::Certified);

    let strict = Policy::new(
        0.1,
        0.1,
        0.1,
        truck_epistemics::PerProperty {
            p1: Requirement::Required,
            p2: Requirement::Required,
            p3: Requirement::Required,
            p4: Requirement::Reported,
            p5: Requirement::Required,
        },
        P2GradeRequirement::CertifiedMinimum,
    )
    .expect("policy");
    let refused =
        with_construction_policy(strict, || shell_result_table_stage(&obl_tbl, -1.0, &[]));
    assert!(refused.is_err());
}
