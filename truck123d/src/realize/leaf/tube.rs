#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! The circular tube leaf: line and arc pieces authored into one topology.
//!
//! Every station of the chain (both ends of a line piece, every pi/16 turn of
//! an arc piece) is one ring of `TUBE_RING` section vertices, created once
//! and named by both neighbouring bands, so the pieces' shared circles are
//! interfaces of one boundary rather than coincident faces of separate
//! solids. Each band is four quarter faces carrying exact nets: a line band
//! is the degree-(2,1) ruled net between two equal circles, an arc band the
//! degree-(2,2) tensor net of the quarter circle revolved about the arc axis
//! (control rows weighted `w_section * w_turn`). The two end caps are the
//! exact conic disk O-grid.

use truck_epistemics::realize::RefusalKind;
use truck_shapeops::boolean::nary::RationalNet;

use crate::bd_bridge::{
    SolidSpec, TUBE_RING, TubeFrame, TubePiece, tube_arc_chunks, tube_chunk_steps, tube_rotate,
    tube_start_frame, tube_volume,
};

use super::{
    AuthoredK, Cause, ConicAxes, ConicRingEnd, EdgeGeom, LeafBuilt, P3, conic_arc_u,
    conic_ruled_arc_net, emit_conic_disk_cap_ogrid, orient_outward, refuse,
};

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The exact degree-(2,2) net of the quarter section `[theta_a, theta_b]` at
/// frame `f`, revolved by `turn` about the axis through `center` along
/// `normal`. Loop: `[bottom row u ascending, top row u descending]`.
fn torus_band_net(
    f: &TubeFrame,
    radius: f64,
    center: P3,
    normal: P3,
    turn: f64,
    theta: [f64; 2],
    u_params: &[f64],
) -> Option<RationalNet> {
    let [theta_a, theta_b] = theta;
    let half_u = 0.5 * (theta_b - theta_a);
    let wu = half_u.cos();
    let half_v = 0.5 * turn;
    let wv = half_v.cos();
    if !(wu > 0.1 && wv > 0.1) || u_params.len() < 2 {
        return None;
    }
    let theta_m = 0.5 * (theta_a + theta_b);
    let section = [
        f.point(radius, theta_a),
        f.point(radius / wu, theta_m),
        f.point(radius, theta_b),
    ];
    let wus = [1.0, wu, 1.0];
    let wvs = [1.0, wv, 1.0];
    let mut points = vec![[0.0; 3]; 9];
    let mut weights = vec![0.0; 9];
    for (i, s) in section.iter().enumerate() {
        let rel = sub(*s, center);
        let h = dot(rel, normal);
        let radial = sub(rel, scale(normal, h));
        let axial = add(center, scale(normal, h));
        let rows = [
            *s,
            add(axial, scale(tube_rotate(radial, normal, half_v), 1.0 / wv)),
            add(axial, tube_rotate(radial, normal, turn)),
        ];
        for (j, p) in rows.iter().enumerate() {
            points[i + 3 * j] = *p;
            weights[i + 3 * j] = wus[i] * wvs[j];
        }
    }
    let mut loop_uv = Vec::with_capacity(2 * u_params.len());
    for &u in u_params {
        loop_uv.push([u, 0.0]);
    }
    for &u in u_params.iter().rev() {
        loop_uv.push([u, 1.0]);
    }
    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    RationalNet::from_parts(2, 2, knots.clone(), knots, points, weights, loop_uv)
}

/// Builds the tube `K`.
pub(crate) fn build(spec: &SolidSpec) -> Result<LeafBuilt, Cause> {
    let SolidSpec::Tube {
        radius,
        x_dir,
        y_dir,
        pieces,
    } = spec
    else {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "tube builder dispatched a non-tube recipe",
        ));
    };
    let radius = *radius;
    let start = tube_start_frame(radius, (*x_dir, *y_dir), pieces)
        .map_err(|detail| refuse(RefusalKind::ProfileCollapse, &detail))?;
    let n = TUBE_RING;
    let qs = n / 4;
    let quarter = std::f64::consts::FRAC_PI_2;
    let u_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u(quarter * s as f64 / qs as f64, 0.0, quarter))
        .collect();

    let mut k = AuthoredK::default();
    k.record_run_reversals(&[false]);
    let ring_of = |k: &mut AuthoredK, f: &TubeFrame| -> Vec<usize> {
        (0..n)
            .map(|i| k.vertex(f.point(radius, std::f64::consts::TAU * i as f64 / n as f64)))
            .collect()
    };
    let band_loop =
        |r0: &[usize], r1: &[usize], q: usize| -> (Vec<usize>, Vec<EdgeGeom>, Vec<EdgeGeom>) {
            let mut verts = Vec::with_capacity(2 * (qs + 1));
            let mut line_geoms = Vec::with_capacity(2 * (qs + 1));
            let mut arc_geoms = Vec::with_capacity(2 * (qs + 1));
            for s in 0..=qs {
                verts.push(r0[(q * qs + s) % n]);
                let side = s == qs;
                line_geoms.push(if side {
                    EdgeGeom::Line
                } else {
                    EdgeGeom::Conic
                });
                arc_geoms.push(if side {
                    EdgeGeom::Circle
                } else {
                    EdgeGeom::Conic
                });
            }
            for s in (0..=qs).rev() {
                verts.push(r1[(q * qs + s) % n]);
                let side = s == 0;
                line_geoms.push(if side {
                    EdgeGeom::Line
                } else {
                    EdgeGeom::Conic
                });
                arc_geoms.push(if side {
                    EdgeGeom::Circle
                } else {
                    EdgeGeom::Conic
                });
            }
            (verts, line_geoms, arc_geoms)
        };

    let mut frame = start;
    let mut ring = ring_of(&mut k, &frame);
    let first_ring = ring.clone();
    for piece in pieces {
        match piece {
            TubePiece::Line { a, b } => {
                let mut next = frame;
                next.o = add(frame.o, sub(*b, *a));
                let next_ring = ring_of(&mut k, &next);
                for q in 0..4 {
                    let th_a = quarter * q as f64;
                    let net = conic_ruled_arc_net(
                        ConicRingEnd {
                            center: frame.o,
                            rx: radius,
                            ry: radius,
                        },
                        ConicRingEnd {
                            center: next.o,
                            rx: radius,
                            ry: radius,
                        },
                        ConicAxes {
                            ax: frame.ax,
                            ay: frame.ay,
                        },
                        [th_a, th_a + quarter],
                        &u_params,
                    )
                    .ok_or_else(|| refuse(RefusalKind::ProfileCollapse, "tube line band net"))?;
                    let (verts, geoms, _) = band_loop(&ring, &next_ring, q);
                    k.face_with_net(&verts, &geoms, Some(net));
                }
                frame = next;
                ring = next_ring;
            }
            TubePiece::Arc {
                center,
                normal,
                angle,
                ..
            } => {
                let chunks = tube_arc_chunks(*angle);
                let steps = chunks * tube_chunk_steps(angle / chunks as f64);
                let step = angle / steps as f64;
                let piece_start = frame;
                for st in 1..=steps {
                    let next =
                        piece_start.turned(*center, *normal, angle * st as f64 / steps as f64);
                    let next_ring = ring_of(&mut k, &next);
                    for q in 0..4 {
                        let th_a = quarter * q as f64;
                        let net = torus_band_net(
                            &frame,
                            radius,
                            *center,
                            *normal,
                            step,
                            [th_a, th_a + quarter],
                            &u_params,
                        )
                        .ok_or_else(|| refuse(RefusalKind::ProfileCollapse, "tube arc band net"))?;
                        let (verts, _, geoms) = band_loop(&ring, &next_ring, q);
                        k.face_with_net(&verts, &geoms, Some(net));
                    }
                    frame = next;
                    ring = next_ring;
                }
            }
        }
    }
    if !emit_conic_disk_cap_ogrid(
        &mut k,
        ConicRingEnd {
            center: start.o,
            rx: radius,
            ry: radius,
        },
        ConicAxes {
            ax: start.ax,
            ay: start.ay,
        },
        &first_ring,
        0.0,
        EdgeGeom::Conic,
        true,
    ) || !emit_conic_disk_cap_ogrid(
        &mut k,
        ConicRingEnd {
            center: frame.o,
            rx: radius,
            ry: radius,
        },
        ConicAxes {
            ax: frame.ax,
            ay: frame.ay,
        },
        &ring,
        0.0,
        EdgeGeom::Conic,
        false,
    ) {
        return Err(refuse(RefusalKind::ProfileCollapse, "tube end cap"));
    }
    orient_outward(&mut k);
    // The measured volume is K's inscribed strip polyhedron: within a few
    // percent below the exact Pappus volume at these chord steps.
    let exact = tube_volume(radius, (*x_dir, *y_dir), pieces)
        .map_err(|_| refuse(RefusalKind::ProfileCollapse, "tube volume"))?;
    Ok(LeafBuilt {
        k,
        chi: 2,
        volume: [0.9 * exact, 1.01 * exact],
        probes: Vec::new(),
    })
}
