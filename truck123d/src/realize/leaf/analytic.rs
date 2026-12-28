#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Analytic leaf family (RZ-22a): Box, Cylinder, Cone, Sphere and Torus.
//!
//! Every shared edge is constructed once and referenced by both incident
//! faces (the [`super::AuthoredK`] interner), so the built `K` is closed and
//! oriented by construction; the revolve families share the profile carrier in
//! `mod.rs` and differ only in their authored profile and the closed-form
//! volume bracket they carry. The recipe's own membership prediate lives in
//! `super::solid_contains`; the probes below are the authored points at which
//! the checker compares it against the built `K`.

use std::collections::BTreeMap;
use std::f64::consts::PI;

use truck_epistemics::realize::RefusalKind;
use truck_shapeops::boolean::nary::RationalNet;

use super::{
    AuthoredK, Cause, EdgeGeom, LeafBuilt, P3, RING_SEGMENTS, orient_outward, refuse,
    revolve_profile,
};

/// The authored far distance used for the "outside" probe of a family.
const FAR: f64 = 1.0e3;

/// Builds the analytic family `K` for one recorded primitive.
pub(crate) fn build(spec: &crate::bd_bridge::SolidSpec) -> Result<LeafBuilt, Cause> {
    use crate::bd_bridge::SolidSpec;
    match spec {
        SolidSpec::Box {
            length,
            width,
            height,
        } => boxed(*length, *width, *height),
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => cylinder(*radius, *height, axis),
        SolidSpec::Cone {
            bottom_radius,
            top_radius,
            height,
        } => cone(*bottom_radius, *top_radius, *height),
        SolidSpec::Sphere { radius } => sphere(*radius),
        SolidSpec::Torus { major, minor } => torus(*major, *minor),
        // `build` is only dispatched the analytic variants; any other variant
        // is an honest construction gap, never a silent wrong build.
        SolidSpec::Lathe { .. }
        | SolidSpec::SectionLathe { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. }
        | SolidSpec::Loft { .. } => Err(refuse(
            RefusalKind::ProfileCollapse,
            "analytic builder dispatched a non-analytic recipe",
        )),
    }
}

fn boxed(length: f64, width: f64, height: f64) -> Result<LeafBuilt, Cause> {
    if !(length > 0.0 && width > 0.0 && height > 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "box has a non-positive extent",
        ));
    }
    let (a, b, c) = (length * 0.5, width * 0.5, height * 0.5);
    let mut k = AuthoredK::default();
    let v = [
        k.vertex([-a, -b, -c]),
        k.vertex([a, -b, -c]),
        k.vertex([a, b, -c]),
        k.vertex([-a, b, -c]),
        k.vertex([-a, -b, c]),
        k.vertex([a, -b, c]),
        k.vertex([a, b, c]),
        k.vertex([-a, b, c]),
    ];
    let quad = [
        [v[0], v[3], v[2], v[1]], // z = -c
        [v[4], v[5], v[6], v[7]], // z = +c
        [v[0], v[1], v[5], v[4]], // y = -b
        [v[3], v[7], v[6], v[2]], // y = +b
        [v[0], v[4], v[7], v[3]], // x = -a
        [v[1], v[2], v[6], v[5]], // x = +a
    ];
    for f in quad {
        k.face(&f, &[EdgeGeom::Line; 4]);
    }
    orient_outward(&mut k);
    let vol = length * width * height;
    Ok(LeafBuilt {
        k,
        chi: 2,
        volume: [vol, vol],
        probes: vec![[0.0, 0.0, 0.0], [FAR, FAR, FAR]],
    })
}

fn cylinder(radius: f64, height: f64, axis: &str) -> Result<LeafBuilt, Cause> {
    if !(radius > 0.0 && height > 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "cylinder has a non-positive radius or height",
        ));
    }
    let z0 = -height * 0.5;
    let z1 = height * 0.5;
    let profile = [(radius, z0), (radius, z1), (0.0, z1), (0.0, z0)];
    let geoms = [EdgeGeom::Line; 4];
    let k = revolve_profile(&profile, &geoms, 360.0, 0.0, RING_SEGMENTS);
    let k = orient_axis(k, axis);
    let vol = PI * radius * radius * height;
    let probes = vec![[0.0, 0.0, 0.0], map_axis([0.0, 0.0, height], axis)];
    Ok(LeafBuilt {
        k,
        chi: 2,
        volume: [vol * 0.9, vol * 1.1],
        probes,
    })
}

fn cone(bottom: f64, top: f64, height: f64) -> Result<LeafBuilt, Cause> {
    if !(bottom >= 0.0 && top >= 0.0 && height > 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "cone has a negative radius or non-positive height",
        ));
    }
    if bottom == 0.0 && top == 0.0 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "cone has both radii zero",
        ));
    }
    let z0 = -height * 0.5;
    let z1 = height * 0.5;
    let profile: Vec<(f64, f64)> = if top == 0.0 {
        vec![(bottom, z0), (0.0, z1), (0.0, z0)]
    } else if bottom == 0.0 {
        vec![(0.0, z0), (top, z1), (0.0, z1)]
    } else {
        vec![(bottom, z0), (top, z1), (0.0, z1), (0.0, z0)]
    };
    let geoms = vec![EdgeGeom::Line; profile.len()];
    let k = revolve_profile(&profile, &geoms, 360.0, 0.0, RING_SEGMENTS);
    let vol = PI * height / 3.0 * (bottom * bottom + bottom * top + top * top);
    let probe_z = if bottom > 0.0 { z0 } else { z0 + height * 0.25 };
    Ok(LeafBuilt {
        k,
        chi: 2,
        volume: [vol * 0.9, vol * 1.1],
        probes: vec![[0.0, 0.0, probe_z], [0.0, 0.0, 2.0 * height]],
    })
}

fn sphere(radius: f64) -> Result<LeafBuilt, Cause> {
    if !(radius > 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "sphere has a non-positive radius",
        ));
    }
    let k = build_exact_cobb_sphere(radius)?;
    let vol = 4.0 / 3.0 * PI * radius * radius * radius;
    Ok(LeafBuilt {
        k,
        chi: 2,
        // Each of the 24 exact rational patches carries a degree-(4, 4)
        // `RationalNet` whose surface lies on `|x| = radius` to ~1e-15; its
        // chord-polygon `signed_volume()` ratio is ~0.8319 (exact volume comes
        // from `RationalNet` quadrature).
        volume: [vol * 0.75, vol * 1.1],
        probes: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 2.0 * radius]],
    })
}

/// Exact 24-face pole-free rational sphere from Cobb's symmetric `(4, 4)`
/// biquartic cube-sphere, subdivided `2 x 2` per cube face so all three
/// principal planes (`x = 0`, `y = 0`, `z = 0`) lie on exact patch seams.
fn build_exact_cobb_sphere(radius: f64) -> Result<AuthoredK, Cause> {
    const EDGE_SUBDIV: usize = 4;
    const BINOM4: [f64; 5] = [1.0, 4.0, 6.0, 4.0, 1.0];

    let s2 = 2.0_f64.sqrt();
    let s3 = 3.0_f64.sqrt();
    let c = (s3 - 1.0) * 0.5;
    let d = (s2 - 1.0 - c) / (s2 + 1.0 + c);
    let alpha = d / (1.0 - d);
    let p0 = (s2 - 1.0) * (1.0 + alpha);
    let p2 = -(s2 + 1.0) * d * (1.0 + alpha);

    // Monomial-to-degree-4-Bernstein matrix on `u = 2*U - 1`, `U in [0, 1]`.
    let mut m = [[0.0_f64; 5]; 5];
    for (k, row) in m.iter_mut().enumerate() {
        let mut poly = [0.0_f64; 5];
        poly[0] = 1.0;
        let mut deg = 0usize;
        for _ in 0..k {
            for r in (0..=deg).rev() {
                let v = poly[r];
                poly[r] = -v;
                poly[r + 1] += v;
            }
            deg += 1;
        }
        for _ in 0..(4 - k) {
            for r in (0..=deg).rev() {
                let v = poly[r];
                poly[r] = v;
                poly[r + 1] += v;
            }
            deg += 1;
        }
        for i in 0..5 {
            row[i] = poly[i] / BINOM4[i];
        }
    }

    let mul = |a: &[[f64; 5]; 5], b: &[[f64; 5]; 5]| -> [[f64; 5]; 5] {
        let mut out = [[0.0_f64; 5]; 5];
        for a1 in 0..5 {
            for b1 in 0..5 {
                let v = a[a1][b1];
                if v == 0.0 {
                    continue;
                }
                for a2 in 0..(5 - a1) {
                    for b2 in 0..(5 - b1) {
                        out[a1 + a2][b1 + b2] += v * b[a2][b2];
                    }
                }
            }
        }
        out
    };

    let mut p = [[0.0_f64; 5]; 5];
    p[1][0] = p0;
    p[1][2] = p2;
    let mut r = [[0.0_f64; 5]; 5];
    r[0][1] = p0;
    r[2][1] = p2;
    let mut q = [[0.0_f64; 5]; 5];
    q[0][0] = 1.0;
    q[2][0] = alpha;
    q[0][2] = alpha;

    let pq = mul(&p, &q);
    let rq = mul(&r, &q);
    let qq = mul(&q, &q);
    let pp = mul(&p, &p);
    let rr = mul(&r, &r);

    // Homogeneous degree-(4, 4) Bernstein net for the `+Z` cube face.
    let mut base = [[[0.0_f64; 4]; 5]; 5];
    for i in 0..5 {
        for j in 0..5 {
            let mut h = [0.0_f64; 4];
            for a in 0..5 {
                for b in 0..5 {
                    let coeff = m[a][i] * m[b][j];
                    h[0] += coeff * (2.0 * pq[a][b]);
                    h[1] += coeff * (2.0 * rq[a][b]);
                    h[2] += coeff * (qq[a][b] - pp[a][b] - rr[a][b]);
                    h[3] += coeff * (qq[a][b] + pp[a][b] + rr[a][b]);
                }
            }
            base[i][j] = h;
        }
    }

    let split_curve_half = |pts: [[f64; 4]; 5]| -> ([[f64; 4]; 5], [[f64; 4]; 5]) {
        let mut tri = [[[0.0_f64; 4]; 5]; 5];
        tri[0] = pts;
        for level in 1..5 {
            for idx in 0..(5 - level) {
                for c_idx in 0..4 {
                    tri[level][idx][c_idx] =
                        0.5 * (tri[level - 1][idx][c_idx] + tri[level - 1][idx + 1][c_idx]);
                }
            }
        }
        let mut left = [[0.0_f64; 4]; 5];
        let mut right = [[0.0_f64; 4]; 5];
        for idx in 0..5 {
            left[idx] = tri[idx][0];
            right[idx] = tri[4 - idx][idx];
        }
        (left, right)
    };

    // Split `+Z` face into `2 x 2` sub-patches at `U = 0.5, V = 0.5`.
    let mut left_u = [[[0.0_f64; 4]; 5]; 5];
    let mut right_u = [[[0.0_f64; 4]; 5]; 5];
    for j in 0..5 {
        let col = [base[0][j], base[1][j], base[2][j], base[3][j], base[4][j]];
        let (l, ri) = split_curve_half(col);
        for i in 0..5 {
            left_u[i][j] = l[i];
            right_u[i][j] = ri[i];
        }
    }
    let mut sub_patches = [[[[0.0_f64; 4]; 5]; 5]; 4];
    for (u_half, src) in [left_u, right_u].iter().enumerate() {
        for i in 0..5 {
            let (l, ri) = split_curve_half(src[i]);
            sub_patches[u_half * 2][i] = l;
            sub_patches[u_half * 2 + 1][i] = ri;
        }
    }

    // Six proper cube-face rotations (all det = +1, mapping `+Z` outward).
    let rotations: [fn([f64; 3]) -> [f64; 3]; 6] = [
        |v| [v[0], v[1], v[2]],   // +Z
        |v| [v[0], -v[1], -v[2]], // -Z
        |v| [v[2], v[1], -v[0]],  // +X
        |v| [-v[2], v[1], v[0]],  // -X
        |v| [v[0], v[2], -v[1]],  // +Y
        |v| [v[0], -v[2], v[1]],  // -Y
    ];

    // Boundary parameter stops in `[0, 1]` for `[0, 45°]` divided into
    // `EDGE_SUBDIV = 4` equal angular steps (`11.25°`, matching `Cylinder`'s
    // `RING_SEGMENTS = 32`), solved from `tan(theta/2) = p0*u / (1 + alpha*u^2)`.
    let mut pos_stops = [0.0_f64; EDGE_SUBDIV + 1];
    pos_stops[EDGE_SUBDIV] = 1.0;
    for step in 1..EDGE_SUBDIV {
        let th = (PI * 0.25) * (step as f64) / (EDGE_SUBDIV as f64);
        let t = (0.5 * th).tan();
        let disc = (p0 * p0 - 4.0 * alpha * t * t).max(0.0).sqrt();
        pos_stops[step] = (p0 - disc) / (2.0 * alpha * t);
    }
    let mut neg_stops = [0.0_f64; EDGE_SUBDIV + 1];
    for step in 0..=EDGE_SUBDIV {
        neg_stops[step] = 1.0 - pos_stops[EDGE_SUBDIV - step];
    }

    let knots = vec![0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0];
    let geoms = [EdgeGeom::Conic; 4 * EDGE_SUBDIV];
    let mut k = AuthoredK::default();
    let mut interned: BTreeMap<[i64; 3], usize> = BTreeMap::new();
    let quantize = |pt: P3| -> [i64; 3] {
        [
            (pt[0] / radius * 1.0e9).round() as i64,
            (pt[1] / radius * 1.0e9).round() as i64,
            (pt[2] / radius * 1.0e9).round() as i64,
        ]
    };

    for rot in rotations {
        for (sub_idx, sub) in sub_patches.iter().enumerate() {
            let u_stops = if sub_idx / 2 == 0 {
                &neg_stops
            } else {
                &pos_stops
            };
            let v_stops = if sub_idx % 2 == 0 {
                &neg_stops
            } else {
                &pos_stops
            };
            let mut loop_uv = Vec::with_capacity(4 * EDGE_SUBDIV);
            for &u in &u_stops[..EDGE_SUBDIV] {
                loop_uv.push([u, 0.0]);
            }
            for &v in &v_stops[..EDGE_SUBDIV] {
                loop_uv.push([1.0, v]);
            }
            for step in 0..EDGE_SUBDIV {
                loop_uv.push([u_stops[EDGE_SUBDIV - step], 1.0]);
            }
            for step in 0..EDGE_SUBDIV {
                loop_uv.push([0.0, v_stops[EDGE_SUBDIV - step]]);
            }

            let mut points = Vec::with_capacity(25);
            let mut weights = Vec::with_capacity(25);
            for j in 0..5 {
                for sub_row in sub {
                    let h = sub_row[j];
                    let w = h[3];
                    let unit = rot([h[0] / w, h[1] / w, h[2] / w]);
                    points.push([unit[0] * radius, unit[1] * radius, unit[2] * radius]);
                    weights.push(w);
                }
            }
            let net = RationalNet::from_parts(
                4,
                4,
                knots.clone(),
                knots.clone(),
                points,
                weights,
                loop_uv.clone(),
            )
            .ok_or_else(|| {
                refuse(
                    RefusalKind::ProfileCollapse,
                    "cobb sphere rational patch failed net construction",
                )
            })?;

            let mut loop_vs = Vec::with_capacity(loop_uv.len());
            for &uv in &loop_uv {
                let pt = net.eval_uv(uv).ok_or_else(|| {
                    refuse(
                        RefusalKind::ProfileCollapse,
                        "cobb sphere boundary evaluation failed",
                    )
                })?;
                let key = quantize(pt);
                let vid = match interned.get(&key) {
                    Some(&id) => id,
                    None => {
                        let id = k.vertex(pt);
                        interned.insert(key, id);
                        id
                    }
                };
                loop_vs.push(vid);
            }
            k.face_with_net(&loop_vs, &geoms, Some(net));
        }
    }
    orient_outward(&mut k);
    Ok(k)
}

fn torus(major: f64, minor: f64) -> Result<LeafBuilt, Cause> {
    if !(major > 0.0 && minor > 0.0 && minor < major) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "torus needs 0 < minor < major",
        ));
    }
    let k = build_exact_torus(major, minor)?;
    let vol = 2.0 * PI * PI * major * minor * minor;
    Ok(LeafBuilt {
        k,
        chi: 0,
        volume: [vol * 0.9, vol * 1.1],
        probes: vec![[major, 0.0, 0.0], [0.0, 0.0, 0.0]],
    })
}

/// Builds an exact 4x4 (16-patch) degree-(2,2) rational quadratic torus.
///
/// Each patch covers one 90-degree major quarter x one 90-degree minor quarter
/// with exact middle weights `sqrt(2)/2` in both `u` and `v`, so every point on
/// every patch satisfies `(sqrt(x^2 + y^2) - major)^2 + z^2 == minor^2` to
/// machine precision. Adjacent patches share bit-identical boundary vertices.
fn build_exact_torus(major: f64, minor: f64) -> Result<AuthoredK, Cause> {
    const SUBDIV: usize = 8;
    const W_QUARTER: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let inv_w = std::f64::consts::SQRT_2;

    let mut k = AuthoredK::default();
    let mut interned: BTreeMap<[i64; 3], usize> = BTreeMap::new();
    let scale = (major + minor).max(1.0);
    let quant = 1.0e-11 * scale;
    let quantize = |p: P3| -> [i64; 3] {
        [
            (p[0] / quant).round() as i64,
            (p[1] / quant).round() as i64,
            (p[2] / quant).round() as i64,
        ]
    };

    let stops: Vec<f64> = (0..=SUBDIV)
        .map(|s| {
            let alpha = std::f64::consts::FRAC_PI_2 * (s as f64) / (SUBDIV as f64);
            let a = (0.5 * alpha).sin();
            let b = (0.5 * (std::f64::consts::FRAC_PI_2 - alpha)).sin();
            a / (a + b)
        })
        .collect();
    let mut loop_uv = Vec::with_capacity(4 * SUBDIV);
    for &u in &stops[..SUBDIV] {
        loop_uv.push([u, 0.0]);
    }
    for &v in &stops[..SUBDIV] {
        loop_uv.push([1.0, v]);
    }
    for s in 0..SUBDIV {
        loop_uv.push([stops[SUBDIV - s], 1.0]);
    }
    for s in 0..SUBDIV {
        loop_uv.push([0.0, stops[SUBDIV - s]]);
    }
    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let geoms = vec![EdgeGeom::Conic; loop_uv.len()];
    let wus = [1.0, W_QUARTER, 1.0];
    let wvs = [1.0, W_QUARTER, 1.0];

    for q_maj in 0..4usize {
        let th0 = std::f64::consts::FRAC_PI_2 * (q_maj as f64);
        let th1 = th0 + std::f64::consts::FRAC_PI_2;
        let th_m = 0.5 * (th0 + th1);
        let e_maj = [
            [th0.cos(), th0.sin()],
            [th_m.cos() * inv_w, th_m.sin() * inv_w],
            [th1.cos(), th1.sin()],
        ];
        for q_min in 0..4usize {
            let ph0 = std::f64::consts::FRAC_PI_2 * (q_min as f64);
            let ph1 = ph0 + std::f64::consts::FRAC_PI_2;
            let ph_m = 0.5 * (ph0 + ph1);
            let prof = [
                (major + minor * ph0.cos(), minor * ph0.sin()),
                (
                    major + minor * ph_m.cos() * inv_w,
                    minor * ph_m.sin() * inv_w,
                ),
                (major + minor * ph1.cos(), minor * ph1.sin()),
            ];
            let mut points = Vec::with_capacity(9);
            let mut weights = Vec::with_capacity(9);
            for j in 0..3 {
                let (r_j, z_j) = prof[j];
                for i in 0..3 {
                    points.push([r_j * e_maj[i][0], r_j * e_maj[i][1], z_j]);
                    weights.push(wus[i] * wvs[j]);
                }
            }
            let net = RationalNet::from_parts(
                2,
                2,
                knots.clone(),
                knots.clone(),
                points,
                weights,
                loop_uv.clone(),
            )
            .ok_or_else(|| {
                refuse(
                    RefusalKind::ProfileCollapse,
                    "exact torus rational patch failed net construction",
                )
            })?;
            let mut loop_vs = Vec::with_capacity(loop_uv.len());
            for &uv in &loop_uv {
                let pt = net.eval_uv(uv).ok_or_else(|| {
                    refuse(
                        RefusalKind::ProfileCollapse,
                        "exact torus boundary evaluation failed",
                    )
                })?;
                let key = quantize(pt);
                let vid = match interned.get(&key) {
                    Some(&id) => id,
                    None => {
                        let id = k.vertex(pt);
                        interned.insert(key, id);
                        id
                    }
                };
                loop_vs.push(vid);
            }
            k.face_with_net(&loop_vs, &geoms, Some(net));
        }
    }
    orient_outward(&mut k);
    Ok(k)
}

/// Rotates an axis-z `K` (and its authored control nets) onto the recorded
/// cylinder axis using a proper rotation (determinant +1), so orientation is
/// preserved.
fn orient_axis(mut k: AuthoredK, axis: &str) -> AuthoredK {
    if axis == "z" {
        return k;
    }
    k.map_geometry(|p| map_axis(p, axis));
    k
}

/// The proper-rotation image of a z-axis point on the recorded axis.
fn map_axis(p: P3, axis: &str) -> P3 {
    match axis {
        "x" => [p[2], p[1], -p[0]],
        "y" => [p[0], p[2], -p[1]],
        _ => p,
    }
}

#[cfg(test)]
mod tests {
    fn must_ok<T, E: std::fmt::Debug>(r: Result<T, E>, msg: &str) -> T {
        match r {
            Ok(v) => v,
            Err(e) => panic!("{msg}: {e:?}"),
        }
    }

    fn must_some<T>(o: Option<T>, msg: &str) -> T {
        match o {
            Some(v) => v,
            None => panic!("{msg}"),
        }
    }

    use super::*;
    use crate::bd_bridge::SolidSpec;
    use truck_epistemics::realize::ClaimVerdict;

    fn round_trip(spec: SolidSpec) -> LeafBuilt {
        must_ok(build(&spec), "analytic family builds")
    }

    #[test]
    fn box_is_the_authored_six_face_solid() {
        let b = round_trip(SolidSpec::Box {
            length: 2.0,
            width: 3.0,
            height: 4.0,
        });
        assert_eq!(b.chi, 2);
        assert!(b.k.validate().is_ok());
        assert!((b.k.signed_volume() - 24.0).abs() < 1e-9);
    }

    #[test]
    fn cylinder_and_cone_shapes_bound_their_closed_forms() {
        for spec in [
            SolidSpec::Cylinder {
                radius: 2.0,
                height: 5.0,
                axis: "z".to_string(),
            },
            SolidSpec::Cylinder {
                radius: 2.0,
                height: 5.0,
                axis: "x".to_string(),
            },
            SolidSpec::Cone {
                bottom_radius: 2.0,
                top_radius: 0.0,
                height: 5.0,
            },
            SolidSpec::Cone {
                bottom_radius: 2.0,
                top_radius: 1.0,
                height: 5.0,
            },
        ] {
            let b = round_trip(spec);
            assert_eq!(b.chi, 2);
            assert!(b.k.validate().is_ok());
            let v = b.k.signed_volume();
            assert!(v > 0.0);
            assert!(
                (b.volume[0]..=b.volume[1]).contains(&v),
                "volume {v} out of {:?}",
                b.volume
            );
        }
    }

    #[test]
    fn sphere_is_genus_zero_and_torus_is_genus_one() {
        let s = round_trip(SolidSpec::Sphere { radius: 2.0 });
        assert_eq!(s.chi, 2);
        assert_eq!(s.k.faces.len(), 24);
        assert!(s.k.validate().is_ok());
        for (fi, net) in s.k.nets.iter().enumerate() {
            let net = must_some(
                net.as_ref(),
                "every sphere patch carries an exact RationalNet",
            );
            for ui in 0..=4 {
                for vi in 0..=4 {
                    let pt = must_some(
                        net.eval_uv([ui as f64 / 4.0, vi as f64 / 4.0]),
                        "patch evaluates",
                    );
                    let r = (pt[0] * pt[0] + pt[1] * pt[1] + pt[2] * pt[2]).sqrt();
                    assert!(
                        (r - 2.0).abs() < 1.0e-12,
                        "face {fi} at ({ui},{vi}) radius {r} != 2.0"
                    );
                }
            }
        }

        let t = round_trip(SolidSpec::Torus {
            major: 3.0,
            minor: 1.0,
        });
        assert_eq!(t.chi, 0);
        assert_eq!(t.k.faces.len(), 16);
        assert!(t.k.validate().is_ok());
        for (fi, net) in t.k.nets.iter().enumerate() {
            let net = must_some(
                net.as_ref(),
                "every torus patch carries an exact RationalNet",
            );
            for ui in 0..=4 {
                for vi in 0..=4 {
                    let pt = must_some(
                        net.eval_uv([ui as f64 / 4.0, vi as f64 / 4.0]),
                        "torus patch evaluates",
                    );
                    let rho = pt[0].hypot(pt[1]);
                    let r_tube = (rho - 3.0).hypot(pt[2]);
                    assert!(
                        (r_tube - 1.0).abs() < 1.0e-12,
                        "torus face {fi} at ({ui},{vi}) tube radius {r_tube} != 1.0"
                    );
                }
            }
        }
    }

    #[test]
    fn checker_proves_a_clean_cylinder() {
        use crate::csg::{Placement, Recipe};
        let recipe = Recipe::Solid(SolidSpec::Cylinder {
            radius: 1.5,
            height: 4.0,
            axis: "z".to_string(),
        });
        let place: Placement = must_ok(
            serde_json::from_value(serde_json::json!({
                "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                               [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
                "det_sign": 1
            })),
            "identity placement",
        );
        let leaf = must_ok(super::super::build_leaf(&recipe, &place), "leaf builds");
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
    }
}
