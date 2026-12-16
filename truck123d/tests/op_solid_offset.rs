//! Integration tests for Packet W5-3B (`#7127`): `solid_grow_shrink_result_table`.
//!
//! Covers:
//! - Miter (`SolidOffsetJoin::Intersection`) and round (`SolidOffsetJoin::Arc`)
//!   grow and shrink offsets on boxes, cylinders, spheres, tori, and non-convex
//!   polyhedra.
//! - Blind-bored-block grow across `d < bore_r`, `d == bore_r`, and `d > bore_r`
//!   (including `BREP_BENCH_PARAMS` seed=2 dimensions), verifying bore narrowing
//!   and clean bore elimination (`vanished_bores = 1`) against closed-form
//!   volume and surface area within `REL_TOL`.
//! - Inward shrink (`d < 0`) interior offset, bottom/side wall piercing via
//!   R2-R6 boolean arrangement, and atomic `ShellRefusal` on solid extinction.
//! - Rigid-transform invariance (`id` vs `far_rot`) and `shell_box` boundary
//!   reproducers.

use std::f64::consts::PI;

use truck_epistemics::{
    P2GradeRequirement, PerProperty, Policy, Requirement, with_construction_policy,
};
use truck_shapeops::boolean::result_table::ResultTable;
use truck_shapeops::boolean::shell_rewrite::{
    ShellRefusal, SolidOffsetJoin, shell_result_table, shell_result_table_with_join,
    solid_grow_shrink_result_table, solid_grow_shrink_result_table_stage,
};
use truck123d::ModeValue;
use truck123d::bd_bridge::{
    BlendHandleRow, BlendRewriteNode, BooleanNode, LatheEdge, PartSpec, ProfileEdge, RotationFrame,
    SolidSpec, TreeNode,
};
use truck123d::realize::realize_tree;

const REL_TOL: f64 = 1.0e-10; // H-3: test relative accuracy tolerance
const TIGHT_TEST_TOL: f64 = 1.0e-8; // H-3: test boolean/shelling tolerance
const CENTROID_MATCH_TOL: f64 = 1.0e-6; // H-3: test centroid probe tolerance
const THIN_PROBE_STEP: f64 = 1.0e-9; // H-3: thin-shell reproducer parameter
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
        other => panic!("unexpected TreeNode variant in test: {other:?}"),
    }
}

fn part_node(solid: SolidSpec, x: f64, y: f64, z: f64) -> TreeNode {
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

fn realize_table(node: &TreeNode) -> ResultTable {
    let set = realize_tree(node).expect("realize_tree");
    assert_eq!(set.members().len(), 1);
    set.members()[0]
        .realized()
        .result_table()
        .expect("ResultTable")
        .clone()
}

fn make_blind_bored_block_node(
    length: f64,
    width: f64,
    height: f64,
    bore_r: f64,
    bore_depth: f64,
) -> TreeNode {
    let block = part_node(
        SolidSpec::Box {
            length,
            width,
            height,
        },
        0.5 * length,
        0.5 * width,
        0.5 * height,
    );
    let bore_h = bore_depth + 2.0;
    let bore = part_node(
        SolidSpec::Cylinder {
            radius: bore_r,
            height: bore_h,
            axis: "z".to_string(),
        },
        0.5 * length,
        0.5 * width,
        height - bore_depth + 0.5 * bore_h,
    );
    TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(block),
            b: Box::new(bore),
            label: None,
            color: None,
        },
        placement: None,
    }
}

fn assert_manifold_and_exact(
    table: &ResultTable,
    expected_vol: f64,
    expected_area: f64,
    label: &str,
) {
    let summary = table.topology_summary();
    assert_eq!(summary.open_edges, 0, "{label}: open_edges");
    assert_eq!(summary.nonmanifold_edges, 0, "{label}: nonmanifold_edges");
    assert_eq!(
        summary.irregular_vertex_links, 0,
        "{label}: irregular_vertex_links"
    );
    assert!(
        table.to_leaf_solid().is_some(),
        "{label}: must convert cleanly to LeafSolid"
    );
    let (vol, area) = table.exact_volume_and_area();
    let rel_v = (vol - expected_vol).abs() / expected_vol.max(1.0);
    let rel_a = (area - expected_area).abs() / expected_area.max(1.0);
    assert!(
        rel_v <= REL_TOL,
        "{label}: volume mismatch got={vol} expected={expected_vol} rel={rel_v:.3e}"
    );
    assert!(
        rel_a <= REL_TOL,
        "{label}: area mismatch got={area} expected={expected_area} rel={rel_a:.3e}"
    );
}

fn rounded_box_volume_and_area(lx: f64, ly: f64, lz: f64, r: f64) -> (f64, f64) {
    let vol = lx * ly * lz
        + 2.0 * r * (lx * ly + ly * lz + lz * lx)
        + PI * r * r * (lx + ly + lz)
        + (4.0 / 3.0) * PI * r * r * r;
    let area =
        2.0 * (lx * ly + ly * lz + lz * lx) + 2.0 * PI * r * (lx + ly + lz) + 4.0 * PI * r * r;
    (vol, area)
}

#[test]
fn box_miter_grow_and_shrink_and_far_rot_invariance() {
    let box_node = part_node(
        SolidSpec::Box {
            length: 20.0,
            width: 16.0,
            height: 10.0,
        },
        10.0,
        8.0,
        5.0,
    );
    for (node, tag) in [(&box_node, "id"), (&apply_far_rot(&box_node), "far_rot")] {
        let tbl = realize_table(node);

        let (grown, rep_g) =
            solid_grow_shrink_result_table(&tbl, 1.5, SolidOffsetJoin::Intersection)
                .expect("box miter grow");
        assert_eq!(rep_g.vanished_bores, 0);
        assert_eq!(grown.logical_faces().len(), 6);
        let (vg, ag) = (
            23.0 * 19.0 * 13.0,
            2.0 * (23.0 * 19.0 + 19.0 * 13.0 + 13.0 * 23.0),
        );
        assert_manifold_and_exact(&grown, vg, ag, &format!("box_miter_grow_{tag}"));

        let (shrunk, rep_s) =
            solid_grow_shrink_result_table(&tbl, -1.5, SolidOffsetJoin::Intersection)
                .expect("box miter shrink");
        assert_eq!(rep_s.vanished_bores, 0);
        assert_eq!(shrunk.logical_faces().len(), 6);
        let (vs, as_) = (
            17.0 * 13.0 * 7.0,
            2.0 * (17.0 * 13.0 + 13.0 * 7.0 + 7.0 * 17.0),
        );
        assert_manifold_and_exact(&shrunk, vs, as_, &format!("box_miter_shrink_{tag}"));

        // Over-shrink past half-height (`2 * 5.0 == 10.0` and `2 * 6.0 > 10.0`) refuses atomically.
        assert!(matches!(
            solid_grow_shrink_result_table(&tbl, -5.0, SolidOffsetJoin::Intersection),
            Err(ShellRefusal::TopologyChange { .. } | ShellRefusal::NonLocalCollision { .. })
        ));
        assert!(matches!(
            solid_grow_shrink_result_table(&tbl, -6.0, SolidOffsetJoin::Intersection),
            Err(ShellRefusal::TopologyChange { .. } | ShellRefusal::NonLocalCollision { .. })
        ));
    }
}

#[test]
fn box_arc_grow_matches_exact_steiner_volume_area_and_far_rot() {
    let box_node = part_node(
        SolidSpec::Box {
            length: 20.0,
            width: 16.0,
            height: 10.0,
        },
        10.0,
        8.0,
        5.0,
    );
    let (v_exp, a_exp) = rounded_box_volume_and_area(20.0, 16.0, 10.0, 1.5);
    for (node, tag) in [(&box_node, "id"), (&apply_far_rot(&box_node), "far_rot")] {
        let tbl = realize_table(node);
        let (rounded, rep) =
            solid_grow_shrink_result_table(&tbl, 1.5, SolidOffsetJoin::Arc).expect("box arc grow");
        assert!(!rep.used_boolean_arrangement);
        assert_eq!(rounded.faces().len(), 26);
        assert_manifold_and_exact(&rounded, v_exp, a_exp, &format!("box_arc_grow_{tag}"));
    }
}

#[test]
fn primitives_cylinder_sphere_torus_grow_shrink_and_focal_refusal() {
    // 1. Cylinder R=5, H=12
    let cyl_tbl = realize_table(&part_node(
        SolidSpec::Cylinder {
            radius: 5.0,
            height: 12.0,
            axis: "z".to_string(),
        },
        0.0,
        0.0,
        0.0,
    ));
    let (cyl_miter, _) =
        solid_grow_shrink_result_table(&cyl_tbl, 1.5, SolidOffsetJoin::Intersection)
            .expect("cyl miter grow");
    assert_manifold_and_exact(
        &cyl_miter,
        PI * 6.5 * 6.5 * 15.0,
        2.0 * PI * 6.5 * 6.5 + 2.0 * PI * 6.5 * 15.0,
        "cyl_miter_grow",
    );

    let (cyl_shrink, _) =
        solid_grow_shrink_result_table(&cyl_tbl, -1.5, SolidOffsetJoin::Intersection)
            .expect("cyl shrink");
    assert_manifold_and_exact(
        &cyl_shrink,
        PI * 3.5 * 3.5 * 9.0,
        2.0 * PI * 3.5 * 3.5 + 2.0 * PI * 3.5 * 9.0,
        "cyl_shrink",
    );

    let (cyl_arc, _) =
        solid_grow_shrink_result_table(&cyl_tbl, 1.5, SolidOffsetJoin::Arc).expect("cyl arc grow");
    let (r, h, d) = (5.0_f64, 12.0_f64, 1.5_f64);
    let v_cyl_arc = PI * r * r * h
        + (2.0 * PI * r * h + 2.0 * PI * r * r) * d
        + (PI * h + PI * PI * r) * d * d
        + (4.0 / 3.0) * PI * d * d * d;
    let a_cyl_arc = 2.0 * PI * r * r + 2.0 * PI * (r + d) * h + 2.0 * PI * d * (PI * r + 2.0 * d);
    assert_manifold_and_exact(&cyl_arc, v_cyl_arc, a_cyl_arc, "cyl_arc_grow");

    assert!(matches!(
        solid_grow_shrink_result_table(&cyl_tbl, -5.5, SolidOffsetJoin::Intersection),
        Err(ShellRefusal::FocalCollapse { .. })
    ));

    // 2. Sphere R=5
    let sph_tbl = realize_table(&part_node(SolidSpec::Sphere { radius: 5.0 }, 0.0, 0.0, 0.0));
    let (sph_grow, _) =
        solid_grow_shrink_result_table(&sph_tbl, 1.5, SolidOffsetJoin::Arc).expect("sphere grow");
    assert_manifold_and_exact(
        &sph_grow,
        (4.0 / 3.0) * PI * 6.5_f64.powi(3),
        4.0 * PI * 6.5 * 6.5,
        "sphere_grow",
    );
    assert!(matches!(
        solid_grow_shrink_result_table(&sph_tbl, -5.5, SolidOffsetJoin::Intersection),
        Err(ShellRefusal::FocalCollapse { .. })
    ));

    // 3. Torus R=10, r=3
    let tor_tbl = realize_table(&part_node(
        SolidSpec::Torus {
            major: 10.0,
            minor: 3.0,
        },
        0.0,
        0.0,
        0.0,
    ));
    let (tor_grow, _) =
        solid_grow_shrink_result_table(&tor_tbl, 1.0, SolidOffsetJoin::Intersection)
            .expect("torus grow");
    assert_manifold_and_exact(
        &tor_grow,
        2.0 * PI * PI * 10.0 * 4.0 * 4.0,
        4.0 * PI * PI * 10.0 * 4.0,
        "torus_grow",
    );
    assert!(matches!(
        solid_grow_shrink_result_table(&tor_tbl, -3.0, SolidOffsetJoin::Intersection),
        Err(ShellRefusal::FocalCollapse { .. })
    ));
    assert!(matches!(
        solid_grow_shrink_result_table(&tor_tbl, 7.5, SolidOffsetJoin::Intersection),
        Err(ShellRefusal::FocalCollapse { .. })
    ));
}

#[test]
fn blind_bored_block_miter_grow_across_bore_collapse_and_seed2_and_far_rot() {
    // Default BRepBench `offset/blind-bored-block-grown` dimensions:
    // L=24, W=18, H=12, bore_r=4, bore_depth=6.
    let node = make_blind_bored_block_node(24.0, 18.0, 12.0, 4.0, 6.0);
    let node_far = apply_far_rot(&node);
    for (n, tag) in [(&node, "id"), (&node_far, "far_rot")] {
        let tbl = realize_table(n);

        // d = 1.5 (< bore_r = 4.0): bore shrinks to r' = 2.5, depth = 6.0.
        let (out1, rep1) = solid_grow_shrink_result_table(&tbl, 1.5, SolidOffsetJoin::Intersection)
            .expect("bore grow d=1.5");
        assert_eq!(rep1.vanished_bores, 0);
        assert_eq!(out1.logical_faces().len(), 8);
        let v1 = 27.0 * 21.0 * 15.0 - PI * 2.5 * 2.5 * 6.0;
        let a1 = 2.0 * (27.0 * 21.0 + 21.0 * 15.0 + 15.0 * 27.0) + 2.0 * PI * 2.5 * 6.0;
        assert_manifold_and_exact(&out1, v1, a1, &format!("bore_grow_1.5_{tag}"));

        // d = 3.5 (< bore_r = 4.0): bore shrinks to r' = 0.5, depth = 6.0.
        let (out2, rep2) = solid_grow_shrink_result_table(&tbl, 3.5, SolidOffsetJoin::Intersection)
            .expect("bore grow d=3.5");
        assert_eq!(rep2.vanished_bores, 0);
        assert_eq!(out2.logical_faces().len(), 8);
        let v2 = 31.0 * 25.0 * 19.0 - PI * 0.5 * 0.5 * 6.0;
        let a2 = 2.0 * (31.0 * 25.0 + 25.0 * 19.0 + 19.0 * 31.0) + 2.0 * PI * 0.5 * 6.0;
        assert_manifold_and_exact(&out2, v2, a2, &format!("bore_grow_3.5_{tag}"));

        // d == bore_r (4.0): bore vanishes cleanly (6 faces)!
        let (out3, rep3) = solid_grow_shrink_result_table(&tbl, 4.0, SolidOffsetJoin::Intersection)
            .expect("bore grow d==bore_r");
        assert_eq!(rep3.vanished_bores, 1);
        assert_eq!(out3.logical_faces().len(), 6);
        let v3 = 32.0 * 26.0 * 20.0;
        let a3 = 2.0 * (32.0 * 26.0 + 26.0 * 20.0 + 20.0 * 32.0);
        assert_manifold_and_exact(&out3, v3, a3, &format!("bore_grow_4.0_{tag}"));

        // d > bore_r (5.0): bore vanishes cleanly (6 faces)!
        let (out4, rep4) = solid_grow_shrink_result_table(&tbl, 5.0, SolidOffsetJoin::Intersection)
            .expect("bore grow d>bore_r");
        assert_eq!(rep4.vanished_bores, 1);
        assert_eq!(out4.logical_faces().len(), 6);
        let v4 = 34.0 * 28.0 * 22.0;
        let a4 = 2.0 * (34.0 * 28.0 + 28.0 * 22.0 + 22.0 * 34.0);
        assert_manifold_and_exact(&out4, v4, a4, &format!("bore_grow_5.0_{tag}"));
    }

    // Parameterized `BREP_BENCH_SEED=2` draw:
    // L=45.4286, W=27.3192, H=10.4975, bore_r=1.2325, bore_depth=3.5409, offset=1.8967 (> bore_r).
    let (l, w, h, br, bd, d) = (45.4286, 27.3192, 10.4975, 1.2325, 3.5409, 1.8967);
    let seed2_tbl = realize_table(&make_blind_bored_block_node(l, w, h, br, bd));
    let (seed2_out, seed2_rep) =
        solid_grow_shrink_result_table(&seed2_tbl, d, SolidOffsetJoin::Intersection)
            .expect("seed2 bore vanish");
    assert_eq!(seed2_rep.vanished_bores, 1);
    assert_eq!(seed2_out.logical_faces().len(), 6);
    let (lg, wg, hg) = (l + 2.0 * d, w + 2.0 * d, h + 2.0 * d);
    assert_manifold_and_exact(
        &seed2_out,
        lg * wg * hg,
        2.0 * (lg * wg + wg * hg + hg * lg),
        "seed2_bore_vanish",
    );
}

#[test]
fn blind_bored_block_arc_grow_exact_volume_area_and_collapse() {
    let (l, w, h, br, bd) = (24.0, 18.0, 12.0, 4.0, 6.0);
    let tbl = realize_table(&make_blind_bored_block_node(l, w, h, br, bd));

    // d = 1.5 (< bore_r = 4.0): rounded outer block minus quarter-torus bore funnel + shrunk cylinder.
    let d = 1.5;
    let (out, rep) =
        solid_grow_shrink_result_table(&tbl, d, SolidOffsetJoin::Arc).expect("bore arc grow 1.5");
    assert_eq!(rep.vanished_bores, 0);
    let (v_outer, a_outer) = rounded_box_volume_and_area(l, w, h, d);
    let r_in = br - d;
    let v_cav_cyl = PI * r_in * r_in * (bd - d);
    let v_cav_torus = PI * (br * br * d - 0.5 * PI * br * d * d + (2.0 / 3.0) * d * d * d);
    let v_exp = v_outer - v_cav_cyl - v_cav_torus;
    // Top outer area has a hole of radius `br`, floor has disk `r_in`, cylinder has `2*pi*r_in*(bd-d)`,
    // quarter-torus has Pappus area `2*pi*(br - 2*d/pi)*(pi*d/2) = pi^2*br*d - 2*pi*d^2`.
    let a_torus = PI * PI * br * d - 2.0 * PI * d * d;
    let a_exp = a_outer - PI * br * br + PI * r_in * r_in + 2.0 * PI * r_in * (bd - d) + a_torus;
    assert_manifold_and_exact(&out, v_exp, a_exp, "bore_arc_grow_1.5");

    // d = 4.5 (>= bore_r = 4.0):
    // - Arc join preserves the toroidal lip dimple where the quarter-torus
    //   cross-section reaches the axis (`vanished_bores == 0`).
    // - Intersection join intersects the top plane cleanly past bore closure
    //   and drops the bore (`vanished_bores == 1`).
    let d_van = 4.5;
    let (out_van, rep_van) = solid_grow_shrink_result_table(&tbl, d_van, SolidOffsetJoin::Arc)
        .expect("bore arc grow dimple");
    assert_eq!(rep_van.vanished_bores, 0);
    let (v_van, a_van) = rounded_box_volume_and_area(l, w, h, d_van);
    let q = (d_van * d_van - br * br).sqrt();
    let phi = (br / d_van).asin();
    let v_dimple = v_van
        - 2.0
            * PI
            * (0.5 * d_van * br * br - 0.5 * br * (br * q + d_van * d_van * phi)
                + (d_van.powi(3) - q.powi(3)) / 3.0);
    let a_dimple = a_van - PI * br * br + 2.0 * PI * d_van * (br * phi - d_van * (1.0 - phi.cos()));
    assert_manifold_and_exact(&out_van, v_dimple, a_dimple, "bore_arc_grow_dimple");

    let (out_int, rep_int) =
        solid_grow_shrink_result_table(&tbl, d_van, SolidOffsetJoin::Intersection)
            .expect("bore intersection grow vanish");
    assert_eq!(rep_int.vanished_bores, 1);
    assert_eq!(out_int.faces().len(), 6);
    let (li, wi, hi) = (l + 2.0 * d_van, w + 2.0 * d_van, h + 2.0 * d_van);
    assert_manifold_and_exact(
        &out_int,
        li * wi * hi,
        2.0 * (li * wi + wi * hi + hi * li),
        "bore_intersection_grow_vanish",
    );
}

#[test]
fn blind_bored_block_shrink_interior_piercing_and_extinction() {
    let (l, w, h, br, bd) = (24.0, 18.0, 12.0, 4.0, 6.0);
    let tbl = realize_table(&make_blind_bored_block_node(l, w, h, br, bd));

    // 1. Strictly interior shrink (d = -1.0, Intersection):
    //    outer = 22 x 16 x 10, bore R' = 5.0, depth = 6.0.
    let (sh_in, rep_in) = solid_grow_shrink_result_table(&tbl, -1.0, SolidOffsetJoin::Intersection)
        .expect("bore interior shrink");
    assert!(!rep_in.used_boolean_arrangement);
    let v_in = 22.0 * 16.0 * 10.0 - PI * 5.0 * 5.0 * 6.0;
    let a_in = 2.0 * (22.0 * 16.0 + 16.0 * 10.0 + 10.0 * 22.0) + 2.0 * PI * 5.0 * 6.0;
    assert_manifold_and_exact(&sh_in, v_in, a_in, "bore_interior_shrink");

    // 2. Strictly interior shrink (d = -1.0, Arc): concave quarter-torus bore floor fillet.
    let (sh_arc, rep_arc) =
        solid_grow_shrink_result_table(&tbl, -1.0, SolidOffsetJoin::Arc).expect("bore arc shrink");
    assert!(!rep_arc.used_boolean_arrangement);
    let (t_a, r_a) = (1.0_f64, 5.0_f64);
    // Cavity = upper cylinder R'=5 over depth-0 (5.0) + lower fillet cylinder R=4..5 over [z_floor-1, z_floor].
    // Volume of fillet ring removed relative to sharp R'=5 corner:
    // sharp R'=5 cylinder over z_floor-1..z_floor has pi*5^2*1; actual bottom cavity has
    // Pappus revolution of corner complement around R=4:
    // Actually `V_cav = pi*r_a^2*(bd - t_a) + pi*(br^2*t_a + 0.5*pi*br*t_a^2 + 2/3*t_a^3)`.
    let v_arc_cav = PI * r_a * r_a * (bd - t_a)
        + PI * (br * br * t_a + 0.5 * PI * br * t_a * t_a + (2.0 / 3.0) * t_a * t_a * t_a);
    let a_arc_torus = PI * PI * br * t_a + 2.0 * PI * t_a * t_a;
    let v_arc_exp = 22.0 * 16.0 * 10.0 - v_arc_cav;
    let a_arc_exp = 2.0 * (22.0 * 16.0 + 16.0 * 10.0 + 10.0 * 22.0) - PI * r_a * r_a
        + PI * br * br
        + 2.0 * PI * r_a * (bd - t_a)
        + a_arc_torus;
    assert_manifold_and_exact(&sh_arc, v_arc_exp, a_arc_exp, "bore_arc_shrink");

    // 3. Bottom wall piercing (d = -3.5): z_floor - 3.5 = 2.5 < z_bot + 3.5 = 3.5 -> through-hole!
    let (sh_pierce, rep_pierce) =
        solid_grow_shrink_result_table(&tbl, -3.5, SolidOffsetJoin::Intersection)
            .expect("bore bottom piercing");
    assert!(rep_pierce.used_boolean_arrangement);
    let (lp, wp, hp, rp) = (24.0 - 7.0, 18.0 - 7.0, 12.0 - 7.0, 4.0 + 3.5);
    // Check: R' = 7.5 > wp/2 = 5.5, so this actually pierces BOTH bottom AND side walls!
    let _ = (lp, wp, hp, rp);
    let sum_p = sh_pierce.topology_summary();
    assert_eq!(sum_p.open_edges, 0);
    assert_eq!(sum_p.nonmanifold_edges, 0);
    assert!(sh_pierce.exact_volume_and_area().0 > 0.0);

    // Pure bottom piercing without side-wall piercing (L=24, W=24, H=12, R=3, D=8, d=-2.5):
    // outer = 19 x 19 x 7, R' = 5.5 < 9.5, z_floor' = 4 - 2.5 = 1.5 < z_bot' = 2.5 -> pure through-hole!
    let tbl_bot = realize_table(&make_blind_bored_block_node(24.0, 24.0, 12.0, 3.0, 8.0));
    let (bot_pierce, rep_bp) =
        solid_grow_shrink_result_table(&tbl_bot, -2.5, SolidOffsetJoin::Intersection)
            .expect("pure bottom piercing");
    assert!(rep_bp.used_boolean_arrangement);
    assert!(
        !rep_bp.grade.is_certified(),
        "R2-R6 curved boolean arrangement must preserve non-certified grade honesty"
    );
    let (lb, wb, hb, rb) = (19.0, 19.0, 7.0, 5.5);
    let v_bp = lb * wb * hb - PI * rb * rb * hb;
    let a_bp = 2.0 * (lb * wb + wb * hb + hb * lb) - 2.0 * PI * rb * rb + 2.0 * PI * rb * hb;
    assert_manifold_and_exact(&bot_pierce, v_bp, a_bp, "pure_bottom_pierce");

    // 4. Full solid extinction: atomic ShellRefusal::TopologyChange.
    assert!(matches!(
        solid_grow_shrink_result_table(&tbl, -9.0, SolidOffsetJoin::Intersection),
        Err(ShellRefusal::TopologyChange { .. } | ShellRefusal::NonLocalCollision { .. })
    ));
    // Bore swallows entire shrunk block (L=24, W=18, H=12, R=4, D=11, d=-5.8):
    // shrunk outer = 12.4 x 6.4 x 0.4, R'=9.8 > half-diag(6.2, 3.2)=6.98 -> extinguished!
    let deep_tbl = realize_table(&make_blind_bored_block_node(24.0, 18.0, 12.0, 4.0, 11.0));
    assert!(matches!(
        solid_grow_shrink_result_table(&deep_tbl, -5.8, SolidOffsetJoin::Intersection),
        Err(ShellRefusal::TopologyChange { .. } | ShellRefusal::NonLocalCollision { .. })
    ));
}

#[test]
fn nonconvex_u_channel_grow_closes_slot_and_shrink_refuses_extinction() {
    // U-channel: 20 x 16 x 10 box minus centered slot (4 x 16 x 4) at top z in [6, 10], x in [8, 12].
    let outer = part_node(
        SolidSpec::Box {
            length: 20.0,
            width: 16.0,
            height: 10.0,
        },
        10.0,
        8.0,
        5.0,
    );
    let slot = part_node(
        SolidSpec::Box {
            length: 4.0,
            width: 20.0,
            height: 6.0,
        },
        10.0,
        8.0,
        9.0,
    );
    let channel = TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(outer),
            b: Box::new(slot),
            label: None,
            color: None,
        },
        placement: None,
    };
    let tbl = realize_table(&channel);

    // Grow by d = 2.5 (> half slot width 2.0): slot closes completely -> 25 x 21 x 15 solid block!
    let (closed, rep) = solid_grow_shrink_result_table(&tbl, 2.5, SolidOffsetJoin::Intersection)
        .expect("u-channel grow closes slot");
    assert!(rep.used_boolean_arrangement);
    assert_manifold_and_exact(
        &closed,
        25.0 * 21.0 * 15.0,
        2.0 * (25.0 * 21.0 + 21.0 * 15.0 + 15.0 * 25.0),
        "u_channel_slot_closed",
    );

    // Over-shrink past floor thickness (floor thickness = 6.0, d = -3.5 -> 2*3.5 = 7.0 > 6.0,
    // leaving two disconnected 4.5 x 9 x 3 pillars!).
    let (split, rep_s) = solid_grow_shrink_result_table(&tbl, -3.5, SolidOffsetJoin::Intersection)
        .expect("u-channel floor pierce splits into two pillars");
    assert!(rep_s.used_boolean_arrangement);
    let summary = split.topology_summary();
    assert_eq!(summary.shells, 2);
    assert_eq!(summary.open_edges, 0);
    assert_eq!(summary.nonmanifold_edges, 0);
    // Each pillar: x in [3.5, 4.5] (1.0) x y in [3.5, 12.5] (9.0) x z in [3.5, 6.5] (3.0) -> V = 2 * 27 = 54.
    assert!((split.exact_volume_and_area().0 - 54.0).abs() <= TIGHT_TEST_TOL);

    // Full extinction at d = -6.0 (2*6 > 10 height).
    assert!(matches!(
        solid_grow_shrink_result_table(&tbl, -6.0, SolidOffsetJoin::Intersection),
        Err(ShellRefusal::TopologyChange { .. } | ShellRefusal::NonLocalCollision { .. })
    ));
}

#[test]
fn shell_box_degenerate_limits_reproducer() {
    // Reproduces the `features.py::shell_box` boundary behavior on a 20x16x10 box
    // with open +Z top face:
    let tbl = realize_table(&part_node(
        SolidSpec::Box {
            length: 20.0,
            width: 16.0,
            height: 10.0,
        },
        10.0,
        8.0,
        5.0,
    ));
    let top_id = tbl
        .faces()
        .iter()
        .find(|f| (f.centroid[2] - 10.0).abs() < CENTROID_MATCH_TOL)
        .expect("top face")
        .id;

    // Thin wall t = THIN_PROBE_STEP passes `shell_result_table` at exact volume,
    // while exact collapse (t = 8.0) and sub-band collapse (t = 8.0 - THIN_PROBE_STEP)
    // refuse atomically with TopologyChange.
    let (thin, _) = shell_result_table(&tbl, -THIN_PROBE_STEP, &[top_id]).expect("thin shell");
    let expected_v = 20.0 * 16.0 * 10.0
        - (20.0 - 2.0 * THIN_PROBE_STEP)
            * (16.0 - 2.0 * THIN_PROBE_STEP)
            * (10.0 - THIN_PROBE_STEP);
    let (vol, _) = thin.exact_volume_and_area();
    assert!(
        (vol - expected_v).abs() / expected_v <= TIGHT_TEST_TOL,
        "thin shell volume mismatch: got={vol}, expected={expected_v}"
    );

    // Open-top box walls meeting at t >= 8.0 collapse the inner cavity and
    // fill the solid exactly (`opening_count == 0`, exact outer box volume & area),
    // while sub-collapse thickness remains an open shell and closed-shell offset
    // past half-thickness still refuses with TopologyChange.
    let sub_t = 8.0 - 1.0e-6; // H-3: intentional sub-collapse probe step in model coordinates
    let (near_collapse, near_rep) =
        shell_result_table(&tbl, -sub_t, &[top_id]).expect("sub-collapse shell stays open");
    assert_eq!(near_rep.opening_count, 1);
    let expected_near_v =
        20.0 * 16.0 * 10.0 - (20.0 - 2.0 * sub_t) * (16.0 - 2.0 * sub_t) * (10.0 - sub_t);
    let (near_v, _) = near_collapse.exact_volume_and_area();
    assert!(
        (near_v - expected_near_v).abs() / expected_near_v <= TIGHT_TEST_TOL,
        "near-collapse shell volume mismatch: got={near_v}, expected={expected_near_v}"
    );

    let (fill_exact, fill_rep_exact) =
        shell_result_table(&tbl, -8.0, &[top_id]).expect("exact cavity collapse fills solid");
    assert_eq!(fill_rep_exact.opening_count, 0);
    assert_manifold_and_exact(&fill_exact, 3200.0, 1360.0, "open_box_exact_solid_fill");

    let (fill_sub, fill_rep_sub) = shell_result_table(&tbl, -(8.0 - THIN_PROBE_STEP), &[top_id])
        .expect("sub-band cavity collapse fills solid");
    assert_eq!(fill_rep_sub.opening_count, 0);
    assert_manifold_and_exact(&fill_sub, 3200.0, 1360.0, "open_box_subband_solid_fill");

    assert!(matches!(
        shell_result_table(&tbl, -8.0, &[]),
        Err(ShellRefusal::TopologyChange { .. })
    ));
}

#[test]
fn shell_box_subband_far_and_scale_invariance() {
    const SCALE_MICRO: f64 = 1.0e-3; // H-3: dimensionless scale probe
    const SUBBAND_REL_STEP: f64 = 1.0e-12; // H-3: dimensionless sub-band thickness ratio
    const THIN_REL_STEP: f64 = 1.0e-7; // H-3: dimensionless thin-shell thickness ratio
    const FAR_RESOLVED_REL_STEP: f64 = 1.0e-5; // H-3: dimensionless thickness ratio resolved above FAR ULP
    const SUBBAND_ULP_TOL: f64 = 5.0e-3; // H-3: dimensionless f64 ULP quantization bound at 1e-12*span
    const THIN_ULP_TOL: f64 = 1.0e-7; // H-3: dimensionless flux cancellation bound at 1e-7*span
    for join in [SolidOffsetJoin::Intersection, SolidOffsetJoin::Arc] {
        for scale in [SCALE_MICRO, 1.0_f64, 1.0e3_f64] {
            let (l, w, h) = (20.0 * scale, 16.0 * scale, 10.0 * scale);
            let base = part_node(
                SolidSpec::Box {
                    length: l,
                    width: w,
                    height: h,
                },
                0.5 * l,
                0.5 * w,
                0.5 * h,
            );
            let far = apply_far_rot(&base);
            let far_d = FAR_RESOLVED_REL_STEP * scale;
            const FAR_ULP_NUM: f64 = 1.0e-12; // H-3: IEEE-754 ULP floor at FAR_SHIFT (~3.5e3)
            let far_tol = (FAR_ULP_NUM / far_d).max(TIGHT_TEST_TOL);
            for (tag, node, d, tol) in [
                (
                    "origin_subband",
                    base.clone(),
                    SUBBAND_REL_STEP * scale,
                    SUBBAND_ULP_TOL,
                ),
                ("origin_thin", base, THIN_REL_STEP * scale, THIN_ULP_TOL),
                ("far_rot", far, far_d, far_tol),
            ] {
                let tbl = realize_table(&node);
                let pick_id = tbl
                    .faces()
                    .iter()
                    .max_by(|a, b| a.area.total_cmp(&b.area))
                    .expect("max face")
                    .id;
                let (shelled, rep) = shell_result_table_with_join(&tbl, -d, &[pick_id], join)
                    .unwrap_or_else(|e| {
                        panic!("shell_box {join:?} scale={scale} {tag} failed: {e:?}")
                    });
                assert_eq!(rep.opening_count, 1);
                // Expanded polynomial avoids `L*W*H - (L-2d)*(W-2d)*(H-d)` catastrophic cancellation.
                let exp_v = d * (l * w + 2.0 * h * (l + w)) - 2.0 * d * d * (l + w + 2.0 * h)
                    + 4.0 * d * d * d;
                let (vol, _) = shelled.exact_volume_and_area();
                assert!(
                    (vol - exp_v).abs() / exp_v <= tol,
                    "{join:?} scale={scale} {tag}: got={vol}, exp={exp_v}"
                );
            }
        }
    }
}

#[test]
fn frustum_open_at_both_ends_closing_below_its_top() {
    const SCALE_MICRO: f64 = 1.0e-3; // H-3: dimensionless scale probe
    for (tag, scale, rigid) in [
        ("micro", SCALE_MICRO, false),
        ("unit", 1.0_f64, false),
        ("macro", 1.0e3_f64, false),
        ("far_rot", 1.0_f64, true),
    ] {
        let mut node = part_node(
            SolidSpec::Cone {
                bottom_radius: 6.0 * scale,
                top_radius: 3.0 * scale,
                height: 4.0 * scale,
            },
            0.0,
            0.0,
            2.0 * scale,
        );
        if rigid {
            node = apply_far_rot(&node);
        }
        let tbl = realize_table(&node);
        let cap_ids: Vec<_> = tbl
            .faces()
            .iter()
            .filter(|f| {
                matches!(
                    f.carrier,
                    truck_shapeops::boolean::result_table::FaceCarrier::Plane { .. }
                )
            })
            .map(|f| f.id)
            .collect();
        assert_eq!(cap_ids.len(), 2, "{tag}: expected 2 planar end caps");
        let (shelled, rep) = shell_result_table(&tbl, -2.7 * scale, &cap_ids)
            .unwrap_or_else(|e| panic!("frustum open-both {tag} failed: {e:?}"));
        assert_eq!(rep.opening_count, 2);
        let exp_v = 75.9609375 * PI * scale.powi(3);
        let exp_a = 94.59375 * PI * scale.powi(2);
        assert_manifold_and_exact(&shelled, exp_v, exp_a, &format!("frustum_open_both_{tag}"));
    }
}

#[test]
fn blind_bored_block_grown_filleted_and_dimple_trim() {
    // 1. Filleted outer block (`fillet > 0`) with centered blind bore grown with Arc join.
    let raw_box = part_node(
        SolidSpec::Box {
            length: 20.0,
            width: 20.0,
            height: 10.0,
        },
        0.0,
        0.0,
        5.0,
    );
    let box_tbl = realize_table(&raw_box);
    let all_edges: Vec<BlendHandleRow> = box_tbl
        .logical_edges()
        .map(|e| BlendHandleRow {
            face_a: e.handle.face_a.0,
            face_b: e.handle.face_b.0,
            restriction: e.handle.restriction,
            id: e.handle.id.0,
        })
        .collect();
    let filleted = TreeNode::BlendRewrite {
        blend_rewrite: BlendRewriteNode {
            base: Box::new(raw_box),
            kind: "fillet".to_string(),
            size: 1.5,
            handles: all_edges,
            placement: None,
            label: None,
            color: None,
        },
    };
    let bore = part_node(
        SolidSpec::Cylinder {
            radius: 3.0,
            height: 8.0,
            axis: "z".to_string(),
        },
        0.0,
        0.0,
        8.0,
    );
    let part = TreeNode::Boolean {
        boolean: BooleanNode {
            mode: ModeValue::Subtract,
            a: Box::new(filleted),
            b: Box::new(bore),
            label: None,
            color: None,
        },
        placement: None,
    };
    let tbl = realize_table(&part);
    let (grown, _) = solid_grow_shrink_result_table(&tbl, 2.0, SolidOffsetJoin::Arc)
        .expect("filleted blind bored block grown");
    let summary = grown.topology_summary();
    assert_eq!(summary.open_edges, 0);
    assert_eq!(summary.nonmanifold_edges, 0);
    let (v, a) = grown.exact_volume_and_area();
    assert!(v > 4000.0 && a > 1200.0);

    // 2. Toroidal dimple trimming past `d >= bore_r` on shallow vs deep blind bores.
    let shallow = realize_table(&make_blind_bored_block_node(20.0, 20.0, 10.0, 2.0, 1.0));
    let (grown_shallow, _) = solid_grow_shrink_result_table(&shallow, 3.0, SolidOffsetJoin::Arc)
        .expect("shallow bore dimple cut by floor");
    let sum_s = grown_shallow.topology_summary();
    assert_eq!(sum_s.open_edges, 0);
    assert_eq!(sum_s.nonmanifold_edges, 0);
}

fn simpson_1d<F: Fn(f64) -> f64>(a: f64, b: f64, n: usize, f: F) -> f64 {
    let n_even = n + (n % 2);
    let h = (b - a) / (n_even as f64);
    let mut sum = f(a) + f(b);
    for i in 1..n_even {
        let w = if i % 2 == 1 { 4.0 } else { 2.0 };
        sum += w * f(a + (i as f64) * h);
    }
    sum * h / 3.0
}

#[test]
fn torus_grown_to_and_past_its_hole_arc_exact_and_invariant() {
    for (tag, scale, rigid) in [
        ("micro", 1.0e-3_f64, false), // H-3: dimensionless test scale
        ("unit", 1.0_f64, false),
        ("macro", 1.0e3_f64, false),
        ("far_rot", 1.0_f64, true),
    ] {
        let mut tor = part_node(
            SolidSpec::Torus {
                major: 4.0 * scale,
                minor: 2.0 * scale,
            },
            0.0,
            0.0,
            0.0,
        );
        if rigid {
            tor = apply_far_rot(&tor);
        }
        let tbl = realize_table(&tor);

        // 1. Horn torus: grown just to its hole (`d = 2 -> s = R = 4`).
        let (horn, _) = solid_grow_shrink_result_table(&tbl, 2.0 * scale, SolidOffsetJoin::Arc)
            .unwrap_or_else(|e| panic!("horn torus {tag} failed: {e:?}"));
        let r_maj = 4.0 * scale;
        let exp_horn_v = 2.0 * PI * PI * r_maj.powi(3);
        let exp_horn_a = 4.0 * PI * PI * r_maj.powi(2);
        assert_manifold_and_exact(&horn, exp_horn_v, exp_horn_a, &format!("horn_torus_{tag}"));

        // 2. Apple torus: grown past its hole (`d = 3 -> s = 5 > R = 4`).
        let (apple, _) = solid_grow_shrink_result_table(&tbl, 3.0 * scale, SolidOffsetJoin::Arc)
            .unwrap_or_else(|e| panic!("apple torus {tag} failed: {e:?}"));
        let s = 5.0 * scale;
        let c = (s * s - r_maj * r_maj).sqrt();
        let phi = (r_maj / s).acos();
        let exp_apple_v = 2.0
            * PI
            * (PI * r_maj * s * s + 2.0 * c.powi(3) / 3.0 - r_maj * (s * s * phi - r_maj * c));
        let exp_apple_a = 2.0 * PI * (2.0 * r_maj * s * (PI - phi) + 2.0 * s * c);
        assert_manifold_and_exact(
            &apple,
            exp_apple_v,
            exp_apple_a,
            &format!("apple_torus_{tag}"),
        );

        // Intersection join must still refuse torus self-intersection cleanly.
        assert!(matches!(
            solid_grow_shrink_result_table(&tbl, 3.0 * scale, SolidOffsetJoin::Intersection),
            Err(ShellRefusal::FocalCollapse { .. })
        ));
    }
}

#[test]
fn axisymmetric_filleted_and_rounded_solids_offset_and_shell_exact() {
    for (tag, scale, rigid) in [
        ("micro", 1.0e-3_f64, false), // H-3: dimensionless test scale
        ("unit", 1.0_f64, false),
        ("macro", 1.0e3_f64, false),
        ("far_rot", 1.0_f64, true),
    ] {
        // Puck with bottom rim rounded to `r = 2`, shelled open at top `t = -3` past its round!
        let mut puck = part_node(
            SolidSpec::Lathe {
                profile: vec![
                    LatheEdge::Line {
                        a: [0.0, 0.0],
                        b: [4.0 * scale, 0.0],
                    },
                    LatheEdge::Arc {
                        center: [4.0 * scale, 2.0 * scale],
                        radius: 2.0 * scale,
                        start_angle: -90.0,
                        end_angle: 0.0,
                    },
                    LatheEdge::Line {
                        a: [6.0 * scale, 2.0 * scale],
                        b: [6.0 * scale, 10.0 * scale],
                    },
                    LatheEdge::Line {
                        a: [6.0 * scale, 10.0 * scale],
                        b: [0.0, 10.0 * scale],
                    },
                    LatheEdge::Line {
                        a: [0.0, 10.0 * scale],
                        b: [0.0, 0.0],
                    },
                ],
                arc_deg: 360.0,
                start_deg: 0.0,
            },
            0.0,
            0.0,
            0.0,
        );
        if rigid {
            puck = apply_far_rot(&puck);
        }
        let puck_tbl = realize_table(&puck);
        let top_fid = puck_tbl
            .faces()
            .iter()
            .filter_map(|f| match f.carrier {
                truck_shapeops::boolean::result_table::FaceCarrier::Plane { .. } => Some(f),
                _ => None,
            })
            .max_by(|a, b| a.area.total_cmp(&b.area))
            .expect("top cap")
            .id;
        // Find top planar cap (smaller z has corner round r=4 < top r=6 -> larger area).
        let (shelled, _) = shell_result_table(&puck_tbl, -3.0 * scale, &[top_fid])
            .unwrap_or_else(|e| panic!("rounded puck shell {tag} failed: {e:?}"));
        let a_c = 4.0 * (1.0 - PI / 4.0);
        let rho_c = 6.0 - 2.0 * (10.0 - 3.0 * PI) / (3.0 * (4.0 - PI));
        let v_r = 360.0 * PI - 2.0 * PI * a_c * rho_c;
        let exp_v = (v_r - 9.0 * 7.0 * PI) * scale.powi(3);
        let a_r = 2.0 * PI * 6.0 * 8.0 + PI * 16.0 + 2.0 * PI * 2.0 * (2.0 * PI + 2.0) + PI * 36.0;
        let exp_a = (a_r + 2.0 * PI * 3.0 * 7.0) * scale.powi(2);
        assert_manifold_and_exact(&shelled, exp_v, exp_a, &format!("puck_shell_{tag}"));

        // Ball-tipped cone shelled open at base past tip radius (`r_tip = 1, t = 1.5`).
        let s5 = 5.0_f64.sqrt();
        let r_tan = 2.0 / s5;
        let z_tan = 12.0 - 4.0 / s5;
        let z_ball_c = 12.0 - s5;
        let ang_tan = (z_tan - z_ball_c).atan2(r_tan).to_degrees();
        let mut btc = part_node(
            SolidSpec::Lathe {
                profile: vec![
                    LatheEdge::Line {
                        a: [0.0, 0.0],
                        b: [6.0 * scale, 0.0],
                    },
                    LatheEdge::Line {
                        a: [6.0 * scale, 0.0],
                        b: [r_tan * scale, z_tan * scale],
                    },
                    LatheEdge::Arc {
                        center: [0.0, z_ball_c * scale],
                        radius: 1.0 * scale,
                        start_angle: ang_tan,
                        end_angle: 90.0,
                    },
                    LatheEdge::Line {
                        a: [0.0, (z_ball_c + 1.0) * scale],
                        b: [0.0, 0.0],
                    },
                ],
                arc_deg: 360.0,
                start_deg: 0.0,
            },
            0.0,
            0.0,
            0.0,
        );
        if rigid {
            btc = apply_far_rot(&btc);
        }
        let btc_tbl = realize_table(&btc);
        let base_fid = btc_tbl
            .faces()
            .iter()
            .find(|f| {
                matches!(
                    f.carrier,
                    truck_shapeops::boolean::result_table::FaceCarrier::Plane { .. }
                )
            })
            .expect("base plane")
            .id;
        let (btc_sh, _) = shell_result_table(&btc_tbl, -1.5 * scale, &[base_fid])
            .unwrap_or_else(|e| panic!("ball-tipped cone shell {tag} failed: {e:?}"));
        let h_cav = 12.0 - 1.5 * s5;
        let v0_btc = (PI / 3.0) * (12.0 - 4.0 / s5) * (36.0 + 12.0 / s5 + 0.8)
            + (PI / 3.0) * (1.0 - 1.0 / s5).powi(2) * (2.0 + 1.0 / s5);
        let a0_btc = 36.0 * PI
            + PI * (6.0 + r_tan) * ((6.0 - r_tan).hypot(z_tan))
            + 2.0 * PI * (1.0 - 1.0 / s5);
        let exp_btc_v = (v0_btc - PI * h_cav.powi(3) / 12.0) * scale.powi(3);
        let exp_btc_a =
            (a0_btc - PI * h_cav * h_cav / 4.0 + PI * h_cav * h_cav * s5 / 4.0) * scale.powi(2);
        assert_manifold_and_exact(&btc_sh, exp_btc_v, exp_btc_a, &format!("btc_shell_{tag}"));
    }
}

#[test]
fn elliptic_cylinder_and_option_a_swallowtail_quadrature_exact() {
    let a = 5.0_f64;
    let b = 3.0_f64;
    let h = 10.0_f64;
    let ell = part_node(
        SolidSpec::Prism {
            profile: vec![ProfileEdge::Ellipse {
                center: [0.0, 0.0, 0.0],
                x_radius: a,
                y_radius: b,
                normal: [0.0, 0.0, 1.0],
                x_dir: [1.0, 0.0, 0.0],
            }],
            amount: h,
            both: false,
        },
        0.0,
        0.0,
        0.0,
    );
    let tbl = realize_table(&ell);

    // 1. Option A: `offset/elliptic-cylinder-shrunk-past-its-curvature` (`d = -2.5`, `-2.5 < -b^2/a = -1.8`),
    //    verified against independent 1D Simpson quadrature on the trimmed parallel branch `[theta_*, pi - theta_*]`.
    let d_sw = 2.5_f64;
    let sin2_star = ((d_sw * a / b).powi(2) - b * b) / (a * a - b * b);
    let theta_star = sin2_star.sqrt().asin();
    let x_inner = |th: f64| -> f64 {
        let den = (a * a * th.sin().powi(2) + b * b * th.cos().powi(2)).sqrt();
        a * th.cos() - d_sw * b * th.cos() / den
    };
    let y_inner = |th: f64| -> f64 {
        let den = (a * a * th.sin().powi(2) + b * b * th.cos().powi(2)).sqrt();
        b * th.sin() - d_sw * a * th.sin() / den
    };
    let step_eps = 1.0e-7_f64; // H-3: dimensionless test finite-diff quadrature step
    let perim_top = simpson_1d(theta_star, PI - theta_star, 512, |th| {
        let dx = (x_inner(th + step_eps) - x_inner(th - step_eps)) / (2.0 * step_eps);
        let dy = (y_inner(th + step_eps) - y_inner(th - step_eps)) / (2.0 * step_eps);
        dx.hypot(dy)
    });
    let area_half = simpson_1d(theta_star, PI - theta_star, 512, |th| {
        let dx = (x_inner(th + step_eps) - x_inner(th - step_eps)) / (2.0 * step_eps);
        -y_inner(th) * dx
    });
    let cap_area = 2.0 * area_half;
    let cap_perim = 2.0 * perim_top;
    let h_shrunk = h - 2.0 * d_sw;
    let exp_v_sw = cap_area * h_shrunk;
    let exp_a_sw = 2.0 * cap_area + cap_perim * h_shrunk;

    for (tag, node) in [("unit", ell.clone()), ("far_rot", apply_far_rot(&ell))] {
        let t_cur = realize_table(&node);
        let (out, rep) = solid_grow_shrink_result_table(&t_cur, -d_sw, SolidOffsetJoin::Arc)
            .unwrap_or_else(|e| panic!("elliptic swallowtail {tag} failed: {e:?}"));
        let sum = out.topology_summary();
        assert_eq!(sum.open_edges, 0, "{tag}: open_edges");
        assert_eq!(sum.nonmanifold_edges, 0, "{tag}: nonmanifold_edges");
        assert!(out.to_leaf_solid().is_some());
        assert_ne!(
            *rep.grade.worst(),
            truck_epistemics::P2Grade::Certified,
            "fitted spline net must not claim Certified"
        );
        let (v, area) = out.exact_volume_and_area();
        assert!(
            (v - exp_v_sw).abs() / exp_v_sw <= TIGHT_TEST_TOL,
            "{tag}: swallowtail V got={v} exp={exp_v_sw}"
        );
        assert!(
            (area - exp_a_sw).abs() / exp_a_sw <= TIGHT_TEST_TOL,
            "{tag}: swallowtail A got={area} exp={exp_a_sw}"
        );
    }

    // 2. Grow (`d = +2.0`, Arc) verified against Steiner's formula with independent quadrature.
    let d_gr = 2.0_f64;
    let l_ell = 4.0
        * simpson_1d(0.0, 0.5 * PI, 512, |th| {
            (a * a * th.sin().powi(2) + b * b * th.cos().powi(2)).sqrt()
        });
    let v0 = PI * a * b * h;
    let s0 = 2.0 * PI * a * b + l_ell * h;
    let m0 = PI * l_ell / 2.0 + PI * h;
    let exp_v_gr = v0 + s0 * d_gr + m0 * d_gr * d_gr + (4.0 / 3.0) * PI * d_gr.powi(3);
    let exp_a_gr = s0 + 2.0 * m0 * d_gr + 4.0 * PI * d_gr * d_gr;
    let (grown, _) = solid_grow_shrink_result_table(&tbl, d_gr, SolidOffsetJoin::Arc)
        .expect("elliptic cylinder grow");
    let (vg, ag) = grown.exact_volume_and_area();
    assert!((vg - exp_v_gr).abs() / exp_v_gr <= 1.0e-6); // H-3: dimensionless test spline tol
    assert!((ag - exp_a_gr).abs() / exp_a_gr <= 1.0e-6); // H-3: dimensionless test spline tol

    // 3. Honest refusal under CertifiedMinimum for fitted spline offset!
    let strict = Policy::new(
        0.1,
        0.1,
        0.1,
        PerProperty {
            p1: Requirement::Required,
            p2: Requirement::Required,
            p3: Requirement::Required,
            p4: Requirement::Reported,
            p5: Requirement::Required,
        },
        P2GradeRequirement::CertifiedMinimum,
    )
    .expect("policy");
    let refused = with_construction_policy(strict, || {
        solid_grow_shrink_result_table_stage(&tbl, -d_sw, SolidOffsetJoin::Arc)
    });
    assert!(
        refused.is_err(),
        "CertifiedMinimum must refuse fitted RationalNet elliptic offset"
    );
}
