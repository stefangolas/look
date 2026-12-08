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
