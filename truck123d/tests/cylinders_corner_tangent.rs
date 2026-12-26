//! Regression test for `bc_parallel/wall_tan_top_ext/union/exact`
//! at the origin (`id`), translated (`far`), rotated (`rot`), and under `far_rot`.

use std::f64::consts::PI;

use truck123d::ModeValue;
use truck123d::bd_bridge::{BooleanNode, PartSpec, RotationFrame, SolidSpec, TreeNode};
use truck123d::realize::{realize_tree, solid_set_facts};

const FAR_SHIFT: [f64; 3] = [1234.5678, -2345.6789, 3456.7891];

fn far_rot_matrix() -> [[f64; 3]; 3] {
    let inv = 1.0 / (1.0_f64 + 4.0 + 9.0).sqrt();
    let (kx, ky, kz) = (1.0 * inv, 2.0 * inv, 3.0 * inv);
    let (s, c) = 0.7371_f64.sin_cos();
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

fn apply_rigid(node: &TreeNode, rot: Option<[[f64; 3]; 3]>, shift: [f64; 3]) -> TreeNode {
    match node {
        TreeNode::Part { part } => {
            let mut out = part.clone();
            let pos = match rot {
                Some(m) => mat_vec(&m, [part.x, part.y, part.z]),
                None => [part.x, part.y, part.z],
            };
            out.x = pos[0] + shift[0];
            out.y = pos[1] + shift[1];
            out.z = pos[2] + shift[2];
            if let Some(m) = rot {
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
            }
            TreeNode::Part { part: out }
        }
        TreeNode::Boolean { boolean, placement } => {
            assert!(
                placement.is_none(),
                "apply_rigid expects unplaced Boolean nodes"
            );
            TreeNode::Boolean {
                boolean: BooleanNode {
                    mode: boolean.mode,
                    a: Box::new(apply_rigid(&boolean.a, rot, shift)),
                    b: Box::new(apply_rigid(&boolean.b, rot, shift)),
                    label: boolean.label.clone(),
                    color: boolean.color.clone(),
                },
                placement: None,
            }
        }
        other => panic!("apply_rigid unsupported node: {other:?}"),
    }
}

fn apply_far(node: &TreeNode) -> TreeNode {
    apply_rigid(node, None, FAR_SHIFT)
}

fn apply_rot(node: &TreeNode) -> TreeNode {
    apply_rigid(node, Some(far_rot_matrix()), [0.0; 3])
}

fn apply_far_rot(node: &TreeNode) -> TreeNode {
    apply_rigid(node, Some(far_rot_matrix()), FAR_SHIFT)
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

#[test]
fn box_cylinder_wall_tan_top_ext_union_exact_topology_invariance() {
    let radius = 3.0_f64;
    let height = 16.0_f64;
    let bx = part_at(
        SolidSpec::Box {
            length: 10.0,
            width: 10.0,
            height: 10.0,
        },
        0.0,
        0.0,
        0.0,
    );
    let cyl = part_at(
        SolidSpec::Cylinder {
            radius,
            height,
            axis: "x".to_string(),
        },
        0.0,
        0.0,
        8.0,
    );
    let base_tree = TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Add,
            a: Box::new(bx),
            b: Box::new(cyl),
            label: None,
            color: None,
        },
        placement: None,
    };
    let expected_vol = 1000.0_f64 + PI * radius * radius * height;
    let cases = [
        ("id", base_tree.clone()),
        ("far", apply_far(&base_tree)),
        ("rot", apply_rot(&base_tree)),
        ("far_rot", apply_far_rot(&base_tree)),
    ];
    for (frame, node) in cases {
        let set = realize_tree(&node)
            .unwrap_or_else(|e| panic!("wall_tan_top_ext/union/exact ({frame}) refused: {e:?}"));
        let facts = solid_set_facts(&set);
        assert!(facts.valid, "wall_tan_top_ext ({frame}) invalid");
        assert_eq!(facts.open_edges, 0, "wall_tan_top_ext ({frame}) open edges");
        assert_eq!(
            facts.nonmanifold_edges, 0,
            "wall_tan_top_ext ({frame}) nonmanifold edges"
        );
        assert_eq!(
            facts.irregular_vertex_links, 0,
            "wall_tan_top_ext ({frame}) irregular vertex links"
        );
        let topo = (
            facts.shells,
            facts.components,
            facts.euler_characteristic,
            facts.normalized_euler_characteristic,
            facts.pinch_vertices,
        );
        assert_eq!(
            topo,
            (2, 2, 4, 4, 0),
            "wall_tan_top_ext ({frame}) topology mismatch: {topo:?}"
        );
        let rel = (facts.volume - expected_vol).abs() / expected_vol;
        assert!(
            rel <= 1.0e-8, // H-3: dimensionless relative volume error bound in test
            "wall_tan_top_ext ({frame}) volume={} expected={expected_vol} rel={rel:.3e}",
            facts.volume
        );
    }
}
