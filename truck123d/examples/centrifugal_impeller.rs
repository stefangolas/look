//! Centrifugal compressor impeller with C3 variable-radius root fillets.
//!
//! Builds a 12-blade centrifugal impeller (6 full backswept twisted blades +
//! 6 mid-chord splitter blades) on a doubly-curved quarter-torus meridional
//! hub, solves all 24 variable-radius root fillets (pressure and suction sides
//! of every blade) directly with C0 [`SurfaceDag`] + C3
//! [`build_variable_radius_canal`], verifies contact/rolling-sphere/envelope
//! invariants, and exports a multi-material binary `.glb` ready to render with
//! `look`.
//!
//! Usage:
//! ```console
//! cargo run --profile quick --locked -p truck123d --example centrifugal_impeller -- impeller.glb
//! look impeller.glb --views front,right,top,iso --atlas 2 --resolution 512x512 --output impeller.png --json
//! ```

use std::env;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;
use truck_shapeops::boolean::blend_curved::procedural::{
    VariableCanalSection, build_variable_radius_canal,
};
use truck_shapeops::boolean::nary::RationalNet;
use truck_shapeops::boolean::proc_geom::{AnalyticSurface, SurfaceDag, SurfaceId};

// ---------------------------------------------------------------------------
// Impeller dimensions (mm)
// ---------------------------------------------------------------------------

const HUB_R_MAJ: f64 = 38.0;
const HUB_R_MIN: f64 = 28.0;
const HUB_Z_CENTER: f64 = 28.0;
const BORE_RADIUS: f64 = 5.0;
const BACKPLATE_Z: f64 = -4.5;
const NUM_FULL_BLADES: usize = 6;

// ---------------------------------------------------------------------------
// Small vector & Bézier helpers
// ---------------------------------------------------------------------------

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

fn normalize(a: [f64; 3]) -> [f64; 3] {
    let n = norm(a);
    if n > 1.0e-15 {
        [a[0] / n, a[1] / n, a[2] / n]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn bezier_interp_4(q: [[f64; 3]; 4]) -> [[f64; 3]; 4] {
    let mut p1 = [0.0; 3];
    let mut p2 = [0.0; 3];
    for k in 0..3 {
        p1[k] = (-5.0 * q[0][k] + 18.0 * q[1][k] - 9.0 * q[2][k] + 2.0 * q[3][k]) / 6.0;
        p2[k] = (2.0 * q[0][k] - 9.0 * q[1][k] + 18.0 * q[2][k] - 5.0 * q[3][k]) / 6.0;
    }
    [q[0], p1, p2, q[3]]
}

fn bicubic_net_from_sampler(sample: impl Fn(f64, f64) -> [f64; 3]) -> Arc<RationalNet> {
    let nodes = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
    let mut rows = [[[0.0; 3]; 4]; 4];
    for (j, &v) in nodes.iter().enumerate() {
        rows[j] = bezier_interp_4([
            sample(nodes[0], v),
            sample(nodes[1], v),
            sample(nodes[2], v),
            sample(nodes[3], v),
        ]);
    }
    let mut ctrl = [[0.0; 3]; 16];
    for i in 0..4 {
        let b = bezier_interp_4([rows[0][i], rows[1][i], rows[2][i], rows[3][i]]);
        for j in 0..4 {
            ctrl[i + 4 * j] = b[j];
        }
    }
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let loop_uv = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    Arc::new(
        RationalNet::from_parts(
            3,
            3,
            knots.clone(),
            knots,
            ctrl.to_vec(),
            vec![1.0; 16],
            loop_uv,
        )
        .expect("valid bicubic blade net"),
    )
}

/// Evaluates one point on a backswept, twisted centrifugal impeller blade
/// surface (`side = -1.0` suction, `+1.0` pressure).
fn blade_point(u_start: f64, u_end: f64, theta0: f64, side: f64, u: f64, v: f64) -> [f64; 3] {
    let s_mer = u_start + (u_end - u_start) * u;
    let phi = PI + 0.06 + (FRAC_PI_2 - 0.08) * s_mer;
    let (sp, cp) = phi.sin_cos();
    let rho_hub = HUB_R_MAJ + HUB_R_MIN * cp;
    let z_hub = HUB_Z_CENTER + HUB_R_MIN * sp;
    let nr = -cp;
    let nz = -sp;

    let height = 13.5 * (1.0 - s_mer) + 7.2 * s_mer + 1.2 * s_mer * (1.0 - s_mer);
    let span = -3.0 + (height + 3.0) * v;
    let rho = rho_hub + nr * span;
    let z = z_hub + nz * span;

    let backsweep = -0.72 * s_mer * s_mer - 0.18 * s_mer;
    let twist = -0.34 * (1.0 - s_mer) * (1.0 - s_mer) * v;
    let half_thick = 0.72 - 0.24 * s_mer - 0.18 * v;
    let theta = theta0 + backsweep + twist + side * half_thick / rho.max(6.0);

    [rho * theta.cos(), rho * theta.sin(), z]
}

// ---------------------------------------------------------------------------
// Triangle mesh builder (engineering Z-up -> glTF Y-up on export)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct MeshBucket {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

impl MeshBucket {
    /// Converts Z-up engineering coordinates `(x, y, z)` to glTF Y-up `(x, z, -y)`
    /// (proper right-handed rotation by -90° around X, preserving winding).
    fn to_gltf(v: [f64; 3]) -> [f32; 3] {
        [v[0] as f32, v[2] as f32, (-v[1]) as f32]
    }

    fn push_vertex(&mut self, p: [f64; 3], n: [f64; 3]) -> u32 {
        let idx = self.positions.len() as u32;
        self.positions.push(Self::to_gltf(p));
        self.normals.push(Self::to_gltf(normalize(n)));
        idx
    }

    /// Pushes one oriented triangle, flipping winding automatically if the
    /// geometric normal disagrees with `hint_normal`.
    fn push_oriented_tri(
        &mut self,
        p0: [f64; 3],
        p1: [f64; 3],
        p2: [f64; 3],
        n0: [f64; 3],
        n1: [f64; 3],
        n2: [f64; 3],
    ) {
        let g = cross(sub(p1, p0), sub(p2, p0));
        let avg_n = [
            n0[0] + n1[0] + n2[0],
            n0[1] + n1[1] + n2[1],
            n0[2] + n1[2] + n2[2],
        ];
        let i0 = self.push_vertex(p0, n0);
        let i1 = self.push_vertex(p1, n1);
        let i2 = self.push_vertex(p2, n2);
        if dot(g, avg_n) >= 0.0 {
            self.indices.extend_from_slice(&[i0, i1, i2]);
        } else {
            self.indices.extend_from_slice(&[i0, i2, i1]);
        }
    }

    fn push_oriented_quad(
        &mut self,
        p00: [f64; 3],
        p10: [f64; 3],
        p11: [f64; 3],
        p01: [f64; 3],
        n00: [f64; 3],
        n10: [f64; 3],
        n11: [f64; 3],
        n01: [f64; 3],
    ) {
        self.push_oriented_tri(p00, p10, p11, n00, n10, n11);
        self.push_oriented_tri(p00, p11, p01, n00, n11, n01);
    }

    fn push_flat_quad(
        &mut self,
        p00: [f64; 3],
        p10: [f64; 3],
        p11: [f64; 3],
        p01: [f64; 3],
        hint: [f64; 3],
    ) {
        let mut n = normalize(cross(sub(p10, p00), sub(p11, p00)));
        if dot(n, hint) < 0.0 {
            n = [-n[0], -n[1], -n[2]];
        }
        self.push_oriented_quad(p00, p10, p11, p01, n, n, n, n);
    }
}

// ---------------------------------------------------------------------------
// Hub body of revolution
// ---------------------------------------------------------------------------

fn tessellate_hub(mesh: &mut MeshBucket) {
    // Profile points (rho, z) with outward meridional normal (nr, nz).
    let mut profile: Vec<(f64, f64, f64, f64)> = Vec::new();

    // 1. Toroidal meridional hub from inducer inlet (v = π) to exducer rim (v = 3π/2).
    let n_torus = 36usize;
    for i in 0..=n_torus {
        let t = i as f64 / n_torus as f64;
        let phi = PI + FRAC_PI_2 * t;
        let (sp, cp) = phi.sin_cos();
        let rho = HUB_R_MAJ + HUB_R_MIN * cp;
        let z = HUB_Z_CENTER + HUB_R_MIN * sp;
        profile.push((rho, z, -cp, -sp));
    }

    // Smooth toroidal meridional surface.
    let n_theta = 96usize;
    let revolve_strip = |mesh: &mut MeshBucket, pts: &[(f64, f64, f64, f64)]| {
        for seg in pts.windows(2) {
            let (r0, z0, nr0, nz0) = seg[0];
            let (r1, z1, nr1, nz1) = seg[1];
            for k in 0..n_theta {
                let a0 = TAU * (k as f64) / (n_theta as f64);
                let a1 = TAU * ((k + 1) as f64) / (n_theta as f64);
                let (s0, c0) = a0.sin_cos();
                let (s1, c1) = a1.sin_cos();
                let p00 = [r0 * c0, r0 * s0, z0];
                let p10 = [r0 * c1, r0 * s1, z0];
                let p11 = [r1 * c1, r1 * s1, z1];
                let p01 = [r1 * c0, r1 * s0, z1];
                let n00 = [nr0 * c0, nr0 * s0, nz0];
                let n10 = [nr0 * c1, nr0 * s1, nz0];
                let n11 = [nr1 * c1, nr1 * s1, nz1];
                let n01 = [nr1 * c0, nr1 * s0, nz1];
                mesh.push_oriented_quad(p00, p10, p11, p01, n00, n10, n11, n01);
            }
        }
    };
    revolve_strip(mesh, &profile);

    // 2. Aerodynamic nosecone cap from (rho = 10, z = 28) up to shaft collar (rho = 5, z = 34.5).
    let mut nose: Vec<(f64, f64, f64, f64)> = Vec::new();
    let n_nose = 14usize;
    for i in 0..=n_nose {
        let t = i as f64 / n_nose as f64;
        let ang = t * FRAC_PI_2;
        let rho = BORE_RADIUS + (10.0 - BORE_RADIUS) * ang.cos();
        let z = HUB_Z_CENTER + 6.5 * ang.sin();
        let dr = -(10.0 - BORE_RADIUS) * ang.sin();
        let dz = 6.5 * ang.cos();
        let len = dr.hypot(dz).max(1.0e-12);
        // Outward normal: (+dz, -dr) / len
        nose.push((rho, z, dz / len, -dr / len));
    }
    revolve_strip(mesh, &nose);

    // 3. Cylindrical exducer rim, planar backplate, inner shaft bore, and top nut face.
    let hard_rings: &[[(f64, f64, f64, f64); 2]] = &[
        // Exducer outer rim
        [
            (HUB_R_MAJ, 0.0, 1.0, 0.0),
            (HUB_R_MAJ, BACKPLATE_Z, 1.0, 0.0),
        ],
        // Planar backplate bottom
        [
            (HUB_R_MAJ, BACKPLATE_Z, 0.0, -1.0),
            (BORE_RADIUS, BACKPLATE_Z, 0.0, -1.0),
        ],
        // Inner shaft bore
        [
            (BORE_RADIUS, BACKPLATE_Z, -1.0, 0.0),
            (BORE_RADIUS, HUB_Z_CENTER + 6.5, -1.0, 0.0),
        ],
    ];
    for ring in hard_rings {
        revolve_strip(mesh, ring);
    }
}

// ---------------------------------------------------------------------------
// Blade + variable-radius root fillet solver & tessellator
// ---------------------------------------------------------------------------

struct FilletStats {
    fillets_solved: usize,
    total_stations: usize,
    max_residual: f64,
    max_contact_gap: f64,
    max_sphere_err: f64,
    max_abs_lambda: f64,
}

impl FilletStats {
    fn new() -> Self {
        Self {
            fillets_solved: 0,
            total_stations: 0,
            max_residual: 0.0,
            max_contact_gap: 0.0,
            max_sphere_err: 0.0,
            max_abs_lambda: 0.0,
        }
    }

    fn record(&mut self, sections: &[VariableCanalSection]) {
        self.fillets_solved += 1;
        self.total_stations += sections.len();
        for sec in sections {
            let r = sec.state.state[4];
            self.max_residual = self.max_residual.max(sec.state.residual);
            self.max_abs_lambda = self.max_abs_lambda.max(sec.lambda.abs());
            let gap0 = norm(sub(sec.eval_arc(0.0), sec.state.contact_left));
            let gap1 = norm(sub(sec.eval_arc(1.0), sec.state.contact_right));
            self.max_contact_gap = self.max_contact_gap.max(gap0).max(gap1);
            let pm = sec.eval_arc(0.5);
            let sph = (norm(sub(pm, sec.state.center)) - r).abs();
            self.max_sphere_err = self.max_sphere_err.max(sph);
        }
    }
}

fn tessellate_fillet_strip(
    mesh: &mut MeshBucket,
    sections: &[VariableCanalSection],
    arc_steps: usize,
) {
    for pair in sections.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        for k in 0..arc_steps {
            let t0 = k as f64 / arc_steps as f64;
            let t1 = (k + 1) as f64 / arc_steps as f64;
            let p00 = a.eval_arc(t0);
            let p01 = a.eval_arc(t1);
            let p10 = b.eval_arc(t0);
            let p11 = b.eval_arc(t1);
            // Exact canal outward normal points toward the rolling-ball center.
            let n00 = normalize(sub(a.state.center, p00));
            let n01 = normalize(sub(a.state.center, p01));
            let n10 = normalize(sub(b.state.center, p10));
            let n11 = normalize(sub(b.state.center, p11));
            mesh.push_oriented_quad(p00, p10, p11, p01, n00, n10, n11, n01);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_and_tessellate_blade(
    dag: &mut SurfaceDag,
    hub: SurfaceId,
    u_start: f64,
    u_end: f64,
    theta0: f64,
    n_stations: usize,
    r_law: impl Fn(f64) -> (f64, f64),
    blade_mesh: &mut MeshBucket,
    fillet_mesh: &mut MeshBucket,
    stats: &mut FilletStats,
) {
    let ts: Vec<f64> = (0..n_stations)
        .map(|i| 0.01 + 0.98 * (i as f64) / ((n_stations - 1) as f64))
        .collect();

    let suction_net =
        bicubic_net_from_sampler(|u, v| blade_point(u_start, u_end, theta0, -1.0, u, v));
    let pressure_net =
        bicubic_net_from_sampler(|u, v| blade_point(u_start, u_end, theta0, 1.0, u, v));
    let suction_id = dag.add_rational(Arc::clone(&suction_net));
    let pressure_id = dag.add_rational(Arc::clone(&pressure_net));

    // Solve both variable-radius root fillets (suction and pressure).
    let mut solve_side =
        |blade_id: SurfaceId, side: f64, blade_sign: f64| -> Vec<VariableCanalSection> {
            let u0 = ts[0];
            let s0 = u_start + (u_end - u_start) * u0;
            let (r0, _) = r_law(u0);
            let phi0 = PI + 0.06 + (FRAC_PI_2 - 0.08) * s0;
            let rho0 = HUB_R_MAJ + HUB_R_MIN * phi0.cos();
            let backsweep0 = -0.72 * s0 * s0 - 0.18 * s0;
            let theta_guess = theta0 + backsweep0 + side * (0.72 + r0) / rho0;
            let h0 = 13.5 * (1.0 - s0) + 7.2 * s0 + 1.2 * s0 * (1.0 - s0);
            let v_blade_guess = (3.0 + r0) / (h0 + 3.0);

            let sections = build_variable_radius_canal(
                dag,
                hub,
                blade_id,
                (1.0, blade_sign),
                2,
                &ts,
                [theta_guess, phi0, u0, v_blade_guess, r0],
                |s| {
                    let (rv, dr) = r_law(s[2]);
                    (s[4] - rv, [0.0, 0.0, -dr, 0.0, 1.0])
                },
                1.0e-12,
            )
            .expect("variable-radius blade root fillet");
            stats.record(&sections);
            tessellate_fillet_strip(fillet_mesh, &sections, 10);
            sections
        };

    let suc_sec = solve_side(suction_id, -1.0, 1.0);
    let pre_sec = solve_side(pressure_id, 1.0, -1.0);

    // Tessellate each trimmed blade side cleanly from its exact fillet spring
    // parameter `v_spring(u)` up to the shroud tip `v = 1.0`.
    let n_v = 10usize;
    let mut suc_grid = vec![vec![[0.0; 3]; n_v + 1]; n_stations];
    let mut pre_grid = vec![vec![[0.0; 3]; n_v + 1]; n_stations];

    let tess_side = |blade_id: SurfaceId,
                     sections: &[VariableCanalSection],
                     normal_sign: f64,
                     grid: &mut [Vec<[f64; 3]>],
                     mesh: &mut MeshBucket| {
        let mut n_grid = vec![vec![[0.0; 3]; n_v + 1]; n_stations];
        for (i, sec) in sections.iter().enumerate() {
            let u = sec.state.state[2];
            let v_lo = sec.state.state[3].clamp(0.0, 0.95);
            for j in 0..=n_v {
                let v = v_lo + (1.0 - v_lo) * (j as f64) / (n_v as f64);
                let jet = dag.eval_jet1(blade_id, [u, v]).expect("blade jet1");
                grid[i][j] = jet.p;
                n_grid[i][j] = [
                    normal_sign * jet.normal[0],
                    normal_sign * jet.normal[1],
                    normal_sign * jet.normal[2],
                ];
            }
        }
        for i in 0..(n_stations - 1) {
            for j in 0..n_v {
                mesh.push_oriented_quad(
                    grid[i][j],
                    grid[i + 1][j],
                    grid[i + 1][j + 1],
                    grid[i][j + 1],
                    n_grid[i][j],
                    n_grid[i + 1][j],
                    n_grid[i + 1][j + 1],
                    n_grid[i][j + 1],
                );
            }
        }
    };

    tess_side(suction_id, &suc_sec, 1.0, &mut suc_grid, blade_mesh);
    tess_side(pressure_id, &pre_sec, -1.0, &mut pre_grid, blade_mesh);

    // Close the blade shroud tip (v = 1.0).
    for i in 0..(n_stations - 1) {
        let p00 = suc_grid[i][n_v];
        let p10 = suc_grid[i + 1][n_v];
        let p11 = pre_grid[i + 1][n_v];
        let p01 = pre_grid[i][n_v];
        let hint = sub(p00, suc_grid[i][n_v - 1]);
        blade_mesh.push_flat_quad(p00, p10, p11, p01, hint);
    }

    // Close the leading edge (i = 0) and trailing edge (i = n_stations - 1).
    for j in 0..n_v {
        let le_hint = sub(suc_grid[0][j], suc_grid[1][j]);
        blade_mesh.push_flat_quad(
            suc_grid[0][j],
            suc_grid[0][j + 1],
            pre_grid[0][j + 1],
            pre_grid[0][j],
            le_hint,
        );
        let last = n_stations - 1;
        let te_hint = sub(suc_grid[last][j], suc_grid[last - 1][j]);
        blade_mesh.push_flat_quad(
            suc_grid[last][j],
            pre_grid[last][j],
            pre_grid[last][j + 1],
            suc_grid[last][j + 1],
            te_hint,
        );
    }

    // Close the triangular/quad root end-caps at leading & trailing edges where
    // the fillet strips meet the blade end faces.
    for &(idx, is_leading) in &[(0usize, true), (n_stations - 1, false)] {
        let s_sec = &suc_sec[idx];
        let p_sec = &pre_sec[idx];
        let hint = if is_leading {
            sub(suc_grid[0][0], suc_grid[1][0])
        } else {
            sub(suc_grid[n_stations - 1][0], suc_grid[n_stations - 2][0])
        };
        blade_mesh.push_flat_quad(
            s_sec.state.contact_left,
            s_sec.state.contact_right,
            p_sec.state.contact_right,
            p_sec.state.contact_left,
            hint,
        );
    }
}

// ---------------------------------------------------------------------------
// Minimal self-contained binary glTF 2.0 (.glb) writer
// ---------------------------------------------------------------------------

fn write_glb(path: &PathBuf, buckets: &[(&str, [f32; 4], f32, f32, &MeshBucket)]) {
    let mut bin = Vec::<u8>::new();
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();
    let mut materials = Vec::new();
    let mut primitives = Vec::new();

    for (mat_idx, &(name, base_color, metallic, roughness, mesh)) in buckets.iter().enumerate() {
        materials.push(json!({
            "name": name,
            "pbrMetallicRoughness": {
                "baseColorFactor": base_color,
                "metallicFactor": metallic,
                "roughnessFactor": roughness
            }
        }));

        // Positions
        let pos_offset = bin.len();
        let mut pmin = [f32::INFINITY; 3];
        let mut pmax = [f32::NEG_INFINITY; 3];
        for p in &mesh.positions {
            for k in 0..3 {
                pmin[k] = pmin[k].min(p[k]);
                pmax[k] = pmax[k].max(p[k]);
                bin.extend_from_slice(&p[k].to_le_bytes());
            }
        }
        let pos_len = bin.len() - pos_offset;
        let pos_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0, "byteOffset": pos_offset, "byteLength": pos_len, "target": 34962
        }));
        let pos_acc = accessors.len();
        accessors.push(json!({
            "bufferView": pos_bv,
            "componentType": 5126,
            "count": mesh.positions.len(),
            "type": "VEC3",
            "min": pmin,
            "max": pmax
        }));

        // Normals
        let norm_offset = bin.len();
        for n in &mesh.normals {
            for k in 0..3 {
                bin.extend_from_slice(&n[k].to_le_bytes());
            }
        }
        let norm_len = bin.len() - norm_offset;
        let norm_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0, "byteOffset": norm_offset, "byteLength": norm_len, "target": 34962
        }));
        let norm_acc = accessors.len();
        accessors.push(json!({
            "bufferView": norm_bv,
            "componentType": 5126,
            "count": mesh.normals.len(),
            "type": "VEC3"
        }));

        // Indices
        let idx_offset = bin.len();
        for &ix in &mesh.indices {
            bin.extend_from_slice(&ix.to_le_bytes());
        }
        let idx_len = bin.len() - idx_offset;
        let idx_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0, "byteOffset": idx_offset, "byteLength": idx_len, "target": 34963
        }));
        let idx_acc = accessors.len();
        accessors.push(json!({
            "bufferView": idx_bv,
            "componentType": 5125,
            "count": mesh.indices.len(),
            "type": "SCALAR"
        }));

        primitives.push(json!({
            "attributes": { "POSITION": pos_acc, "NORMAL": norm_acc },
            "indices": idx_acc,
            "material": mat_idx
        }));
    }

    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    let gltf = json!({
        "asset": { "version": "2.0", "generator": "truck123d C3 variable-fillet impeller" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": "CentrifugalImpeller", "mesh": 0 }],
        "meshes": [{ "name": "ImpellerMesh", "primitives": primitives }],
        "materials": materials,
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": buffer_views,
        "accessors": accessors
    });

    let mut json_bytes = serde_json::to_vec(&gltf).expect("serialize glTF json");
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());

    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);

    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    glb.extend_from_slice(&bin);

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).expect("create output directory");
        }
    }
    fs::write(path, glb).expect("write GLB file");
}

fn main() {
    let out_path = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("centrifugal_impeller.glb"));

    let mut dag = SurfaceDag::new();
    let hub = dag.add_analytic(AnalyticSurface::Torus {
        center: [0.0, 0.0, HUB_Z_CENTER],
        axis: [0.0, 0.0, 1.0],
        u_axis: [1.0, 0.0, 0.0],
        v_axis: [0.0, 1.0, 0.0],
        major_radius: HUB_R_MAJ,
        minor_radius: HUB_R_MIN,
        outward_radial: false,
    });

    let mut hub_mesh = MeshBucket::default();
    let mut blade_mesh = MeshBucket::default();
    let mut fillet_mesh = MeshBucket::default();
    let mut stats = FilletStats::new();

    tessellate_hub(&mut hub_mesh);

    // 6 full backswept blades with tapered inducer->exducer variable fillets.
    for k in 0..NUM_FULL_BLADES {
        let theta0 = TAU * (k as f64) / (NUM_FULL_BLADES as f64);
        build_and_tessellate_blade(
            &mut dag,
            hub,
            0.0,
            1.0,
            theta0,
            28,
            |u| (2.6 - 1.45 * u, -1.45),
            &mut blade_mesh,
            &mut fillet_mesh,
            &mut stats,
        );
    }

    // 6 mid-chord splitter blades with quadratic-belly variable fillets.
    for k in 0..NUM_FULL_BLADES {
        let theta0 = TAU * ((k as f64) + 0.5) / (NUM_FULL_BLADES as f64);
        build_and_tessellate_blade(
            &mut dag,
            hub,
            0.36,
            1.0,
            theta0,
            20,
            |u| (0.85 + 3.2 * u * (1.0 - u), 3.2 * (1.0 - 2.0 * u)),
            &mut blade_mesh,
            &mut fillet_mesh,
            &mut stats,
        );
    }

    assert!(
        stats.max_residual < 1.0e-10,
        "residual exceeded 1e-10: {:e}",
        stats.max_residual
    );
    assert!(
        stats.max_contact_gap < 1.0e-9,
        "contact gap exceeded 1e-9: {:e}",
        stats.max_contact_gap
    );
    assert!(
        stats.max_sphere_err < 1.0e-9,
        "rolling sphere deviation exceeded 1e-9: {:e}",
        stats.max_sphere_err
    );

    write_glb(
        &out_path,
        &[
            (
                "ImpellerHub",
                [0.64, 0.69, 0.75, 1.0],
                0.85,
                0.30,
                &hub_mesh,
            ),
            (
                "ImpellerBlades",
                [0.80, 0.84, 0.88, 1.0],
                0.88,
                0.24,
                &blade_mesh,
            ),
            (
                "VariableRootFillets",
                [0.86, 0.55, 0.25, 1.0],
                0.78,
                0.28,
                &fillet_mesh,
            ),
        ],
    );

    let total_tris =
        (hub_mesh.indices.len() + blade_mesh.indices.len() + fillet_mesh.indices.len()) / 3;
    println!("Centrifugal impeller constructed & exported:");
    println!("  output          : {}", out_path.display());
    println!(
        "  fillets solved  : {} ({} stations)",
        stats.fillets_solved, stats.total_stations
    );
    println!("  max residual    : {:.3e}", stats.max_residual);
    println!("  max contact gap : {:.3e} mm", stats.max_contact_gap);
    println!("  max sphere err  : {:.3e} mm", stats.max_sphere_err);
    println!("  max |lambda|    : {:.4}", stats.max_abs_lambda);
    println!("  total triangles : {}", total_tris);
}
