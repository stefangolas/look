//! Deterministic GLB/STL watertightness integration tests covering far-translated
//! (`1e6`), large-scale (`1e4`), hairline-turned (`cube-turned-a-hair`), and
//! boolean shared-edge/face solids.

use std::collections::BTreeMap;

use truck123d::bd_bridge::TreeNode;
use truck123d::glb_emit::GlbMesh;
use truck123d::realize::query::{
    realized_to_glb_mesh_with_tol, write_solid_set_glb_with_deflection,
};
use truck123d::realize::{realize_tree, solid_set_facts, write_solid_set_glb};

const MESH_VOLUME_REL_TOL: f64 = 2.0e-2; // H-3: dimensionless relative mesh volume tolerance

fn bbox_diag(bbox: [[f64; 3]; 2]) -> f64 {
    const MIN_QUANT_DIAG: f64 = 1.0e-12; // H-3: STL quant_scale floor matching run.py
    let dx = bbox[1][0] - bbox[0][0];
    let dy = bbox[1][1] - bbox[0][1];
    let dz = bbox[1][2] - bbox[0][2];
    let d = (dx * dx + dy * dy + dz * dz).sqrt();
    if d.is_finite() && d > MIN_QUANT_DIAG {
        d
    } else {
        1.0
    }
}

fn scale_aware_deflection(diag: f64) -> f64 {
    (5.0e-4 * diag).clamp(1.0e-7, 0.02) // H-3: scale-aware deflection matching run.py
}

fn round6(val: f64) -> i64 {
    (val * 1.0e6).round() as i64
}

fn check_tris_closed_only(tris: &[[[f32; 3]; 3]], quant_scale: f64, label: &str) {
    check_tris_closed_and_volume_impl(tris, quant_scale, None, label);
}

fn check_tris_closed_and_volume_impl(
    tris: &[[[f32; 3]; 3]],
    quant_scale: f64,
    exact_volume: Option<f64>,
    label: &str,
) {
    assert!(!tris.is_empty(), "{label}: zero triangles");
    let mut f32_ids: BTreeMap<[u32; 3], usize> = BTreeMap::new();
    let mut f32_edges: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut stl_edges: BTreeMap<([i64; 3], [i64; 3]), usize> = BTreeMap::new();
    let mut f32_degen = 0usize;
    let mut stl_degen = 0usize;

    let anchor = tris[0][0].map(f64::from);
    let mut vol6 = 0.0_f64;

    for tri in tris {
        let mut uids = [0usize; 3];
        let mut qpts = [[0i64; 3]; 3];
        let mut fpts = [[0.0_f64; 3]; 3];
        for (slot, &p) in tri.iter().enumerate() {
            let bits = [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()];
            let uid = match f32_ids.get(&bits) {
                Some(&id) => id,
                None => {
                    let id = f32_ids.len();
                    f32_ids.insert(bits, id);
                    id
                }
            };
            uids[slot] = uid;
            let pf = [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])];
            qpts[slot] = [
                round6(pf[0] / quant_scale),
                round6(pf[1] / quant_scale),
                round6(pf[2] / quant_scale),
            ];
            fpts[slot] = [pf[0] - anchor[0], pf[1] - anchor[1], pf[2] - anchor[2]];
        }
        if uids[0] == uids[1] || uids[1] == uids[2] || uids[2] == uids[0] {
            f32_degen += 1;
        }
        if qpts[0] == qpts[1] || qpts[1] == qpts[2] || qpts[2] == qpts[0] {
            stl_degen += 1;
        }
        *f32_edges.entry((uids[0], uids[1])).or_insert(0) += 1;
        *f32_edges.entry((uids[1], uids[2])).or_insert(0) += 1;
        *f32_edges.entry((uids[2], uids[0])).or_insert(0) += 1;

        *stl_edges.entry((qpts[0], qpts[1])).or_insert(0) += 1;
        *stl_edges.entry((qpts[1], qpts[2])).or_insert(0) += 1;
        *stl_edges.entry((qpts[2], qpts[0])).or_insert(0) += 1;

        let [a, b, c] = fpts;
        vol6 += a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0]);
    }

    assert_eq!(f32_degen, 0, "{label}: degenerate world-f32 triangles");
    assert_eq!(stl_degen, 0, "{label}: degenerate STL-quantized triangles");
    let f32_closed = f32_edges
        .iter()
        .all(|(&(u, v), &cnt)| cnt == 1 && f32_edges.get(&(v, u)) == Some(&1));
    assert!(
        f32_closed,
        "{label}: world-f32 GLB edges not closed manifold"
    );
    let stl_closed = stl_edges
        .iter()
        .all(|(&(u, v), &cnt)| cnt == 1 && stl_edges.get(&(v, u)) == Some(&1));
    assert!(
        stl_closed,
        "{label}: STL-quantized edges not closed manifold"
    );

    if let Some(exact_vol) = exact_volume {
        let mesh_vol = (vol6 / 6.0).abs();
        let rel_err = (mesh_vol - exact_vol).abs() / exact_vol.abs().max(1.0e-12); // H-3: relative error guard
        assert!(
            rel_err <= MESH_VOLUME_REL_TOL,
            "{label}: mesh_vol={mesh_vol} vs exact={exact_vol} (rel_err={rel_err:.6e})"
        );
    }
}

fn check_tris_closed_and_volume(
    tris: &[[[f32; 3]; 3]],
    quant_scale: f64,
    exact_volume: f64,
    label: &str,
) {
    check_tris_closed_and_volume_impl(tris, quant_scale, Some(exact_volume), label);
}

fn glb_mesh_world_tris(mesh: &GlbMesh) -> Vec<[[f32; 3]; 3]> {
    mesh.indices
        .chunks_exact(3)
        .map(|tri| {
            [0, 1, 2].map(|slot| {
                let k = tri[slot] as usize * 3;
                [
                    mesh.positions[k],
                    mesh.positions[k + 1],
                    mesh.positions[k + 2],
                ]
            })
        })
        .collect()
}

fn parse_glb_file_world_tris(bytes: &[u8]) -> Vec<[[f32; 3]; 3]> {
    assert!(bytes.len() >= 12);
    let total_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    assert!(total_len <= bytes.len());
    let mut offset = 12usize;
    let mut gltf: serde_json::Value = serde_json::Value::Null;
    let mut bin: &[u8] = &[];
    while offset + 8 <= total_len {
        let chunk_len = u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let chunk_type = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]);
        offset += 8;
        let chunk = &bytes[offset..offset + chunk_len];
        offset += chunk_len;
        if chunk_type == 0x4e4f_534a {
            gltf = serde_json::from_slice(chunk).expect("valid gltf json");
        } else if chunk_type == 0x004e_4942 {
            bin = chunk;
        }
    }
    let buffer_views = gltf["bufferViews"].as_array().expect("bufferViews");
    let accessors = gltf["accessors"].as_array().expect("accessors");
    let meshes = gltf["meshes"].as_array().expect("meshes");
    let nodes = gltf["nodes"].as_array().expect("nodes");

    let mut tris = Vec::new();
    for node in nodes {
        let Some(mesh_idx) = node.get("mesh").and_then(|v| v.as_u64()) else {
            continue;
        };
        let mut mat = [
            1.0_f64, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        if let Some(arr) = node.get("matrix").and_then(|v| v.as_array()) {
            for (i, v) in arr.iter().take(16).enumerate() {
                mat[i] = v.as_f64().expect("matrix float");
            }
        }
        let prim = &meshes[mesh_idx as usize]["primitives"][0];
        let pos_acc =
            &accessors[prim["attributes"]["POSITION"].as_u64().expect("pos acc") as usize];
        let pos_bv = &buffer_views[pos_acc["bufferView"].as_u64().expect("pos bv") as usize];
        let pos_off = pos_bv["byteOffset"].as_u64().unwrap_or(0) as usize
            + pos_acc["byteOffset"].as_u64().unwrap_or(0) as usize;
        let pos_count = pos_acc["count"].as_u64().expect("pos count") as usize;
        let mut world_pts = Vec::with_capacity(pos_count);
        for i in 0..pos_count {
            let p_off = pos_off + i * 12;
            let lx = f64::from(f32::from_le_bytes([
                bin[p_off],
                bin[p_off + 1],
                bin[p_off + 2],
                bin[p_off + 3],
            ]));
            let ly = f64::from(f32::from_le_bytes([
                bin[p_off + 4],
                bin[p_off + 5],
                bin[p_off + 6],
                bin[p_off + 7],
            ]));
            let lz = f64::from(f32::from_le_bytes([
                bin[p_off + 8],
                bin[p_off + 9],
                bin[p_off + 10],
                bin[p_off + 11],
            ]));
            world_pts.push([
                (mat[0] * lx + mat[4] * ly + mat[8] * lz + mat[12]) as f32,
                (mat[1] * lx + mat[5] * ly + mat[9] * lz + mat[13]) as f32,
                (mat[2] * lx + mat[6] * ly + mat[10] * lz + mat[14]) as f32,
            ]);
        }
        let idx_acc = &accessors[prim["indices"].as_u64().expect("idx acc") as usize];
        let idx_bv = &buffer_views[idx_acc["bufferView"].as_u64().expect("idx bv") as usize];
        let idx_off = idx_bv["byteOffset"].as_u64().unwrap_or(0) as usize
            + idx_acc["byteOffset"].as_u64().unwrap_or(0) as usize;
        let idx_count = idx_acc["count"].as_u64().expect("idx count") as usize;
        for i in (0..idx_count).step_by(3) {
            let mut tri = [[0.0_f32; 3]; 3];
            for (slot, dst) in tri.iter_mut().enumerate() {
                let o = idx_off + (i + slot) * 4;
                let idx = u32::from_le_bytes([bin[o], bin[o + 1], bin[o + 2], bin[o + 3]]) as usize;
                *dst = world_pts[idx];
            }
            tris.push(tri);
        }
    }
    tris
}

fn assert_case_watertight(label: &str, tree_json: &str) {
    let tree: TreeNode = serde_json::from_str(tree_json).expect("valid tree json");
    let set = realize_tree(&tree).expect("tree realizes");
    let facts = solid_set_facts(&set);
    assert!(facts.valid, "{label}: facts not valid");
    assert!(
        set.members()
            .iter()
            .all(|m| m.realized().result_table().is_some()),
        "{label}: expected exact surface facts"
    );
    let diag = bbox_diag(facts.bbox);
    let deflection = scale_aware_deflection(diag);

    let (mesh, _) = realized_to_glb_mesh_with_tol(set.members()[0].realized(), Some(deflection))
        .expect("glb mesh");
    let direct_tris = glb_mesh_world_tris(&mesh);
    check_tris_closed_and_volume(
        &direct_tris,
        diag,
        facts.volume,
        &format!("{label} (direct)"),
    );

    let tmp_path = std::env::temp_dir().join(format!("glb_watertight_{label}.glb"));
    let tmp_str = tmp_path.to_str().expect("utf8 path");
    write_solid_set_glb_with_deflection(&set, tmp_str, &tree, deflection)
        .expect("write_solid_set_glb_with_deflection");
    let bytes = std::fs::read(&tmp_path).expect("read glb");
    let _ = std::fs::remove_file(&tmp_path);
    let file_tris = parse_glb_file_world_tris(&bytes);
    check_tris_closed_and_volume(&file_tris, diag, facts.volume, &format!("{label} (glb)"));

    let unrefined_path = std::env::temp_dir().join(format!("glb_watertight_unrefined_{label}.glb"));
    let unrefined_str = unrefined_path.to_str().expect("utf8 path");
    write_solid_set_glb(&set, unrefined_str).expect("write_solid_set_glb");
    let unrefined_bytes = std::fs::read(&unrefined_path).expect("read unrefined glb");
    let _ = std::fs::remove_file(&unrefined_path);
    let unrefined_tris = parse_glb_file_world_tris(&unrefined_bytes);
    check_tris_closed_only(&unrefined_tris, diag, &format!("{label} (unrefined glb)"));
}

#[test]
fn far_1e6_balls_united_is_watertight() {
    let json = r#"{
        "boolean": {
            "mode": "union",
            "a": {"part": {"solid": {"kind": "sphere", "radius": 5.0}, "x": 600000.0, "y": -800000.0, "z": 0.0}},
            "b": {"part": {"solid": {"kind": "sphere", "radius": 4.0}, "x": 600002.0, "y": -799997.0, "z": 6.0}}
        }
    }"#;
    assert_case_watertight("far_1e6_balls_united", json);
}

#[test]
fn far_1e6_cylinders_crossed_is_watertight() {
    let inv1 = 1.0 / (4.0_f64 + 9.0 + 36.0).sqrt();
    let (z1x, z1y, z1z) = (2.0 * inv1, 3.0 * inv1, 6.0 * inv1);
    let (x1x, x1y, x1z) = (3.0 * inv1, -6.0 * inv1, 2.0 * inv1);
    let (y1x, y1y, y1z) = (
        z1y * x1z - z1z * x1y,
        z1z * x1x - z1x * x1z,
        z1x * x1y - z1y * x1x,
    );
    let (z2x, z2y, z2z) = (x1x, x1y, x1z);
    let (x2x, x2y, x2z) = (y1x, y1y, y1z);
    let (y2x, y2y, y2z) = (z1x, z1y, z1z);
    let json = format!(
        r#"{{
            "boolean": {{
                "mode": "intersect",
                "a": {{"part": {{"solid": {{"kind": "cylinder", "radius": 3.0, "height": 20.0, "axis": "z"}}, "x": 600000.0, "y": -800000.0, "z": 0.0, "rotation": {{"x_dir": [{x1x}, {x1y}, {x1z}], "y_dir": [{y1x}, {y1y}, {y1z}], "z_dir": [{z1x}, {z1y}, {z1z}]}}}}}},
                "b": {{"part": {{"solid": {{"kind": "cylinder", "radius": 3.0, "height": 20.0, "axis": "z"}}, "x": 600000.0, "y": -800000.0, "z": 0.0, "rotation": {{"x_dir": [{x2x}, {x2y}, {x2z}], "y_dir": [{y2x}, {y2y}, {y2z}], "z_dir": [{z2x}, {z2y}, {z2z}]}}}}}}
            }}
        }}"#
    );
    assert_case_watertight("far_1e6_cylinders_crossed", &json);
}

#[test]
fn scale_1e4_villarceau_half_torus_is_watertight() {
    let inv = 1.0 / 5.0_f64;
    let (nx, ny, nz) = (-3.0 * inv, 0.0, 4.0 * inv);
    let (ex, ey, ez) = (0.0, 1.0, 0.0);
    let (fx, fy, fz) = (ny * ez - nz * ey, nz * ex - nx * ez, nx * ey - ny * ex);
    let (cx, cy, cz) = (250000.0 * nx, 250000.0 * ny, 250000.0 * nz);
    let json = format!(
        r#"{{
            "boolean": {{
                "mode": "subtract",
                "a": {{"part": {{"solid": {{"kind": "torus", "major": 50000.0, "minor": 30000.0}}, "x": 0.0, "y": 0.0, "z": 0.0, "rz": 45.0}}}},
                "b": {{"part": {{"solid": {{"kind": "box", "length": 500000.0, "width": 500000.0, "height": 500000.0}}, "x": {cx}, "y": {cy}, "z": {cz}, "rotation": {{"x_dir": [{fx}, {fy}, {fz}], "y_dir": [{ex}, {ey}, {ez}], "z_dir": [{nx}, {ny}, {nz}]}}}}}}
            }}
        }}"#
    );
    assert_case_watertight("scale_1e4_villarceau_half_torus", &json);
}

#[test]
fn tangent_cube_turned_a_hair_is_watertight() {
    let json = r#"{
        "boolean": {
            "mode": "union",
            "a": {"part": {"solid": {"kind": "box", "length": 10.0, "width": 10.0, "height": 10.0}, "x": 0.0, "y": 0.0, "z": 5.0}},
            "b": {"part": {"solid": {"kind": "box", "length": 10.0, "width": 10.0, "height": 10.0}, "x": 0.0, "y": 0.0, "z": 5.0, "rz": 0.001}}
        }
    }"#;
    assert_case_watertight("tangent_cube_turned_a_hair", json);
}

#[test]
fn boolean_boxes_sharing_part_of_a_face_is_watertight() {
    let json = r#"{
        "boolean": {
            "mode": "union",
            "a": {"part": {"solid": {"kind": "box", "length": 10.0, "width": 10.0, "height": 10.0}, "x": 5.0, "y": 5.0, "z": 5.0}},
            "b": {"part": {"solid": {"kind": "box", "length": 10.0, "width": 10.0, "height": 10.0}, "x": 10.0, "y": 5.0, "z": 15.0}}
        }
    }"#;
    assert_case_watertight("boolean_boxes_sharing_part_of_a_face", json);
}

#[test]
fn boolean_half_cylinder_boss_tangent_is_watertight() {
    let json = r#"{
        "boolean": {
            "mode": "union",
            "a": {"part": {"solid": {"kind": "box", "length": 10.0, "width": 10.0, "height": 10.0}, "x": 5.0, "y": 5.0, "z": 5.0}},
            "b": {"part": {"solid": {"kind": "cylinder", "radius": 5.0, "height": 10.0, "axis": "z"}, "x": 10.0, "y": 5.0, "z": 5.0}}
        }
    }"#;
    assert_case_watertight("boolean_half_cylinder_boss_tangent", json);
}

#[test]
fn boolean_drilled_plate_is_watertight() {
    let mut node = r#"{"part":{"solid":{"kind":"box","length":100.0,"width":20.0,"height":10.0},"x":50.0,"y":10.0,"z":5.0}}"#.to_string();
    for k in 1..=9 {
        let cx = 10.0 * (k as f64);
        node = format!(
            r#"{{"boolean":{{"mode":"subtract","a":{node},"b":{{"part":{{"solid":{{"kind":"cylinder","radius":2.0,"height":12.0,"axis":"z"}},"x":{cx},"y":10.0,"z":5.0}}}}}}}}"#
        );
    }
    assert_case_watertight("boolean_drilled_plate", &node);
}

#[test]
fn boolean_cross_drilled_cube_is_watertight() {
    let mut node = r#"{"part":{"solid":{"kind":"box","length":30.0,"width":30.0,"height":30.0},"x":15.0,"y":15.0,"z":15.0}}"#.to_string();
    let coords = [7.5_f64, 15.0, 22.5];
    for y in coords {
        node = format!(
            r#"{{"boolean":{{"mode":"subtract","a":{node},"b":{{"part":{{"solid":{{"kind":"cylinder","radius":2.5,"height":34.0,"axis":"x"}},"x":15.0,"y":{y},"z":15.0}}}}}}}}"#
        );
    }
    for x in coords {
        node = format!(
            r#"{{"boolean":{{"mode":"subtract","a":{node},"b":{{"part":{{"solid":{{"kind":"cylinder","radius":2.5,"height":34.0,"axis":"y"}},"x":{x},"y":15.0,"z":15.0}}}}}}}}"#
        );
    }
    for x in coords {
        for y in coords {
            node = format!(
                r#"{{"boolean":{{"mode":"subtract","a":{node},"b":{{"part":{{"solid":{{"kind":"cylinder","radius":2.5,"height":34.0,"axis":"z"}},"x":{x},"y":{y},"z":15.0}}}}}}}}"#
            );
        }
    }
    assert_case_watertight("boolean_cross_drilled_cube", &node);
}
