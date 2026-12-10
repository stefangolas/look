//! Closed-form exact volume and surface area tests for [`ResultTable::exact_volume_and_area`]
//! exercised through [`solid_set_facts`].
//!
//! Every test verifies that `ResultTable` is present (never falling back to
//! tessellated mesh facts), that `solid_set_facts` matches `ResultTable::exact_volume_and_area()`,
//! and that both volume and surface area agree with analytical closed forms within
//! `10^-8` relative tolerance at the origin and under `far_rot` (far translation
//! plus irrational rotation).

use std::f64::consts::PI;

use truck123d::ModeValue;
use truck123d::bd_bridge::{
    BlendHandleRow, BlendRewriteNode, BooleanNode, LatheEdge, PartSpec, Placement, RotationFrame,
    ShellRewriteNode, SolidSpec, TreeNode,
};
use truck123d::realize::{realize_tree, solid_set_edges, solid_set_facts};

const REL_TOL: f64 = 1.0e-8; // H-3: dimensionless relative tolerance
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

fn far_rot_frame() -> RotationFrame {
    let m = far_rot_matrix();
    RotationFrame {
        x_dir: [m[0][0], m[1][0], m[2][0]],
        y_dir: [m[0][1], m[1][1], m[2][1]],
        z_dir: [m[0][2], m[1][2], m[2][2]],
    }
}

fn far_rot_placement() -> Placement {
    Placement {
        x: FAR_SHIFT[0],
        y: FAR_SHIFT[1],
        z: FAR_SHIFT[2],
        rz: 0.0,
        rotation: Some(far_rot_frame()),
        mirror: None,
        scale: None,
    }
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
            assert!(
                placement.is_none(),
                "apply_far_rot expects unplaced Boolean nodes"
            );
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
        TreeNode::BlendRewrite { blend_rewrite } => {
            assert!(
                blend_rewrite.placement.is_none(),
                "apply_far_rot expects unplaced BlendRewrite nodes"
            );
            let mut out = blend_rewrite.clone();
            out.placement = Some(far_rot_placement());
            TreeNode::BlendRewrite { blend_rewrite: out }
        }
        TreeNode::ShellRewrite { shell_rewrite } => {
            assert!(
                shell_rewrite.placement.is_none(),
                "apply_far_rot expects unplaced ShellRewrite nodes"
            );
            let mut out = shell_rewrite.clone();
            out.placement = Some(far_rot_placement());
            TreeNode::ShellRewrite { shell_rewrite: out }
        }
        other => panic!("apply_far_rot unsupported node: {other:?}"),
    }
}

fn part_at(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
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

fn box_part(length: f64, width: f64, height: f64, x: f64, y: f64, z: f64) -> TreeNode {
    part_at(
        SolidSpec::Box {
            length,
            width,
            height,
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

fn assert_rel(actual: f64, expected: f64, label: &str) {
    let denom = expected.abs().max(1.0e-12); // H-3: non-zero relative denominator floor
    let rel = (actual - expected).abs() / denom;
    assert!(
        rel <= REL_TOL,
        "{label}: actual={actual:.15} expected={expected:.15} rel_err={rel:.3e} > {REL_TOL:.1e}"
    );
}

/// Realizes `tree` at origin and under `far_rot`, requiring an exact
/// `ResultTable` (never tessellated fallback) and verifying volume and surface
/// area against closed-form expectations within `10^-8` relative tolerance.
fn assert_exact_at_origin_and_far_rot(
    tree: &TreeNode,
    expected_vol: f64,
    expected_area: f64,
    label: &str,
) {
    for (frame, node) in [("origin", tree.clone()), ("far_rot", apply_far_rot(tree))] {
        let set = realize_tree(&node)
            .unwrap_or_else(|e| panic!("{label} ({frame}) failed to realize: {e:?}"));
        assert_eq!(set.members().len(), 1, "{label} ({frame}) member count");
        let table = set.members()[0]
            .realized()
            .result_table()
            .unwrap_or_else(|| panic!("{label} ({frame}) missing ResultTable"));
        let (tbl_vol, tbl_area) = table.exact_volume_and_area();
        let facts = solid_set_facts(&set);
        assert!(facts.valid, "{label} ({frame}) facts invalid");
        assert_eq!(
            facts.volume, tbl_vol,
            "{label} ({frame}) solid_set_facts volume must match ResultTable"
        );
        assert_eq!(
            facts.area, tbl_area,
            "{label} ({frame}) solid_set_facts area must match ResultTable"
        );
        assert_rel(
            facts.volume,
            expected_vol,
            &format!("{label} ({frame}) volume"),
        );
        assert_rel(
            facts.area,
            expected_area,
            &format!("{label} ({frame}) area"),
        );
    }
}

#[test]
fn box_exact_volume_and_area() {
    // Box (10 x 6 x 4)
    let bx = box_part(10.0, 6.0, 4.0, 0.0, 0.0, 0.0);
    assert_exact_at_origin_and_far_rot(&bx, 240.0, 248.0, "box");
}

#[test]
fn cylinder_exact_volume_and_area() {
    // Cylinder (r = 3, h = 8) along z, x, y
    let (r, h) = (3.0_f64, 8.0_f64);
    let cyl_vol = PI * r * r * h;
    let cyl_area = 2.0 * PI * r * r + 2.0 * PI * r * h;
    for axis in ["z", "x", "y"] {
        let cyl = part_at(
            SolidSpec::Cylinder {
                radius: r,
                height: h,
                axis: axis.to_string(),
            },
            0.0,
            0.0,
            0.0,
        );
        assert_exact_at_origin_and_far_rot(&cyl, cyl_vol, cyl_area, &format!("cylinder_{axis}"));
    }
}

#[test]
fn cone_frustum_exact_volume_and_area() {
    // Cone frustum (r1 = 4.0, r2 = 1.5, h = 6.0 -> slant = 6.5)
    let (r1, r2, ch) = (4.0_f64, 1.5_f64, 6.0_f64);
    let slant = ch.hypot(r1 - r2);
    let cone_vol = PI * ch / 3.0 * (r1 * r1 + r1 * r2 + r2 * r2);
    let cone_area = PI * r1 * r1 + PI * r2 * r2 + PI * (r1 + r2) * slant;
    let cone = part_at(
        SolidSpec::Cone {
            bottom_radius: r1,
            top_radius: r2,
            height: ch,
        },
        0.0,
        0.0,
        0.0,
    );
    assert_exact_at_origin_and_far_rot(&cone, cone_vol, cone_area, "cone_frustum");
}

#[test]
fn sphere_exact_volume_and_area() {
    // Sphere (r = 3.5)
    let sr = 3.5_f64;
    let sph_vol = (4.0 / 3.0) * PI * sr * sr * sr;
    let sph_area = 4.0 * PI * sr * sr;
    let sphere = part_at(SolidSpec::Sphere { radius: sr }, 0.0, 0.0, 0.0);
    assert_exact_at_origin_and_far_rot(&sphere, sph_vol, sph_area, "sphere");
}

#[test]
fn torus_exact_volume_and_area() {
    // Torus (R = 5.0, r = 1.5)
    let (maj, min) = (5.0_f64, 1.5_f64);
    let tor_vol = 2.0 * PI * PI * maj * min * min;
    let tor_area = 4.0 * PI * PI * maj * min;
    let torus = part_at(
        SolidSpec::Torus {
            major: maj,
            minor: min,
        },
        0.0,
        0.0,
        0.0,
    );
    assert_exact_at_origin_and_far_rot(&torus, tor_vol, tor_area, "torus");
}

#[test]
fn lathe_stepped_exact_volume_and_area() {
    // Full 360-degree stepped annular bushing:
    // outer r=5 on z in [0,2], r=3 on z in [2,6], inner bore r=2 on z in [0,6].
    let stepped = part_at(
        SolidSpec::Lathe {
            profile: vec![
                LatheEdge::Line {
                    a: [2.0, 0.0],
                    b: [5.0, 0.0],
                },
                LatheEdge::Line {
                    a: [5.0, 0.0],
                    b: [5.0, 2.0],
                },
                LatheEdge::Line {
                    a: [5.0, 2.0],
                    b: [3.0, 2.0],
                },
                LatheEdge::Line {
                    a: [3.0, 2.0],
                    b: [3.0, 6.0],
                },
                LatheEdge::Line {
                    a: [3.0, 6.0],
                    b: [2.0, 6.0],
                },
                LatheEdge::Line {
                    a: [2.0, 6.0],
                    b: [2.0, 0.0],
                },
            ],
            arc_deg: 360.0,
            start_deg: 0.0,
        },
        0.0,
        0.0,
        0.0,
    );
    assert_exact_at_origin_and_far_rot(&stepped, 62.0 * PI, 110.0 * PI, "lathe_stepped_360");
}

#[test]
fn lathe_wedge_exact_volume_and_area() {
    // Partial 90-degree annular sector: r in [2, 5], z in [0, 4], arc = 90 deg.
    let wedge = part_at(
        SolidSpec::Lathe {
            profile: vec![
                LatheEdge::Line {
                    a: [2.0, 0.0],
                    b: [5.0, 0.0],
                },
                LatheEdge::Line {
                    a: [5.0, 0.0],
                    b: [5.0, 4.0],
                },
                LatheEdge::Line {
                    a: [5.0, 4.0],
                    b: [2.0, 4.0],
                },
                LatheEdge::Line {
                    a: [2.0, 4.0],
                    b: [2.0, 0.0],
                },
            ],
            arc_deg: 90.0,
            start_deg: 15.0,
        },
        0.0,
        0.0,
        0.0,
    );
    assert_exact_at_origin_and_far_rot(&wedge, 21.0 * PI, 24.5 * PI + 24.0, "lathe_wedge_90");
}

#[test]
fn lathe_diamond_conical_exact_volume_and_area() {
    // Full 360-degree diamond cross-section (pure conical bands, no planar caps):
    // (2,0) -> (4,-1) -> (6,0) -> (4,1) -> (2,0).
    // Cross-section area = 4, centroid radius = 4 -> V = 2*pi*4*4 = 32*pi.
    // Slant of each side = sqrt(5); inner centroid r = 3, outer centroid r = 5:
    // A = 2*pi*(3 + 3 + 5 + 5)*sqrt(5) = 32*sqrt(5)*pi.
    let diamond_pure = part_at(
        SolidSpec::Lathe {
            profile: vec![
                LatheEdge::Line {
                    a: [2.0, 0.0],
                    b: [4.0, -1.0],
                },
                LatheEdge::Line {
                    a: [4.0, -1.0],
                    b: [6.0, 0.0],
                },
                LatheEdge::Line {
                    a: [6.0, 0.0],
                    b: [4.0, 1.0],
                },
                LatheEdge::Line {
                    a: [4.0, 1.0],
                    b: [2.0, 0.0],
                },
            ],
            arc_deg: 360.0,
            start_deg: 0.0,
        },
        0.0,
        0.0,
        0.0,
    );
    let diamond_vol = 32.0 * PI;
    let diamond_area = 32.0 * 5.0_f64.sqrt() * PI;
    assert_exact_at_origin_and_far_rot(
        &diamond_pure,
        diamond_vol,
        diamond_area,
        "lathe_diamond_360",
    );
}

#[test]
fn rounded_box_fillet_exact_volume_and_area() {
    let base = box_part(10.0, 8.0, 6.0, 0.0, 0.0, 0.0);
    let base_set = realize_tree(&base).expect("base box realizes");
    let handles: Vec<BlendHandleRow> = solid_set_edges(&base_set)
        .into_iter()
        .map(|e| e.handle)
        .collect();
    assert_eq!(handles.len(), 12);

    let r = 1.0_f64;
    let rounded = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(base),
            kind: "fillet".to_string(),
            size: r,
            handles,
            placement: None,
            label: None,
            color: None,
        },
    };
    let (ap, bp, cp) = (10.0 - 2.0 * r, 8.0 - 2.0 * r, 6.0 - 2.0 * r);
    let flat_faces_area = 2.0 * (ap * bp + bp * cp + cp * ap);
    let cyl_strips_area = 2.0 * PI * r * (ap + bp + cp);
    let sphere_corners_area = 4.0 * PI * r * r;
    let expected_vol = ap * bp * cp
        + r * flat_faces_area
        + PI * r * r * (ap + bp + cp)
        + (4.0 / 3.0) * PI * r * r * r;
    let expected_area = flat_faces_area + cyl_strips_area + sphere_corners_area;

    assert_exact_at_origin_and_far_rot(&rounded, expected_vol, expected_area, "rounded_box_all12");
}

#[test]
fn shelled_box_exact_volume_and_area() {
    let base = box_part(10.0, 8.0, 6.0, 0.0, 0.0, 0.0);
    let base_set = realize_tree(&base).expect("base box realizes");
    let tbl = base_set.members()[0]
        .realized()
        .result_table()
        .expect("base ResultTable");
    let top_face = tbl
        .faces()
        .iter()
        .find(|f| f.centroid[2] > 2.9)
        .expect("top +Z face");

    // Open-top inward shell (t = -1.0): outer 10x8x6, inner cavity 8x6x5 open at +Z.
    let open_shell = TreeNode::ShellRewrite {
        shell_rewrite: ShellRewriteNode {
            base: Box::new(base.clone()),
            thickness: -1.0,
            opening_faces: vec![top_face.id.0],
            mode: Some("auto".to_string()),
            placement: None,
            label: None,
            color: None,
        },
    };
    assert_exact_at_origin_and_far_rot(&open_shell, 240.0, 516.0, "shelled_box_open_top");

    // Closed global miter shell (t = -1.0): outer 10x8x6, inner cavity 8x6x4.
    let closed_shell = TreeNode::ShellRewrite {
        shell_rewrite: ShellRewriteNode {
            base: Box::new(base),
            thickness: -1.0,
            opening_faces: vec![],
            mode: Some("global_miter".to_string()),
            placement: None,
            label: None,
            color: None,
        },
    };
    assert_exact_at_origin_and_far_rot(&closed_shell, 288.0, 584.0, "shelled_box_closed");
}

#[test]
fn analytic_booleans_exact_volume_and_area() {
    // Overlapping boxes: A = [-3, 3]^3 (V=216, A=216),
    // B = [0, 6] x [-1, 5] x [-2, 4] (V=216, A=216),
    // A & B = [0, 3] x [-1, 3] x [-2, 3] (3 x 4 x 5: V=60, A=94).
    let a = box_part(6.0, 6.0, 6.0, 0.0, 0.0, 0.0);
    let b = box_part(6.0, 6.0, 6.0, 3.0, 2.0, 1.0);

    let union = bool_op(ModeValue::Add, a.clone(), b.clone());
    assert_exact_at_origin_and_far_rot(&union, 372.0, 338.0, "boolean_box_union");

    let cut = bool_op(ModeValue::Subtract, a.clone(), b.clone());
    assert_exact_at_origin_and_far_rot(&cut, 156.0, 216.0, "boolean_box_cut");

    let intersect = bool_op(ModeValue::Intersect, a, b);
    assert_exact_at_origin_and_far_rot(&intersect, 60.0, 94.0, "boolean_box_intersect");
}

#[test]
fn box_minus_cylinder_hole_exact_volume_and_area() {
    // Through-hole cylinder (r = 2.0, h = 10.0) subtracted from Box(10, 10, 6):
    // V = 600 - pi*4*6 = 600 - 24*pi
    // A = 2*(100 - pi*4) + 4*(10*6) + 2*pi*2*6 = 440 + 16*pi
    let r = 2.0_f64;
    let bx = box_part(10.0, 10.0, 6.0, 0.0, 0.0, 0.0);
    let hole = part_at(
        SolidSpec::Cylinder {
            radius: r,
            height: 10.0,
            axis: "z".to_string(),
        },
        0.0,
        0.0,
        0.0,
    );
    let drilled = bool_op(ModeValue::Subtract, bx, hole);
    let expected_vol = 600.0 - 24.0 * PI;
    let expected_area = 440.0 + 16.0 * PI;
    assert_exact_at_origin_and_far_rot(
        &drilled,
        expected_vol,
        expected_area,
        "box_minus_cylinder_hole",
    );
}
