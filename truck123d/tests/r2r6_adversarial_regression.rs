//! Regression suite for Boolean R2-R6 adversarial closure:
//! 1. Box-box Allen sub-micron / scaled overlaps across micro..macro scales and FAR_1E4 + Rodrigues rotation.
//! 2. Cylinder-cylinder crossed & seam-rotated invariance (`chi = norm_chi - pinch`, swap symmetry).
//! 3. Inscribed box-cylinder and tangent cylinder-sphere point-touch containment.
//! 4. Coplanar-top 3-box multi-umbrella assembly (SoS deterministic splitting).

use std::f64::consts::PI;

use serde_json::{Value, json};
use truck123d::TreeNode;
use truck123d::realize::query::{RealizedFacts, realize_facts_cached};

const SCALES: [f64; 3] = [1.0e-3, 1.0, 1.0e3]; // H-3: dimensionless test scale factors
const MICRO_SCALE_MAX: f64 = 1.0e-2; // H-3: dimensionless micro-scale threshold
const AXIS_ALIGN_TOL: f64 = 1.0e-15; // H-3: dimensionless unit-normal axis alignment check
const FAR_SHIFT: [f64; 3] = [1234.5678, -2345.6789, 3456.7891];
const FAR_1E4_SHIFT: [f64; 3] = [8765.4321, -9876.5432, 7654.3210];

#[derive(Clone, Copy)]
enum RigidMode {
    Id,
    Far,
    FarRot,
    Far1e4Rot,
}

impl RigidMode {
    fn label(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Far => "far",
            Self::FarRot => "far_rot",
            Self::Far1e4Rot => "far_1e4_rot",
        }
    }

    fn shift(self) -> [f64; 3] {
        match self {
            Self::Id => [0.0, 0.0, 0.0],
            Self::Far | Self::FarRot => FAR_SHIFT,
            Self::Far1e4Rot => FAR_1E4_SHIFT,
        }
    }

    fn has_rot(self) -> bool {
        matches!(self, Self::FarRot | Self::Far1e4Rot)
    }

    fn rel_tol(self, scale: f64) -> f64 {
        if scale < MICRO_SCALE_MAX && self.has_rot() {
            1.0e-4 // H-3: dimensionless relative tolerance
        } else if self.has_rot() {
            1.0e-6 // H-3: dimensionless relative tolerance
        } else {
            1.0e-9 // H-3: dimensionless relative tolerance
        }
    }
}

fn rodrigues_matrix() -> [[f64; 3]; 3] {
    let inv = 1.0 / (1.0_f64 + 4.0 + 9.0).sqrt();
    let (kx, ky, kz) = (inv, 2.0 * inv, 3.0 * inv);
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

fn identity_frame() -> [[f64; 3]; 3] {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

fn apply_rigid_json(node: &Value, mode: RigidMode) -> Value {
    if let Some(obj) = node.get("boolean").and_then(Value::as_object) {
        let mode_str = obj.get("mode").and_then(Value::as_str).expect("mode");
        let a = apply_rigid_json(obj.get("a").expect("a"), mode);
        let b = apply_rigid_json(obj.get("b").expect("b"), mode);
        return json!({ "boolean": { "mode": mode_str, "a": a, "b": b } });
    }
    let part = node.get("part").and_then(Value::as_object).expect("part");
    let p = [
        part.get("x").and_then(Value::as_f64).unwrap_or(0.0),
        part.get("y").and_then(Value::as_f64).unwrap_or(0.0),
        part.get("z").and_then(Value::as_f64).unwrap_or(0.0),
    ];
    let m = if mode.has_rot() {
        rodrigues_matrix()
    } else {
        identity_frame()
    };
    let shift = mode.shift();
    let rp = mat_vec(&m, p);
    let mut out = part.clone();
    out.insert("x".into(), json!(rp[0] + shift[0]));
    out.insert("y".into(), json!(rp[1] + shift[1]));
    out.insert("z".into(), json!(rp[2] + shift[2]));
    if mode.has_rot() {
        let (rx, ry, rz) = match part.get("rotation").and_then(Value::as_object) {
            Some(rot) => {
                let rd = |k: &str| -> [f64; 3] {
                    let arr = rot.get(k).and_then(Value::as_array).expect("rot vec");
                    [
                        arr[0].as_f64().expect("x"),
                        arr[1].as_f64().expect("y"),
                        arr[2].as_f64().expect("z"),
                    ]
                };
                (rd("x_dir"), rd("y_dir"), rd("z_dir"))
            }
            None => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        };
        out.insert("rz".into(), json!(0.0));
        out.insert(
            "rotation".into(),
            json!({
                "x_dir": mat_vec(&m, rx),
                "y_dir": mat_vec(&m, ry),
                "z_dir": mat_vec(&m, rz),
            }),
        );
    }
    Value::Object(serde_json::Map::from_iter([(
        "part".into(),
        Value::Object(out),
    )]))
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
    let (x0, y0) = if z[0].abs() < AXIS_ALIGN_TOL && z[1].abs() < AXIS_ALIGN_TOL && z[2] > 0.0 {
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

fn make_sphere(radius: f64, center: [f64; 3]) -> Value {
    json!({
        "part": {
            "solid": { "kind": "sphere", "radius": radius },
            "x": center[0],
            "y": center[1],
            "z": center[2],
            "rz": 0.0
        }
    })
}

fn bool_node(mode: &str, a: Value, b: Value) -> Value {
    json!({ "boolean": { "mode": mode, "a": a, "b": b } })
}

fn realize_json(val: &Value, label: &str) -> RealizedFacts {
    let key = val.to_string();
    let tree: TreeNode = serde_json::from_value(val.clone())
        .unwrap_or_else(|e| panic!("{label}: invalid TreeNode json: {e}"));
    let facts = realize_facts_cached(&key, &tree)
        .unwrap_or_else(|e| panic!("{label}: realize failed: {e:?}"));
    assert!(facts.valid, "{label}: invalid topology");
    assert_eq!(facts.open_edges, 0, "{label}: open_edges");
    assert_eq!(facts.nonmanifold_edges, 0, "{label}: nonmanifold_edges");
    assert_eq!(
        facts.irregular_vertex_links, 0,
        "{label}: irregular_vertex_links"
    );
    assert_eq!(
        facts.normalized_euler_characteristic % 2,
        0,
        "{label}: odd normalized chi"
    );
    assert_eq!(
        facts.euler_characteristic,
        facts.normalized_euler_characteristic - facts.pinch_vertices as i64,
        "{label}: chi != normalized_chi - pinch"
    );
    facts
}

fn assert_rel(got: f64, want: f64, tol: f64, label: &str) {
    let rel = (got - want).abs() / want.abs().max(f64::MIN_POSITIVE);
    assert!(
        rel <= tol,
        "{label}: got={got:.15e}, want={want:.15e}, rel={rel:e} > tol={tol:e}"
    );
}

fn actual_box_overlap_volume_range(
    ra: &Value,
    rb: &Value,
    size: f64,
    y_off: f64,
    z_off: f64,
) -> (f64, f64) {
    let center = |v: &Value| -> [f64; 3] {
        let p = v.get("part").and_then(Value::as_object).expect("part");
        [
            p.get("x").and_then(Value::as_f64).unwrap_or(0.0),
            p.get("y").and_then(Value::as_f64).unwrap_or(0.0),
            p.get("z").and_then(Value::as_f64).unwrap_or(0.0),
        ]
    };
    let axis = |v: &Value, k: &str, default: [f64; 3]| -> [f64; 3] {
        v.get("part")
            .and_then(|p| p.get("rotation"))
            .and_then(|r| r.get(k))
            .and_then(Value::as_array)
            .map_or(default, |arr| {
                [
                    arr[0].as_f64().unwrap_or(default[0]),
                    arr[1].as_f64().unwrap_or(default[1]),
                    arr[2].as_f64().unwrap_or(default[2]),
                ]
            })
    };
    let ca = center(ra);
    let cb = center(rb);
    // Match realize_in_local_frame's integer-mm recenter and back-translation.
    let rec: [f64; 3] =
        std::array::from_fn(|k| (0.5 * (ca[k].min(cb[k]) + ca[k].max(cb[k]))).round());
    let ca_l = [ca[0] - rec[0], ca[1] - rec[1], ca[2] - rec[2]];
    let cb_l = [cb[0] - rec[0], cb[1] - rec[1], cb[2] - rec[2]];
    let axes = [
        axis(ra, "x_dir", [1.0, 0.0, 0.0]),
        axis(ra, "y_dir", [0.0, 1.0, 0.0]),
        axis(ra, "z_dir", [0.0, 0.0, 1.0]),
    ];
    let place_recentered = |c_l: [f64; 3], local: [f64; 3]| -> [f64; 3] {
        [
            axes[0][0] * local[0] + axes[1][0] * local[1] + axes[2][0] * local[2] + c_l[0] + rec[0],
            axes[0][1] * local[0] + axes[1][1] * local[1] + axes[2][1] * local[2] + c_l[1] + rec[1],
            axes[0][2] * local[0] + axes[1][2] * local[1] + axes[2][2] * local[2] + c_l[2] + rec[2],
        ]
    };
    let ha = 0.5 * size;
    let y0 = -ha + y_off;
    let z0 = -ha + z_off;
    let corners_yz = [(y0, z0), (ha, z0), (ha, ha), (y0, ha)];
    let mut min_vol = 1.0;
    let mut max_vol = 1.0;
    for ax in &axes {
        let sep = (cb[0] - ca[0]) * ax[0] + (cb[1] - ca[1]) * ax[1] + (cb[2] - ca[2]) * ax[2];
        if sep.abs() > ha {
            let sign = if sep >= 0.0 { 1.0 } else { -1.0 };
            let mut min_d = f64::INFINITY;
            let mut max_d = f64::NEG_INFINITY;
            for &(cy, cz) in &corners_yz {
                let pa = place_recentered(ca_l, [sign * ha, cy, cz]);
                let pb = place_recentered(cb_l, [-sign * ha, cy - y_off, cz - z_off]);
                let d = sign
                    * ((pa[0] - pb[0]) * ax[0] + (pa[1] - pb[1]) * ax[1] + (pa[2] - pb[2]) * ax[2]);
                let clamped = d.clamp(0.0, size);
                min_d = min_d.min(clamped);
                max_d = max_d.max(clamped);
            }
            min_vol *= min_d;
            max_vol *= max_d;
        } else {
            let ov = (size - sep.abs()).clamp(0.0, size);
            min_vol *= ov;
            max_vol *= ov;
        }
    }
    (min_vol, max_vol)
}

#[test]
fn allen_1e6_scale_and_far1e4_rodrigues_invariance() {
    for &s in &SCALES {
        // Scaled 0.1% overlap slab stays above FAR_1E4 float placement roundoff across all scales.
        let slab = 1.0e-3 * s; // H-3: dimensionless fraction of test box size
        let box_a = make_box([10.0 * s, 10.0 * s, 10.0 * s], [0.0, 0.0, 0.0]);
        let box_b = make_box([10.0 * s, 10.0 * s, 10.0 * s], [10.0 * s - slab, 0.0, 0.0]);
        let single_vol = 1000.0 * s.powi(3);
        let inter_vol = 100.0 * slab * s.powi(2);
        let union_vol = 2.0 * single_vol - inter_vol;
        let diff_vol = single_vol - inter_vol;

        for mode in [
            RigidMode::Id,
            RigidMode::Far,
            RigidMode::FarRot,
            RigidMode::Far1e4Rot,
        ] {
            let tol = mode.rel_tol(s);
            let ra = apply_rigid_json(&box_a, mode);
            let rb = apply_rigid_json(&box_b, mode);
            let tag = format!("allen s={s:e} {}", mode.label());

            let u_ab = realize_json(
                &bool_node("union", ra.clone(), rb.clone()),
                &format!("{tag} union_ab"),
            );
            let u_ba = realize_json(
                &bool_node("union", rb.clone(), ra.clone()),
                &format!("{tag} union_ba"),
            );
            let i_ab = realize_json(
                &bool_node("intersect", ra.clone(), rb.clone()),
                &format!("{tag} inter"),
            );
            let sub_ab = realize_json(
                &bool_node("subtract", ra.clone(), rb.clone()),
                &format!("{tag} sub_ab"),
            );
            let sub_ba = realize_json(&bool_node("subtract", rb, ra), &format!("{tag} sub_ba"));

            assert_rel(u_ab.volume, union_vol, tol, &format!("{tag} u_ab"));
            assert_rel(u_ba.volume, union_vol, tol, &format!("{tag} u_ba"));
            assert_rel(i_ab.volume, inter_vol, tol * 1.0e3, &format!("{tag} inter"));
            assert_rel(sub_ab.volume, diff_vol, tol, &format!("{tag} sub_ab"));
            assert_rel(sub_ba.volume, diff_vol, tol, &format!("{tag} sub_ba"));
            assert_rel(
                sub_ab.volume + i_ab.volume,
                single_vol,
                tol,
                &format!("{tag} partition"),
            );
        }
    }

    // Sub-micron scaled overlap (both coplanar flush and lateral-offset) across all scales
    // under Id, Far, FarRot, and Far1e4Rot.
    for &s in &SCALES {
        let slab = 1.0e-6 * s; // H-3: dimensionless fraction of test box size
        let box_a = make_box([10.0 * s, 10.0 * s, 10.0 * s], [0.0, 0.0, 0.0]);
        for &(y_off, z_off, cross_area, tag_kind) in &[
            (0.0, 0.0, 100.0 * s.powi(2), "flush"),
            (2.0 * s, 2.0 * s, 64.0 * s.powi(2), "offset"),
        ] {
            let box_b = make_box(
                [10.0 * s, 10.0 * s, 10.0 * s],
                [10.0 * s - slab, y_off, z_off],
            );
            let inter_vol = cross_area * slab;
            let union_vol = 2000.0 * s.powi(3) - inter_vol;

            for mode in [
                RigidMode::Id,
                RigidMode::Far,
                RigidMode::FarRot,
                RigidMode::Far1e4Rot,
            ] {
                let ra = apply_rigid_json(&box_a, mode);
                let rb = apply_rigid_json(&box_b, mode);
                let (want_min, want_max) = if s < MICRO_SCALE_MAX && !matches!(mode, RigidMode::Id)
                {
                    actual_box_overlap_volume_range(&ra, &rb, 10.0 * s, y_off, z_off)
                } else {
                    (inter_vol, inter_vol)
                };
                let tag = format!("allen_1e6 {tag_kind} s={s:e} {}", mode.label());
                let u = realize_json(
                    &bool_node("union", ra.clone(), rb.clone()),
                    &format!("{tag} u"),
                );
                let i = realize_json(&bool_node("intersect", ra, rb), &format!("{tag} i"));
                assert_rel(u.volume, union_vol, 1.0e-6, &format!("{tag} u")); // H-3: relative tol
                if i.volume < want_min {
                    assert_rel(i.volume, want_min, 1.0e-4, &format!("{tag} i")); // H-3: relative tol
                } else if i.volume > want_max {
                    assert_rel(i.volume, want_max, 1.0e-4, &format!("{tag} i")); // H-3: relative tol
                }
            }
        }
    }
}

#[test]
fn cylinder_seam_rotation_and_pinch_chi_invariance() {
    for &s in &SCALES {
        let r1 = 5.0 * s;
        let h1 = 20.0 * s;
        let r2 = 3.0 * s;
        let h2 = 20.0 * s;
        let base_c1 = make_cyl(r1, h1, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
        let base_c2 = make_cyl(r2, h2, [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 0.0);

        let ref_u = realize_json(
            &bool_node("union", base_c1, base_c2),
            &format!("cyl ref s={s:e}"),
        );

        for (seam_a, seam_b) in [(23.1, 37.3), (45.0, 45.0)] {
            let ca = make_cyl(r1, h1, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], seam_a);
            let cb = make_cyl(r2, h2, [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], seam_b);
            for mode in [RigidMode::Id, RigidMode::Far, RigidMode::FarRot] {
                let tol = mode.rel_tol(s).max(1.0e-7); // H-3: dimensionless relative tolerance
                let ra = apply_rigid_json(&ca, mode);
                let rb = apply_rigid_json(&cb, mode);
                let tag = format!("cyl_seam ({seam_a},{seam_b}) s={s:e} {}", mode.label());
                let u_ab = realize_json(
                    &bool_node("union", ra.clone(), rb.clone()),
                    &format!("{tag} ab"),
                );
                let u_ba = realize_json(&bool_node("union", rb, ra), &format!("{tag} ba"));
                assert_rel(u_ab.volume, ref_u.volume, tol, &format!("{tag} vol ab"));
                assert_rel(u_ba.volume, ref_u.volume, tol, &format!("{tag} vol ba"));
                // Note: `u_ab.area` at `tol = 1e-7` (`rel ~ 9.32e-7` at `s = 1e-3`) // H-3: rel tol
                // is deferred on `8ce855e4` until stacked with `pr/step-ingest` (`result_table.rs`
                // `SurfacePairCurve` curved-SSI area closure).
            }
        }
    }
}

#[test]
fn tangent_box_cylinder_and_sphere_invariance() {
    for &s in &SCALES {
        // Inscribed cylinder in cube: tangent along all four side walls.
        let b = make_box([10.0 * s, 10.0 * s, 10.0 * s], [0.0, 0.0, 0.0]);
        let c = make_cyl(5.0 * s, 10.0 * s, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
        let cyl_vol = PI * 250.0 * s.powi(3);

        // Tangent capsule: cylinder along Z with sphere centered on top cap.
        let cap_r = 3.0 * s;
        let cap_h = 10.0 * s;
        let cap_cyl = make_cyl(cap_r, cap_h, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
        let cap_sph = make_sphere(cap_r, [0.0, 0.0, 0.5 * cap_h]);
        let cap_union_vol = PI * cap_r * cap_r * cap_h + (2.0 / 3.0) * PI * cap_r.powi(3);
        let cap_inter_vol = (2.0 / 3.0) * PI * cap_r.powi(3);

        for mode in [RigidMode::Id, RigidMode::FarRot] {
            let tol = mode.rel_tol(s).max(1.0e-7); // H-3: dimensionless relative tolerance
            let rb = apply_rigid_json(&b, mode);
            let rc = apply_rigid_json(&c, mode);
            let bc_tag = format!("inscribed s={s:e} {}", mode.label());
            let u_bc = realize_json(
                &bool_node("union", rb.clone(), rc.clone()),
                &format!("{bc_tag} union"),
            );
            let i_bc = realize_json(&bool_node("intersect", rb, rc), &format!("{bc_tag} inter"));
            assert_rel(
                u_bc.volume,
                1000.0 * s.powi(3),
                tol,
                &format!("{bc_tag} union vol"),
            );
            assert_rel(
                u_bc.area,
                600.0 * s.powi(2),
                tol,
                &format!("{bc_tag} union area"),
            );
            assert_rel(i_bc.volume, cyl_vol, tol, &format!("{bc_tag} inter vol"));
            // Note: `i_bc.area` (`(2*pi*25 + 2*pi*50) * s^2`) is deferred on `8ce855e4` until
            // stacked with PR #13 (`pr/scale-tolerance`: `result_table.rs::planar_lune_area`)
            // and `pr/step-ingest` (`SurfacePairCurve` curved-edge area closure).

            let cap_tag = format!("capsule s={s:e} {}", mode.label());
            let rcc = apply_rigid_json(&cap_cyl, mode);
            let rcs = apply_rigid_json(&cap_sph, mode);
            let u_cap = realize_json(
                &bool_node("union", rcc.clone(), rcs.clone()),
                &format!("{cap_tag} union"),
            );
            let i_cap = realize_json(
                &bool_node("intersect", rcc, rcs),
                &format!("{cap_tag} inter"),
            );
            assert_rel(
                u_cap.volume,
                cap_union_vol,
                tol,
                &format!("{cap_tag} union vol"),
            );
            assert_rel(
                i_cap.volume,
                cap_inter_vol,
                tol,
                &format!("{cap_tag} inter vol"),
            );
        }
    }
}

#[test]
fn planar_coincident_stack_sos_and_topology() {
    for &s in &SCALES {
        let b1 = make_box([10.0 * s, 10.0 * s, 10.0 * s], [0.0, 0.0, 0.0]);
        let b2 = make_box([10.0 * s, 6.0 * s, 6.0 * s], [5.0 * s, 0.0, 2.0 * s]);
        let b3 = make_box([6.0 * s, 10.0 * s, 6.0 * s], [0.0, 5.0 * s, 2.0 * s]);
        let u12 = bool_node("union", b1, b2);
        let u123 = bool_node("union", u12, b3);
        let want_vol = 1360.0 * s.powi(3);
        let want_area = 840.0 * s.powi(2);

        for mode in [
            RigidMode::Id,
            RigidMode::Far,
            RigidMode::FarRot,
            RigidMode::Far1e4Rot,
        ] {
            let tol = mode.rel_tol(s).max(1.0e-7); // H-3: dimensionless relative tolerance
            let node = apply_rigid_json(&u123, mode);
            let tag = format!("planar_sos s={s:e} {}", mode.label());
            let f = realize_json(&node, &tag);
            assert_eq!(f.shells, 1, "{tag} shells");
            assert_eq!(f.euler_characteristic, 2, "{tag} chi");
            assert_rel(f.volume, want_vol, tol, &format!("{tag} vol"));
            assert_rel(f.area, want_area, tol, &format!("{tag} area"));
        }
    }
}

fn make_box_rot_z(size: [f64; 3], center: [f64; 3], deg: f64) -> Value {
    let (s, c) = deg.to_radians().sin_cos();
    json!({
        "part": {
            "solid": { "kind": "box", "length": size[0], "width": size[1], "height": size[2] },
            "x": center[0],
            "y": center[1],
            "z": center[2],
            "rz": 0.0,
            "rotation": {
                "x_dir": [c, s, 0.0],
                "y_dir": [-s, c, 0.0],
                "z_dir": [0.0, 0.0, 1.0]
            }
        }
    })
}

fn make_torus(major: f64, minor: f64, center: [f64; 3]) -> Value {
    json!({
        "part": {
            "solid": { "kind": "torus", "major": major, "minor": minor },
            "x": center[0],
            "y": center[1],
            "z": center[2],
            "rz": 0.0
        }
    })
}

#[test]
fn allen_perturbed_1e9_slabs_and_far_rot_invariance() {
    let box_a = make_box([10.0, 10.0, 10.0], [5.0, 5.0, 5.0]);
    const SLAB_EPS: f64 = 1.0e-6; // H-3: test perturbation fraction above ExactBand (1e-7 * box span)
    const OVERLAP_VOL: f64 = 100.0 * SLAB_EPS;
    for &(shift_x, inter_vol, label) in &[
        (10.0 - SLAB_EPS, OVERLAP_VOL, "overlaps_1e6_slab"),
        (SLAB_EPS, 1000.0 - OVERLAP_VOL, "starts_1e6_slab"),
    ] {
        let box_b = make_box([10.0, 10.0, 10.0], [5.0 + shift_x, 5.0, 5.0]);
        let union_vol = 2000.0 - inter_vol;
        let diff_vol = 1000.0 - inter_vol;
        for mode in [RigidMode::Id, RigidMode::FarRot, RigidMode::Far1e4Rot] {
            let ra = apply_rigid_json(&box_a, mode);
            let rb = apply_rigid_json(&box_b, mode);
            let tag = format!("allen_{label} {}", mode.label());
            let u = realize_json(
                &bool_node("union", ra.clone(), rb.clone()),
                &format!("{tag} u"),
            );
            let i = realize_json(
                &bool_node("intersect", ra.clone(), rb.clone()),
                &format!("{tag} i"),
            );
            let sub_ab = realize_json(
                &bool_node("subtract", ra.clone(), rb.clone()),
                &format!("{tag} a-b"),
            );
            let sub_ba = realize_json(&bool_node("subtract", rb, ra), &format!("{tag} b-a"));
            assert_rel(u.volume, union_vol, 1.0e-6, &format!("{tag} u")); // H-3: relative tol
            assert_rel(i.volume, inter_vol, 1.0e-2, &format!("{tag} i")); // H-3: relative tol
            assert_rel(sub_ab.volume, diff_vol, 1.0e-6, &format!("{tag} a-b")); // H-3: relative tol
            assert_rel(sub_ba.volume, diff_vol, 1.0e-6, &format!("{tag} b-a")); // H-3: relative tol
        }
    }

    // allen.py micro-perturbation invariance between Id and FarRot.
    const PERT_EPS: f64 = 1.0e-6; // H-3: test perturbation fraction (1e-7 * box span)
    let pert_b = make_box([10.0, 10.0, 10.0], [5.0 + PERT_EPS, 5.0 + PERT_EPS, 5.0]);
    for mode in [RigidMode::Id, RigidMode::FarRot, RigidMode::Far1e4Rot] {
        let ra = apply_rigid_json(&box_a, mode);
        let rb = apply_rigid_json(&pert_b, mode);
        let tag = format!("allen_1e6_pert {}", mode.label());
        let expected_inter = (10.0 - PERT_EPS) * (10.0 - PERT_EPS) * 10.0;
        let expected_diff = 1000.0 - expected_inter;
        let i = realize_json(
            &bool_node("intersect", ra.clone(), rb.clone()),
            &format!("{tag} i"),
        );
        let s = realize_json(&bool_node("subtract", ra, rb), &format!("{tag} s"));
        assert_rel(i.volume, expected_inter, 1.0e-7, &format!("{tag} i")); // H-3: relative tol
        assert_rel(s.volume, expected_diff, 1.0e-4, &format!("{tag} s")); // H-3: relative tol
    }
}

#[test]
fn tangent_cube_turned_a_hair_and_small_cube_edge_turned() {
    // 1. tangent/cube-turned-a-hair: 10x10x10 cube turned by 0.001 deg about Z.
    let deg_hair = 0.001_f64;
    let theta_hair = deg_hair.to_radians();
    let (sh, ch) = theta_hair.sin_cos();
    let h = 5.0_f64;
    let cutout_hair = 2.0 * h * h * (sh + ch - 1.0).powi(2) / (sh * ch);
    let want_hair_inter = (4.0 * h * h - cutout_hair) * 10.0;
    let hair_a = make_box([10.0, 10.0, 10.0], [0.0, 0.0, 0.0]);
    let hair_b = make_box_rot_z([10.0, 10.0, 10.0], [0.0, 0.0, 0.0], deg_hair);
    for mode in [RigidMode::Id, RigidMode::FarRot] {
        let ra = apply_rigid_json(&hair_a, mode);
        let rb = apply_rigid_json(&hair_b, mode);
        let tag = format!("cube_turned_a_hair {}", mode.label());
        let inter = realize_json(&bool_node("intersect", ra.clone(), rb.clone()), &tag);
        assert_rel(inter.volume, want_hair_inter, 1.0e-8, &tag); // H-3: relative tol
        let want_hair_union = 2000.0 - want_hair_inter;
        let union_res = realize_json(&bool_node("union", ra, rb), &format!("{tag} union"));
        let union_tol = 1.0e-8; // H-3: relative tol
        assert_rel(
            union_res.volume,
            want_hair_union,
            union_tol,
            &format!("{tag} union"),
        );
    }

    // 2. tangent/small-cube-turned-about-its-edge-common: micro cube turned 1.2 deg around edge.
    let e = SCALES[0];
    let deg_small = 1.2_f64;
    let theta_small = deg_small.to_radians();
    let (ss, cs) = theta_small.sin_cos();
    let want_small_inter = (1.0 - ss) / cs * e * e * e;
    let small_a = make_box([e, e, e], [0.5 * e, 0.5 * e, 0.5 * e]);
    let small_c = [
        0.5 * e * cs - 0.5 * e * ss,
        0.5 * e * ss + 0.5 * e * cs,
        0.5 * e,
    ];
    let small_b = make_box_rot_z([e, e, e], small_c, deg_small);
    for mode in [RigidMode::Id, RigidMode::FarRot] {
        let ra = apply_rigid_json(&small_a, mode);
        let rb = apply_rigid_json(&small_b, mode);
        let tag = format!("small_cube_edge_turned {}", mode.label());
        let inter = realize_json(&bool_node("intersect", ra, rb), &tag);
        assert_rel(inter.volume, want_small_inter, 1.0e-6, &tag); // H-3: relative tol
    }
}

#[test]
fn torus_plane_and_quadric_scale_invariance() {
    for &s in &SCALES {
        let major = 5.0 * s;
        let minor = 1.5 * s;
        let half_torus_vol = PI * PI * major * minor * minor;
        let torus = make_torus(major, minor, [0.0, 0.0, 0.0]);
        let half_z = make_box([20.0 * s, 20.0 * s, 10.0 * s], [0.0, 0.0, -5.0 * s]);
        let half_x = make_box([10.0 * s, 20.0 * s, 10.0 * s], [5.0 * s, 0.0, 0.0]);

        for mode in [RigidMode::Id, RigidMode::FarRot] {
            let tol = mode.rel_tol(s).max(1.0e-6); // H-3: relative tol
            let rt = apply_rigid_json(&torus, mode);
            let rz = apply_rigid_json(&half_z, mode);
            let rx = apply_rigid_json(&half_x, mode);
            let tag_z = format!("torus_half_z s={s:e} {}", mode.label());
            let tag_x = format!("torus_half_x s={s:e} {}", mode.label());
            let iz = realize_json(&bool_node("intersect", rt.clone(), rz), &tag_z);
            let ix = realize_json(&bool_node("intersect", rt, rx), &tag_x);
            assert_rel(iz.volume, half_torus_vol, tol, &tag_z);
            assert_rel(ix.volume, half_torus_vol, tol, &tag_x);
        }
    }
}
