//! Real-geometry regressions from the Section 3.2 box-cylinder and
//! cylinder-cylinder adversarial catalogue (`truck123d/tools/adversarial/cylinders.py`).
//!
//! 1. `cap_inside_wall_sub_band_does_not_drop_end_cap`: perpendicular cylinders
//!    with caps shifted +-1e-9 (sub-band) previously kept two mutually-covering
//!    duplicate arcs on the same face pair, flipping R4 parity twice and
//!    silently dropping an entire end-cap clip (+6.687 volume error).
//! 2. `steinmetz_rotated_seams_match_exact_volume`: equal-radius perpendicular
//!    cylinders with rotated quarter-seams (23.1/37.3 deg, normal and swapped,
//!    and 45/45 deg) must match the exact Steinmetz volumes (16 r^3 / 3).
//! 3. `inscribed_box_cylinder_meets_exact_volumes`: box [-5,5]^3 meeting an
//!    inscribed cylinder r=5 on z=5 must not condemn the side faces on a
//!    2-point singular boundary point touch.
//! 4. `parallel_internal_tangent_offseam_union`: internally tangent parallel
//!    cylinders with rotated seam must deduplicate their tangent-seed retrace
//!    and construct to exact volume.

use serde_json::{Value, json};
use truck123d::TreeNode;
use truck123d::realize::query::realize_facts_cached;

fn cyl_frame(axis: [f64; 3], seam_deg: f64) -> Value {
    let norm = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    let z = [axis[0] / norm, axis[1] / norm, axis[2] / norm];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let normalize = |v: [f64; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let (x0, y0) = if z[0].abs() < 1.0e-15 && z[1].abs() < 1.0e-15 && z[2] > 0.0 {
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
    } else if z[2].abs() < 0.9 {
        let x = normalize(cross([0.0, 0.0, 1.0], z));
        (x, cross(z, x))
    } else {
        let x = normalize(cross([0.0, 1.0, 0.0], z));
        (x, cross(z, x))
    };
    let (x, y) = if seam_deg != 0.0 {
        let a = seam_deg.to_radians();
        let (ca, sa) = (a.cos(), a.sin());
        (
            [
                ca * x0[0] + sa * y0[0],
                ca * x0[1] + sa * y0[1],
                ca * x0[2] + sa * y0[2],
            ],
            [
                -sa * x0[0] + ca * y0[0],
                -sa * x0[1] + ca * y0[1],
                -sa * x0[2] + ca * y0[2],
            ],
        )
    } else {
        (x0, y0)
    };
    json!({ "x_dir": x, "y_dir": y, "z_dir": z })
}

fn make_cyl(radius: f64, height: f64, center: [f64; 3], axis: [f64; 3], seam_deg: f64) -> Value {
    json!({
        "part": {
            "solid": { "kind": "cylinder", "radius": radius, "height": height, "axis": "z" },
            "x": center[0],
            "y": center[1],
            "z": center[2],
            "rz": 0.0,
            "rotation": cyl_frame(axis, seam_deg)
        }
    })
}

fn make_box(size: [f64; 3], center: [f64; 3]) -> Value {
    json!({
        "part": {
            "solid": { "kind": "box", "length": size[0], "width": size[1], "height": size[2] },
            "x": center[0],
            "y": center[1],
            "z": center[2],
            "rz": 0.0
        }
    })
}

fn bool_vol(mode: &str, a: &Value, b: &Value) -> f64 {
    let val = json!({ "boolean": { "mode": mode, "a": a, "b": b } });
    let key = val.to_string();
    let tree: TreeNode = serde_json::from_value(val).expect("valid tree");
    let facts = realize_facts_cached(&key, &tree).expect("boolean must realize");
    facts.volume
}

fn assert_rel(got: f64, expected: f64, label: &str) {
    let rel = (got - expected).abs() / expected.abs();
    assert!(
        rel <= 1.0e-6,
        "{label}: got {got}, expected {expected}, rel {rel:.2e}"
    );
}

#[test]
fn cap_inside_wall_sub_band_does_not_drop_end_cap() {
    let c1 = make_cyl(5.0, 20.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    // Exact reference volumes for r1=5, h1=20, r2=3, y in [-5+d, 5+d]:
    // V_int = 269.37032752..., V_union = 1584.169338..., V_a_minus_b = 1301.425999...
    let v_int_ref = 269.370327523285;
    let v_union_ref = 1584.169338045561;
    let v_amb_ref = 1301.425999271612;
    for d in [1.0e-9, -1.0e-9] {
        let c2 = make_cyl(3.0, 10.0, [0.0, d, 0.0], [0.0, 1.0, 0.0], 0.0);
        assert_rel(
            bool_vol("intersect", &c1, &c2),
            v_int_ref,
            &format!("intersect d={d:e}"),
        );
        assert_rel(
            bool_vol("union", &c1, &c2),
            v_union_ref,
            &format!("union d={d:e}"),
        );
        assert_rel(
            bool_vol("subtract", &c1, &c2),
            v_amb_ref,
            &format!("a_minus_b d={d:e}"),
        );
    }
}

#[test]
fn steinmetz_rotated_seams_match_exact_volume() {
    let r = 5.0_f64;
    let h = 20.0_f64;
    let v_cyl = std::f64::consts::PI * r * r * h;
    let v_int = 16.0 * r * r * r / 3.0;
    let v_union = 2.0 * v_cyl - v_int;
    let v_sub = v_cyl - v_int;

    for (s1, s2) in [(23.1, 37.3), (45.0, 45.0)] {
        let c1 = make_cyl(r, h, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], s1);
        let c2 = make_cyl(r, h, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], s2);
        assert_rel(
            bool_vol("union", &c1, &c2),
            v_union,
            &format!("union {s1}/{s2}"),
        );
        assert_rel(
            bool_vol("union", &c2, &c1),
            v_union,
            &format!("union swap {s1}/{s2}"),
        );
        assert_rel(
            bool_vol("intersect", &c1, &c2),
            v_int,
            &format!("intersect {s1}/{s2}"),
        );
        assert_rel(
            bool_vol("intersect", &c2, &c1),
            v_int,
            &format!("intersect swap {s1}/{s2}"),
        );
        assert_rel(
            bool_vol("subtract", &c1, &c2),
            v_sub,
            &format!("a_minus_b {s1}/{s2}"),
        );
        assert_rel(
            bool_vol("subtract", &c2, &c1),
            v_sub,
            &format!("b_minus_a {s1}/{s2}"),
        );
    }
}

#[test]
fn inscribed_box_cylinder_meets_exact_volumes() {
    let box_a = make_box([10.0, 10.0, 10.0], [0.0, 0.0, 0.0]);
    let cyl_b = make_cyl(5.0, 6.0, [0.0, 0.0, 8.0], [0.0, 0.0, 1.0], 0.0);
    let vb = std::f64::consts::PI * 25.0 * 6.0;
    assert_rel(bool_vol("union", &box_a, &cyl_b), 1000.0 + vb, "union");
    assert_rel(bool_vol("subtract", &box_a, &cyl_b), 1000.0, "a_minus_b");
    assert_rel(bool_vol("subtract", &cyl_b, &box_a), vb, "b_minus_a");
}

#[test]
fn parallel_internal_tangent_offseam_union() {
    let c1 = make_cyl(5.0, 16.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    let c2 = make_cyl(3.0, 24.0, [2.0, 0.0, 0.0], [0.0, 0.0, 1.0], 37.3);
    let expected = std::f64::consts::PI * (25.0 * 16.0 + 9.0 * 8.0);
    assert_rel(bool_vol("union", &c1, &c2), expected, "int_tan_off union");
}

#[test]
fn steinmetz_ang25_perturbed_no_branch_jump() {
    // Intersecting cylinders at 25 deg with r2 = 5 +- 1e-4: near the saddle the
    // two hyperbolic branches have radius of curvature ~sqrt(2 R dr) ~ 0.03 mm.
    // The SSI marcher must preserve the canonical orientation of n0 x n1 and
    // never jump onto the opposite hyperbolic branch.
    let rad = 25.0_f64.to_radians();
    let ax2 = [0.0, rad.sin(), rad.cos()];
    let h_thr = (20.0 / rad.sin() + 8.0).ceil(); // 56.0
    let c1 = make_cyl(5.0, h_thr, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    for (dr, v_int_approx) in [(1.0e-4, 1577.4566_f64), (-1.0e-4, 1577.4250_f64)] {
        let r2 = 5.0 + dr;
        let c2 = make_cyl(r2, h_thr + 2.0, [0.0, 0.0, 0.0], ax2, 0.0);
        let v1 = std::f64::consts::PI * 25.0 * h_thr;
        let v2 = std::f64::consts::PI * r2 * r2 * (h_thr + 2.0);
        let vi = bool_vol("intersect", &c1, &c2);
        let vu = bool_vol("union", &c1, &c2);
        let va = bool_vol("subtract", &c1, &c2);
        let vb = bool_vol("subtract", &c2, &c1);
        // Inclusion-exclusion identities must hold to < 1e-6 relative.
        assert_rel(vu + vi, v1 + v2, &format!("inc-exc union+int dr={dr:e}"));
        assert_rel(va + vi, v1, &format!("inc-exc a_minus_b+int dr={dr:e}"));
        assert_rel(vb + vi, v2, &format!("inc-exc b_minus_a+int dr={dr:e}"));
        // Sanity check against Steinmetz 16 r^3 / (3 sin 25 deg) = 1577.441.
        assert!(
            (vi - v_int_approx).abs() < 0.2,
            "dr={dr:e}: intersect vol {vi} far from {v_int_approx}"
        );
    }
}

#[test]
fn parallel_internal_tangent_canonical_contact_domain() {
    // Internally tangent parallel cylinders:
    // 1) equals (same height 16): union, union(swap), intersect are 2-manifold.
    let c1 = make_cyl(5.0, 16.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    let c2_eq = make_cyl(2.5, 16.0, [2.5, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    let v1 = std::f64::consts::PI * 25.0 * 16.0;
    let v2 = std::f64::consts::PI * 6.25 * 16.0;
    assert_rel(bool_vol("union", &c1, &c2_eq), v1, "int_tan equals union");
    assert_rel(
        bool_vol("union", &c2_eq, &c1),
        v1,
        "int_tan equals union swap",
    );
    assert_rel(
        bool_vol("intersect", &c1, &c2_eq),
        v2,
        "int_tan equals intersect",
    );
    // 2) overlaps (c1 z in [-8, 8], c2 z in [0, 12]): partial axial contact domain
    //    D_contact = D_A ∩ D_B = [0, 8]. union, intersect, b_minus_a are 2-manifold.
    let c2_ov = make_cyl(2.5, 12.0, [2.5, 0.0, 6.0], [0.0, 0.0, 1.0], 0.0);
    let v_ov_int = std::f64::consts::PI * 6.25 * 8.0;
    let v_ov_b = std::f64::consts::PI * 6.25 * 12.0;
    assert_rel(
        bool_vol("union", &c1, &c2_ov),
        v1 + v_ov_b - v_ov_int,
        "int_tan overlaps union",
    );
    assert_rel(
        bool_vol("intersect", &c1, &c2_ov),
        v_ov_int,
        "int_tan overlaps intersect",
    );
    assert_rel(
        bool_vol("subtract", &c2_ov, &c1),
        v_ov_b - v_ov_int,
        "int_tan overlaps b_minus_a",
    );
}

#[test]
fn inscribed_box_cyl_coupled_perturbations_scalar_exit_side() {
    // Box [-5,5]^3 vs cylinder r = 5 + d, z shifted by -d (or +d):
    // When scalar_ssi bisects a step exiting both domains, it must report the
    // domain actually exited at `hi`, not the unbisected `!in_l`.
    let box_a = make_box([10.0, 10.0, 10.0], [0.0, 0.0, 0.0]);
    for (dr, dz) in [(1.0e-4, -1.0e-4), (1.0e-6, -1.0e-6), (1.0e-6, 1.0e-6)] {
        let r = 5.0 + dr;
        let cyl_b = make_cyl(r, 10.0, [0.0, 0.0, dz], [0.0, 0.0, 1.0], 0.0);
        let v_a = 1000.0_f64;
        let v_b = std::f64::consts::PI * r * r * 10.0;
        let vi = bool_vol("intersect", &box_a, &cyl_b);
        let vu = bool_vol("union", &box_a, &cyl_b);
        let va = bool_vol("subtract", &box_a, &cyl_b);
        let vb = bool_vol("subtract", &cyl_b, &box_a);
        assert_rel(
            vu + vi,
            v_a + v_b,
            &format!("inc-exc union+int dr={dr:e} dz={dz:e}"),
        );
        assert_rel(
            va + vi,
            v_a,
            &format!("inc-exc a_minus_b+int dr={dr:e} dz={dz:e}"),
        );
        assert_rel(
            vb + vi,
            v_b,
            &format!("inc-exc b_minus_a+int dr={dr:e} dz={dz:e}"),
        );
    }
}

#[test]
fn coaxial_equal_shifted_no_phantom_chord() {
    // Two equal-radius parallel cylinders shifted by 1e-4 along X (resolved):
    // edge_face_roots_inner must not treat near-tangent peeling as a coincident
    // run or emit phantom contour seeds where distance == COINCIDENT_EDGE_GAP,
    // and coincident_leaves must sample thin cap crescents in exact UV space.
    let r = 5.0_f64;
    let h = 16.0_f64;
    let d = 1.0e-4_f64;
    let c1 = make_cyl(r, h, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    let c2 = make_cyl(r, h, [d, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    let v_cyl = std::f64::consts::PI * r * r * h;
    // Exact lens area for equal circles of radius r separated by d:
    // A_lens = 2 r^2 acos(d / (2 r)) - (d / 2) sqrt(4 r^2 - d^2)
    let lens = 2.0 * r * r * (d / (2.0 * r)).acos() - 0.5 * d * (4.0 * r * r - d * d).sqrt();
    let v_int = lens * h;
    let v_union = 2.0 * v_cyl - v_int;
    let v_sub = v_cyl - v_int;
    assert_rel(
        bool_vol("union", &c1, &c2),
        v_union,
        "coax shift 1e-4 union",
    );
    assert_rel(
        bool_vol("intersect", &c1, &c2),
        v_int,
        "coax shift 1e-4 intersect",
    );
    assert_rel(
        bool_vol("subtract", &c1, &c2),
        v_sub,
        "coax shift 1e-4 a_minus_b",
    );
    assert_rel(
        bool_vol("subtract", &c2, &c1),
        v_sub,
        "coax shift 1e-4 b_minus_a",
    );
}

#[test]
fn skew_one_loop_volume_accuracy_and_topology() {
    // Skew 90-deg cylinders (r1=5, h1=20 at origin; r2=3, h2=24 at x=5 along Y):
    // single intersection loop; adaptive feature-scaled sagitta must achieve
    // < 1e-6 relative volume accuracy and closed genus-0 topology (shells=1, chi=2).
    let c1 = make_cyl(5.0, 20.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    let c2 = make_cyl(3.0, 24.0, [5.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.0);
    let val = json!({ "boolean": { "mode": "intersect", "a": c1, "b": c2 } });
    let key = val.to_string();
    let tree: TreeNode = serde_json::from_value(val).expect("valid tree");
    let facts = realize_facts_cached(&key, &tree).expect("skew one_loop intersect must realize");
    assert_rel(facts.volume, 86.71520097, "skew one_loop intersect");
    assert_eq!(facts.shells, 1, "one connected shell");
    assert_eq!(facts.euler_characteristic, 2, "genus-0 closed shell chi=2");
    assert_eq!(facts.open_edges, 0, "no open boundary edges");
    assert_eq!(facts.nonmanifold_edges, 0, "no non-manifold edges");

    // Genus-1 sanity check: box with a cylindrical through-hole has chi = 0, shells = 1.
    let bx = make_box([10.0, 10.0, 10.0], [0.0, 0.0, 0.0]);
    let bore = make_cyl(2.5, 20.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    let sub_val = json!({ "boolean": { "mode": "subtract", "a": bx, "b": bore } });
    let sub_key = sub_val.to_string();
    let sub_tree: TreeNode = serde_json::from_value(sub_val).expect("valid tree");
    let sub_facts = realize_facts_cached(&sub_key, &sub_tree).expect("through-hole must realize");
    assert_eq!(sub_facts.shells, 1, "through-hole is one shell");
    assert_eq!(
        sub_facts.euler_characteristic, 0,
        "genus-1 through-hole chi=0"
    );
    assert_eq!(sub_facts.open_edges, 0);
    assert_eq!(sub_facts.nonmanifold_edges, 0);
}

#[test]
fn par_int_tan_seam_perturbed_constructs_manifold_ops() {
    // Internally tangent parallel cylinders (r1=5, h1=16 at origin; r2=3, h2=20
    // at x=2) with B's seam rotated by +-1e-6 / +-1e-9 rad: seed_vertex_renames
    // must propagate into EdgeLists so edge-border splits and trace arcs share
    // the same canonical vertex id at [5, 0, +-8].
    // (a_minus_b is a genuine 1D tangent-line non-manifold edge along [5,0,+-8].)
    let c1 = make_cyl(5.0, 16.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    for seam_rad in [1.0e-6_f64 / 3.0, -1.0e-6_f64 / 3.0, 1.0e-9_f64 / 3.0] {
        let c2 = make_cyl(
            3.0,
            20.0,
            [2.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            seam_rad.to_degrees(),
        );
        assert_rel(
            bool_vol("union", &c1, &c2),
            1369.73439696515,
            &format!("par_int_tan_seam union {seam_rad:e}"),
        );
        assert_rel(
            bool_vol("intersect", &c1, &c2),
            452.3893421169302,
            &format!("par_int_tan_seam intersect {seam_rad:e}"),
        );
        assert_rel(
            bool_vol("subtract", &c2, &c1),
            113.09733552923255,
            &format!("par_int_tan_seam b_minus_a {seam_rad:e}"),
        );
    }
}

#[test]
fn skew_pinch_single_shell_and_two_lobes_topology() {
    // Internally tangent perpendicular skew cylinders (r1=5, h1=22 at origin;
    // r2=3, h2=24 at x=2 along Y): a_minus_b is a single connected shell with
    // one pinch vertex at [5, 0, 0] (unpinched chi=2, shells=1, pinch=1);
    // b_minus_a is two lobes touching at [5, 0, 0] (unpinched chi=4, shells=2, pinch=1).
    let c1 = make_cyl(5.0, 22.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    let c2 = make_cyl(3.0, 24.0, [2.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.0);

    let amb_val = json!({ "boolean": { "mode": "subtract", "a": c1, "b": c2 } });
    let amb_tree: TreeNode = serde_json::from_value(amb_val.clone()).expect("valid tree");
    let amb = realize_facts_cached(&amb_val.to_string(), &amb_tree)
        .expect("skew_pinch a_minus_b must realize");
    assert_rel(amb.volume, 1488.1295306477905, "skew_pinch a_minus_b");
    assert_eq!(amb.shells, 1);
    assert_eq!(amb.components, 1);
    assert_eq!(amb.euler_characteristic, 1);
    assert_eq!(amb.normalized_euler_characteristic, 2);
    assert_eq!(amb.open_edges, 0);
    assert_eq!(amb.nonmanifold_edges, 0);
    assert_eq!(amb.pinch_vertices, 1);
    assert_eq!(amb.irregular_vertex_links, 0);

    let bma_val = json!({ "boolean": { "mode": "subtract", "a": c2, "b": c1 } });
    let bma_tree: TreeNode = serde_json::from_value(bma_val.clone()).expect("valid tree");
    let bma = realize_facts_cached(&bma_val.to_string(), &bma_tree)
        .expect("skew_pinch b_minus_a must realize");
    assert_rel(bma.volume, 438.8375843487994, "skew_pinch b_minus_a");
    assert_eq!(bma.shells, 2);
    assert_eq!(bma.components, 1);
    assert_eq!(bma.euler_characteristic, 3);
    assert_eq!(bma.normalized_euler_characteristic, 4);
    assert_eq!(bma.open_edges, 0);
    assert_eq!(bma.nonmanifold_edges, 0);
    assert_eq!(bma.pinch_vertices, 1);
    assert_eq!(bma.irregular_vertex_links, 0);
}

fn far_rot_matrix() -> [[f64; 3]; 3] {
    // Rodrigues rotation around (1, 2, 3) by 0.7371 rad (matches adv.ROT).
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

fn apply_far_rot(part: &Value) -> Value {
    let m = far_rot_matrix();
    let shift = [1234.5678, -2345.6789, 3456.7891];
    let p = part.get("part").expect("part");
    let pos = [
        p["x"].as_f64().unwrap(),
        p["y"].as_f64().unwrap(),
        p["z"].as_f64().unwrap(),
    ];
    let pos2 = mat_vec(&m, pos);
    let rot = &p["rotation"];
    let read_v = |k: &str| {
        let a = rot[k].as_array().unwrap();
        [
            a[0].as_f64().unwrap(),
            a[1].as_f64().unwrap(),
            a[2].as_f64().unwrap(),
        ]
    };
    let xd = mat_vec(&m, read_v("x_dir"));
    let yd = mat_vec(&m, read_v("y_dir"));
    let zd = mat_vec(&m, read_v("z_dir"));
    json!({
        "part": {
            "solid": p["solid"],
            "x": pos2[0] + shift[0],
            "y": pos2[1] + shift[1],
            "z": pos2[2] + shift[2],
            "rz": 0.0,
            "rotation": { "x_dir": xd, "y_dir": yd, "z_dir": zd }
        }
    })
}

#[test]
fn cap_inside_and_meets_far_rot_no_seed_chord_override() {
    // Under far_rot, a real marched SSI curve must always outrank a synthetic
    // fallback `seed_chord` under mutual coverage (clears the 11 Phase-0
    // cap+-1e-09 far_rot R6 refusals).
    let c1 = apply_far_rot(&make_cyl(5.0, 20.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0));
    for d in [1.0e-9, -1.0e-9] {
        let c2 = apply_far_rot(&make_cyl(3.0, 10.0, [0.0, d, 0.0], [0.0, 1.0, 0.0], 0.0));
        assert_rel(
            bool_vol("union", &c1, &c2),
            1584.169338045561,
            &format!("cap_inside far_rot union d={d:e}"),
        );
        assert_rel(
            bool_vol("intersect", &c1, &c2),
            269.370327523285,
            &format!("cap_inside far_rot intersect d={d:e}"),
        );
        assert_rel(
            bool_vol("subtract", &c1, &c2),
            1301.425999271612,
            &format!("cap_inside far_rot a_minus_b d={d:e}"),
        );
    }
    let c_meets = apply_far_rot(&make_cyl(
        3.0,
        10.0,
        [0.0, 10.0 - 1.0e-9, 0.0],
        [0.0, 1.0, 0.0],
        0.0,
    ));
    assert_rel(
        bool_vol("union", &c1, &c_meets),
        1853.5396656462362,
        "cap_meets far_rot union cap-1e-09",
    );
    assert_rel(
        bool_vol("subtract", &c1, &c_meets),
        1570.7963267948966,
        "cap_meets far_rot a_minus_b cap-1e-09",
    );
}

#[test]
fn coaxial_rad_1e6_far_rot_topology_invariant() {
    // Coaxial cylinders with a 1e-6 radial gap must stay cleanly separated at
    // both id and far_rot (`exact_at` coincident_edge_gap, no spurious face
    // split or pinch vertex).
    let c1 = make_cyl(5.0, 16.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    let c2 = make_cyl(5.0 + 1.0e-6, 24.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    for (label, a, b) in [
        ("id", c2.clone(), c1.clone()),
        ("far_rot", apply_far_rot(&c2), apply_far_rot(&c1)),
    ] {
        let val = json!({ "boolean": { "mode": "subtract", "a": a, "b": b } });
        let tree: TreeNode = serde_json::from_value(val.clone()).expect("valid tree");
        let f = realize_facts_cached(&val.to_string(), &tree).expect("must realize");
        assert_eq!(f.shells, 2, "{label} shells");
        assert_eq!(f.components, 2, "{label} components");
        assert_eq!(f.euler_characteristic, 4, "{label} global chi");
        assert_eq!(
            f.normalized_euler_characteristic, 4,
            "{label} normalized chi"
        );
        assert_eq!(f.pinch_vertices, 0, "{label} pinch_vertices");
        assert_eq!(f.irregular_vertex_links, 0, "{label} irregular links");
    }
}

#[test]
fn skew_crit_sum_tan_lens_sub_ppm_accuracy() {
    // Resolved near-tangent skew lenses (d = -1e-4, -1e-6) must achieve
    // sub-ppm volume accuracy via local curvature sagitta refinement.
    let c1 = make_cyl(5.0, 22.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    for (d, ref_vol) in [
        (1.0e-4_f64, 1.2167254912190076e-7),
        (1.0e-6_f64, 1.21673352190785e-11),
    ] {
        let c2 = make_cyl(3.0, 24.0, [8.0 - d, 0.0, 0.0], [0.0, 1.0, 0.0], 0.0);
        assert_rel(
            bool_vol("intersect", &c1, &c2),
            ref_vol,
            &format!("skew crit_sum_tan intersect d=-{d:e}"),
        );
    }
}
