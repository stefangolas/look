#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Prism / SectionPrism / TrimPrism leaf family (RZ-22a, absorbing RZ-22c).
//!
//! Prism caps are authored from the section curve: the profile loop is
//! ear-clipped (a single ring) or matched into a cap strip between the outer
//! ring and each hole. Every cap boundary edge is the SAME edge object as the
//! side wall that shares it, and every vertical side edge is shared by its two
//! adjacent walls (D7 identity). The prism conics (circle/ellipse/arc edges)
//! keep their carrier class on the authored edges as the rational-fallback
//! data RZ-40's `Carrier` classifies; the realized boundary is the authored
//! discretization of that carrier, never a tolerance match.
//!
//! A `TrimPrism`'s recorded `trim_curve` completes the authored boundary: the
//! leaf is the prism over the profile's line edges plus the spline run, so the
//! realized solid is the trimmed prism, not the chord prism of the profile
//! alone (RZ-70). The recorded pullback net stays the binding's volume-carrier
//! data; the leaf boundary is the recorded curve, never a resampling.

use truck_epistemics::realize::RefusalKind;
use truck_shapeops::boolean::nary::{CarrierProjection, RationalNet};

use crate::bd_bridge::{ProfileEdge, SolidSpec};

use super::{
    AuthoredK, Cause, ConicAxes, ConicRingEnd, CorrespondenceRecord, EdgeGeom, LeafBuilt, P3,
    RING_SEGMENTS, SplitParameter, conic_arc_u, conic_ruled_arc_net, earclip_checked,
    emit_conic_disk_cap_ogrid, inconclusive, is_simple_2d, orient_outward, refuse,
};

/// The relative margin `tau` that guards the correspondence argmin against
/// ulp-level input perturbation (RZ-37).
///
/// The cost `T` is a sum of squared point distances, so its unit is model
/// extent squared times the number of dense points. `1e-9` of that scale is
/// orders of magnitude above one ulp of an f64 coordinate (`2^-52 ~ 2.2e-16`,
/// accumulated over at most a few hundred points) and orders below any real
/// geometric distinction between two candidate seam origins. A true tie
/// therefore refuses `CorrespondenceAmbiguous` instead of letting a last-bit
/// difference decide the authoring. The constant is pre-registered and is
/// never tuned to change an outcome.
pub(crate) const CORRESPONDENCE_MARGIN_REL: f64 = 1.0e-9;

/// Fraction comparison epsilon for the pre-registered insertion landmarks.
/// This only recognizes that an insertion parameter lands on an already
/// recorded landmark (so no duplicate split is authored); it never decides
/// correspondence or geometry.
const LANDMARK_EPS: f64 = 1.0e-12;

/// The exact rational net of one planar cap triangle (RZ-69): the affine map
/// `S(u, v) = a + u (b - a) + v (c - b)` over the loop parameters
/// `[(0,0), (1,0), (1,1)]`. Its degree-`(1,1)` control net is the
/// parallelogram `[a, b, a + c - b, c]` (all weights one), so every loop edge
/// is the straight chord at uniform speed, including the interior diagonal
/// `u = v` (`a -> c`) that the adjacent ear-clip triangle shares, and the
/// Jacobian is constant and nonzero.
///
/// The earlier collapsed row `[a, b, c, c]` mapped that diagonal to
/// `(1-t)^2 a + t(1-t) b + t c`, a curve bowed toward `b`: the two triangles
/// sharing a diagonal then disagreed on its position (edge-side gaps up to
/// 0.98 mm on suspension_front#75).
fn triangle_net(a: P3, b: P3, c: P3) -> Option<RationalNet> {
    let d = [a[0] + c[0] - b[0], a[1] + c[1] - b[1], a[2] + c[2] - b[2]];
    RationalNet::from_parts(
        1,
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0, 1.0],
        vec![a, b, d, c],
        vec![1.0; 4],
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
    )
}

/// The carrier tag of each cap-triangle loop edge. A ring-boundary edge is
/// shared with a side wall and keeps `Line` (the side quads are unchanged); an
/// ear-clip interior diagonal names the authored triangle net's family
/// (`Spline`), exactly as the mono-42 cap's spline-classed ring edges route its
/// cap to the face-local net path. A tag never changes a shared edge's object.
fn cap_triangle_geoms(tri: &[usize; 3], m: usize) -> [EdgeGeom; 3] {
    let mut geoms = [EdgeGeom::Line; 3];
    for (slot, geom) in geoms.iter_mut().enumerate() {
        let a = tri[slot];
        let b = tri[(slot + 1) % 3];
        let on_ring = b == (a + 1) % m || a == (b + 1) % m;
        if !on_ring {
            *geom = EdgeGeom::Spline;
        }
    }
    geoms
}

/// Builds a prism-family `K`.
pub(crate) fn build(spec: &SolidSpec) -> Result<LeafBuilt, Cause> {
    let single_caps = std::env::var_os("LOOK_EARCLIP_CAPS").is_none();
    match spec {
        SolidSpec::Prism {
            profile,
            amount,
            both,
        } => prism(profile, &[], *amount, *both, single_caps),
        SolidSpec::SectionPrism {
            profile,
            holes,
            amount,
            both,
        } => prism(profile, holes, *amount, *both, single_caps),
        SolidSpec::TrimPrism {
            profile,
            amount,
            both,
            trim_curve,
            ..
        } => trim_prism(profile, trim_curve, *amount, *both),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Lathe { .. }
        | SolidSpec::SectionLathe { .. }
        | SolidSpec::Loft { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. } => Err(refuse(
            RefusalKind::ProfileCollapse,
            "prism builder dispatched a non-prism recipe",
        )),
    }
}

/// Builds the recorded trim composition: the base line profile plus the
/// recorded spline run `trim_curve` closes the authored boundary, so the leaf
/// is the prism over that boundary rather than the chord prism of the line
/// profile alone (RZ-70, stage 2 of RZ-69).
///
/// The door closes a recorded spline outline on its first sample; when the
/// line profile already supplies the rest of the boundary, that appended
/// closing sample is not a boundary segment and is dropped (the chaining
/// relation then closes the ring on the line profile's first vertex). An empty
/// `trim_curve` is the stage-1 chord-prism row and keeps the landed path.
///
/// `trim_net` is the pullback net the binding's certified volume arm consumes;
/// the leaf boundary is the recorded curve itself, never a sampled guess.
fn trim_prism(
    outer: &[ProfileEdge],
    trim_curve: &[[f64; 3]],
    amount: f64,
    both: bool,
) -> Result<LeafBuilt, Cause> {
    if trim_curve.is_empty() {
        return prism(outer, &[], amount, both, false);
    }
    let mut curve = trim_curve.to_vec();
    if !outer.is_empty() && curve.len() >= 2 && curve.first() == curve.last() {
        curve.pop();
    }
    let mut boundary = outer.to_vec();
    boundary.push(ProfileEdge::Spline {
        points: curve,
        net: None,
    });
    prism(&boundary, &[], amount, both, false)
}

/// The extrusion slab along the profile normal, as build123d reads the
/// amount: `both` is symmetric in |amount|; a negative amount extrudes in the
/// opposite direction (the same convention as the bridge's offset rings).
fn slab(amount: f64, both: bool) -> (f64, f64) {
    if both {
        (-amount.abs(), amount.abs())
    } else if amount > 0.0 {
        (0.0, amount)
    } else {
        (amount, 0.0)
    }
}

fn quad_is_strictly_convex(q: &[(f64, f64)]) -> bool {
    if q.len() != 4 {
        return false;
    }
    let mut sign = 0.0_f64;
    for i in 0..4 {
        let a = q[i];
        let b = q[(i + 1) % 4];
        let c = q[(i + 2) % 4];
        let z = (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0);
        if z.abs() <= f64::MIN_POSITIVE {
            return false;
        }
        if sign == 0.0 {
            sign = z;
        } else if sign * z < 0.0 {
            return false;
        }
    }
    true
}

/// Exact 4-quarter rational conic prism builder for a single-`Circle` or
/// single-`Ellipse` outer profile (with 0 holes, or 1 coplanar circular hole).
/// Cuts circular prisms from 94 faces -> 14 faces and circular hollow tubes
/// from 128 faces -> 16 faces with zero shared-edge side gap.
fn try_conic_prism(
    outer: &[ProfileEdge],
    holes: &[Vec<ProfileEdge>],
    amount: f64,
    both: bool,
) -> Option<Result<LeafBuilt, Cause>> {
    if !(amount.is_finite() && amount != 0.0) || RING_SEGMENTS % 4 != 0 {
        return None;
    }
    let (center, ax, ay, n, rx, ry) = match outer {
        [
            ProfileEdge::Circle {
                center,
                radius,
                normal,
            },
        ] => {
            if !(*radius > 0.0 && radius.is_finite()) {
                return None;
            }
            let n = unit(*normal)?;
            let (ax, ay) = in_plane(n);
            (*center, ax, ay, n, *radius, *radius)
        }
        [
            ProfileEdge::Ellipse {
                center,
                x_radius,
                y_radius,
                normal,
                x_dir,
            },
        ] => {
            if !(*x_radius > 0.0 && *y_radius > 0.0 && x_radius.is_finite() && y_radius.is_finite())
            {
                return None;
            }
            let n = unit(*normal)?;
            let ax = unit(*x_dir)?;
            let ay = cross(n, ax);
            if !(dot(ay, ay) > 0.5) {
                return None;
            }
            (*center, ax, ay, n, *x_radius, *y_radius)
        }
        _ => return None,
    };

    let (off0, off1) = slab(amount, both);
    let steps = RING_SEGMENTS;
    let qs = steps / 4;
    let c0 = add(center, scale(n, off0));
    let c1 = add(center, scale(n, off1));
    let u_params: Vec<f64> = (0..=qs)
        .map(|s| {
            let th = (s as f64) * std::f64::consts::FRAC_PI_2 / (qs as f64);
            conic_arc_u(th, 0.0, std::f64::consts::FRAC_PI_2)
        })
        .collect();

    let pt = |c: P3, rx: f64, ry: f64, th: f64| -> P3 {
        let (s, co) = th.sin_cos();
        add(c, add(scale(ax, rx * co), scale(ay, ry * s)))
    };

    if holes.is_empty() {
        let mut k = AuthoredK::default();
        k.record_run_reversals(&[false]);
        let mut r0 = Vec::with_capacity(steps);
        let mut r1 = Vec::with_capacity(steps);
        for st in 0..steps {
            let th = 2.0 * std::f64::consts::PI * (st as f64) / (steps as f64);
            r0.push(k.vertex(pt(c0, rx, ry, th)));
            r1.push(k.vertex(pt(c1, rx, ry, th)));
        }
        let wall_h = (off1 - off0).abs().max(1.0e-6);
        let wall_arc = (0.5 * (rx + ry) * std::f64::consts::FRAC_PI_2).max(1.0e-6);
        for q in 0..4 {
            let th_a = (q as f64) * std::f64::consts::FRAC_PI_2;
            let th_b = th_a + std::f64::consts::FRAC_PI_2;
            let net = conic_ruled_arc_net(
                ConicRingEnd { center: c0, rx, ry },
                ConicRingEnd { center: c1, rx, ry },
                ConicAxes { ax, ay },
                [th_a, th_b],
                &u_params,
            )?;
            let mut verts = Vec::with_capacity(2 * (qs + 1));
            let mut geoms = Vec::with_capacity(2 * (qs + 1));
            for s in 0..=qs {
                verts.push(r0[(q * qs + s) % steps]);
                geoms.push(if s < qs {
                    EdgeGeom::Conic
                } else {
                    EdgeGeom::Line
                });
            }
            for s in (0..=qs).rev() {
                verts.push(r1[(q * qs + s) % steps]);
                geoms.push(if s > 0 {
                    EdgeGeom::Conic
                } else {
                    EdgeGeom::Line
                });
            }
            let tag = Some((
                q as u32,
                CarrierProjection::SpanUv {
                    lo: [0.0, 0.0],
                    hi: [wall_arc, wall_h],
                },
            ));
            k.face_with_net_and_carrier(&verts, &geoms, Some(net), tag);
        }
        if !emit_conic_disk_cap_ogrid(
            &mut k,
            ConicRingEnd { center: c1, rx, ry },
            ConicAxes { ax, ay },
            &r1,
            0.0,
            EdgeGeom::Conic,
            false,
        ) || !emit_conic_disk_cap_ogrid(
            &mut k,
            ConicRingEnd { center: c0, rx, ry },
            ConicAxes { ax, ay },
            &r0,
            0.0,
            EdgeGeom::Conic,
            true,
        ) {
            return None;
        }
        orient_outward(&mut k);
        let wm = (off0 + off1) * 0.5;
        let mid = add(center, scale(n, wm));
        let far = add(c1, scale(n, 1.0e3));
        // Polygon area of the 32-gon inscribed ellipse matches `k.signed_volume()`.
        let poly_area =
            0.5 * (steps as f64) * (2.0 * std::f64::consts::PI / (steps as f64)).sin() * rx * ry;
        let vol = poly_area * (off1 - off0).abs();
        let slack = vol.abs() * 1.0e-6;
        return Some(Ok(LeafBuilt {
            k,
            chi: 2,
            volume: [vol - slack, vol + slack],
            probes: vec![mid, far],
        }));
    }

    if holes.len() == 1 {
        let [
            ProfileEdge::Circle {
                center: h_center,
                radius: h_rad,
                normal: h_norm,
            },
        ] = holes[0].as_slice()
        else {
            return None;
        };
        // Only apply exact circle-in-circle tube when outer is also a circle
        // and the hole is coplanar and strictly inside the outer circle.
        if (rx - ry).abs() > 1.0e-12 || !(*h_rad > 0.0 && h_rad.is_finite()) {
            return None;
        }
        let hn = unit(*h_norm)?;
        if dot(n, hn).abs() < 1.0 - 1.0e-9 {
            return None;
        }
        let d = sub(*h_center, center);
        if dot(d, n).abs() > 1.0e-6 * rx.max(1.0) {
            return None;
        }
        let in_plane_dist = (dot(d, ax).powi(2) + dot(d, ay).powi(2)).sqrt();
        if in_plane_dist + *h_rad >= rx * (1.0 - 1.0e-6) {
            return None;
        }
        let hc0 = add(*h_center, scale(n, off0));
        let hc1 = add(*h_center, scale(n, off1));
        let mut k = AuthoredK::default();
        k.record_run_reversals(&[false]);
        let mut r0 = Vec::with_capacity(steps);
        let mut r1 = Vec::with_capacity(steps);
        let mut h0 = Vec::with_capacity(steps);
        let mut h1 = Vec::with_capacity(steps);
        for st in 0..steps {
            let th = 2.0 * std::f64::consts::PI * (st as f64) / (steps as f64);
            r0.push(k.vertex(pt(c0, rx, rx, th)));
            r1.push(k.vertex(pt(c1, rx, rx, th)));
            h0.push(k.vertex(pt(hc0, *h_rad, *h_rad, th)));
            h1.push(k.vertex(pt(hc1, *h_rad, *h_rad, th)));
        }
        let wall_h = (off1 - off0).abs().max(1.0e-6);
        let outer_arc = (rx * std::f64::consts::FRAC_PI_2).max(1.0e-6);
        let inner_arc = ((*h_rad) * std::f64::consts::FRAC_PI_2).max(1.0e-6);
        let mut next_cid = 0u32;
        for q in 0..4 {
            let th_a = (q as f64) * std::f64::consts::FRAC_PI_2;
            let th_b = th_a + std::f64::consts::FRAC_PI_2;
            let axes = ConicAxes { ax, ay };
            // Outer wall (r0 -> r1).
            let outer_net = conic_ruled_arc_net(
                ConicRingEnd {
                    center: c0,
                    rx,
                    ry: rx,
                },
                ConicRingEnd {
                    center: c1,
                    rx,
                    ry: rx,
                },
                axes,
                [th_a, th_b],
                &u_params,
            )?;
            // Inner wall (h1 -> h0 so normal faces into the void).
            let inner_net = conic_ruled_arc_net(
                ConicRingEnd {
                    center: hc1,
                    rx: *h_rad,
                    ry: *h_rad,
                },
                ConicRingEnd {
                    center: hc0,
                    rx: *h_rad,
                    ry: *h_rad,
                },
                axes,
                [th_a, th_b],
                &u_params,
            )?;
            // Top annulus cap (r1 -> h1 so normal faces +n).
            let top_net = conic_ruled_arc_net(
                ConicRingEnd {
                    center: c1,
                    rx,
                    ry: rx,
                },
                ConicRingEnd {
                    center: hc1,
                    rx: *h_rad,
                    ry: *h_rad,
                },
                axes,
                [th_a, th_b],
                &u_params,
            )?;
            // Bottom annulus cap (h0 -> r0 so normal faces -n).
            let bot_net = conic_ruled_arc_net(
                ConicRingEnd {
                    center: hc0,
                    rx: *h_rad,
                    ry: *h_rad,
                },
                ConicRingEnd {
                    center: c0,
                    rx,
                    ry: rx,
                },
                axes,
                [th_a, th_b],
                &u_params,
            )?;
            let emit_band = |k: &mut AuthoredK,
                             bot_ring: &[usize],
                             top_ring: &[usize],
                             net: RationalNet,
                             tag: Option<(u32, CarrierProjection)>| {
                let mut verts = Vec::with_capacity(2 * (qs + 1));
                let mut geoms = Vec::with_capacity(2 * (qs + 1));
                for s in 0..=qs {
                    verts.push(bot_ring[(q * qs + s) % steps]);
                    geoms.push(if s < qs {
                        EdgeGeom::Conic
                    } else {
                        EdgeGeom::Line
                    });
                }
                for s in (0..=qs).rev() {
                    verts.push(top_ring[(q * qs + s) % steps]);
                    geoms.push(if s > 0 {
                        EdgeGeom::Conic
                    } else {
                        EdgeGeom::Line
                    });
                }
                k.face_with_net_and_carrier(&verts, &geoms, Some(net), tag);
            };
            let outer_cid = next_cid;
            next_cid += 1;
            let inner_cid = next_cid;
            next_cid += 1;
            emit_band(
                &mut k,
                &r0,
                &r1,
                outer_net,
                Some((
                    outer_cid,
                    CarrierProjection::SpanUv {
                        lo: [0.0, 0.0],
                        hi: [outer_arc, wall_h],
                    },
                )),
            );
            emit_band(
                &mut k,
                &h1,
                &h0,
                inner_net,
                Some((
                    inner_cid,
                    CarrierProjection::SpanUv {
                        lo: [0.0, 0.0],
                        hi: [inner_arc, wall_h],
                    },
                )),
            );
            emit_band(&mut k, &r1, &h1, top_net, None);
            emit_band(&mut k, &h0, &r0, bot_net, None);
        }
        orient_outward(&mut k);
        let wm = (off0 + off1) * 0.5;
        let mid_r = 0.5 * (rx + *h_rad);
        let mid = add(center, add(scale(ax, mid_r), scale(n, wm)));
        let far = add(c1, scale(n, 1.0e3));
        let hole_probe = add(*h_center, scale(n, wm));
        let poly_scale = 0.5 * (steps as f64) * (2.0 * std::f64::consts::PI / (steps as f64)).sin();
        let vol = poly_scale * (rx * rx - (*h_rad) * (*h_rad)) * (off1 - off0).abs();
        let slack = vol.abs() * 1.0e-6;
        return Some(Ok(LeafBuilt {
            k,
            chi: 0,
            volume: [vol - slack, vol + slack],
            probes: vec![mid, far, hole_probe],
        }));
    }

    None
}

/// The index of a ring point where the ring turns straight back along itself
/// (its two edges anti-parallel): a zero-width spike, whose two sides would
/// be two coincident faces of the extrusion.
fn doubles_back(ring: &[P3]) -> Option<usize> {
    let n = ring.len();
    if n < 3 {
        return None;
    }
    (0..n).find(|&k| {
        let (a, b, c) = (ring[(k + n - 1) % n], ring[k], ring[(k + 1) % n]);
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - b[0], c[1] - b[1], c[2] - b[2]];
        let dot = e1[0] * e2[0] + e1[1] * e2[1] + e1[2] * e2[2];
        let cross = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        let sine = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
        let lengths = (e1[0] * e1[0] + e1[1] * e1[1] + e1[2] * e1[2]).sqrt()
            * (e2[0] * e2[0] + e2[1] * e2[1] + e2[2] * e2[2]).sqrt();
        lengths > 0.0 && dot < 0.0 && sine <= 1.0e-9 * lengths
    })
}

fn prism(
    outer: &[ProfileEdge],
    holes: &[Vec<ProfileEdge>],
    amount: f64,
    both: bool,
    single_polygon_caps: bool,
) -> Result<LeafBuilt, Cause> {
    if !(amount.is_finite() && amount != 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "prism has a zero or non-finite extrusion amount",
        ));
    }
    let outer_ring = profile_ring(outer);
    for ring in std::iter::once(&outer_ring.pts).chain(
        holes
            .iter()
            .map(|hole| profile_ring(hole).pts)
            .collect::<Vec<_>>()
            .iter(),
    ) {
        if let Some(at) = doubles_back(ring) {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                &format!("prism profile doubles back on itself at point {at}"),
            ));
        }
    }
    if single_polygon_caps {
        if let Some(res) = try_conic_prism(outer, holes, amount, both) {
            return res;
        }
    }
    let mut op = outer_ring.pts;
    let og = outer_ring.geoms;
    let run_reversals = outer_ring.run_reversals;
    if op.len() < 3 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "prism profile has fewer than three points",
        ));
    }
    let plane = plane_of(&op).ok_or_else(|| {
        refuse(
            RefusalKind::ProfileCollapse,
            "prism profile is degenerate (no plane normal)",
        )
    })?;
    if signed_area(&op, &plane) < 0.0 {
        op.reverse();
    }
    let q: Vec<(f64, f64)> = op.iter().map(|p| plane.project(*p)).collect();

    let (off0, off1) = slab(amount, both);

    let mut k = AuthoredK::default();
    k.record_run_reversals(&run_reversals);
    let ring = |k: &mut AuthoredK, pts: &[P3], off: f64| -> Vec<usize> {
        pts.iter()
            .map(|p| k.vertex(add(*p, scale(plane.n, off))))
            .collect()
    };
    let r0 = ring(&mut k, &op, off0);
    let r1 = ring(&mut k, &op, off1);
    let m = op.len();
    for i in 0..m {
        let j = (i + 1) % m;
        k.face(&[r0[i], r0[j], r1[j], r1[i]], &[EdgeGeom::Line; 4]);
    }

    if holes.is_empty() {
        let emit_single_cap = single_polygon_caps && (m != 4 || quad_is_strictly_convex(&q));
        if emit_single_cap {
            if !is_simple_2d(&q) {
                return Err(inconclusive(
                    RefusalKind::Conditioning,
                    "prism cap profile is self-intersecting",
                ));
            }
            let cap_geoms = vec![EdgeGeom::Line; m];
            k.face(&r1, &cap_geoms);
            let mut r0_rev = r0.clone();
            r0_rev.reverse();
            k.face(&r0_rev, &cap_geoms);
        } else {
            for tri in earclip_checked(&q)? {
                let geoms = cap_triangle_geoms(&tri, m);
                let top = [
                    add(op[tri[0]], scale(plane.n, off1)),
                    add(op[tri[1]], scale(plane.n, off1)),
                    add(op[tri[2]], scale(plane.n, off1)),
                ];
                k.face_with_net(
                    &[r1[tri[0]], r1[tri[1]], r1[tri[2]]],
                    &geoms,
                    triangle_net(top[0], top[1], top[2]),
                );
                let bottom_loop = [tri[2], tri[1], tri[0]];
                let bottom_geoms = cap_triangle_geoms(&bottom_loop, m);
                let bottom = [
                    add(op[bottom_loop[0]], scale(plane.n, off0)),
                    add(op[bottom_loop[1]], scale(plane.n, off0)),
                    add(op[bottom_loop[2]], scale(plane.n, off0)),
                ];
                k.face_with_net(
                    &[r0[bottom_loop[0]], r0[bottom_loop[1]], r0[bottom_loop[2]]],
                    &bottom_geoms,
                    triangle_net(bottom[0], bottom[1], bottom[2]),
                );
            }
        }
    } else if holes.len() == 1 {
        let (hp, _hg) = profile_points(&holes[0]);
        if hp.len() != m {
            return Err(refuse(
                RefusalKind::ProfileCorrespondenceMismatch,
                "section prism cap strip needs the hole ring to have the same point count as the outer ring",
            ));
        }
        let h0 = ring(&mut k, &hp, off0);
        let h1 = ring(&mut k, &hp, off1);
        for i in 0..m {
            let j = (i + 1) % m;
            // The hole wall faces into the void (reverse of the outer wall).
            k.face(&[h0[i], h1[i], h1[j], h0[j]], &[EdgeGeom::Line; 4]);
        }
        let mut emitted_half_annulus = false;
        if single_polygon_caps && m >= 4 {
            let hq: Vec<(f64, f64)> = hp.iter().map(|p| plane.project(*p)).collect();
            let half = m / 2;
            let mut qa = Vec::with_capacity(2 * (half + 1));
            for i in 0..=half {
                qa.push(q[i]);
            }
            for i in (0..=half).rev() {
                qa.push(hq[i]);
            }
            let mut qb = Vec::with_capacity(2 * (m - half + 1));
            for i in half..m {
                qb.push(q[i]);
            }
            qb.push(q[0]);
            qb.push(hq[0]);
            for i in (half..m).rev() {
                qb.push(hq[i]);
            }
            if is_simple_2d(&qa) && is_simple_2d(&qb) {
                let mut top_a = Vec::with_capacity(qa.len());
                let mut bot_a = Vec::with_capacity(qa.len());
                for i in 0..=half {
                    top_a.push(r1[i]);
                    bot_a.push(h0[i]);
                }
                for i in (0..=half).rev() {
                    top_a.push(h1[i]);
                    bot_a.push(r0[i]);
                }
                let mut top_b = Vec::with_capacity(qb.len());
                let mut bot_b = Vec::with_capacity(qb.len());
                for i in half..m {
                    top_b.push(r1[i]);
                    bot_b.push(h0[i]);
                }
                top_b.push(r1[0]);
                top_b.push(h1[0]);
                bot_b.push(h0[0]);
                bot_b.push(r0[0]);
                for i in (half..m).rev() {
                    top_b.push(h1[i]);
                    bot_b.push(r0[i]);
                }
                let ga = vec![EdgeGeom::Line; top_a.len()];
                let gb = vec![EdgeGeom::Line; top_b.len()];
                k.face(&top_a, &ga);
                k.face(&top_b, &gb);
                k.face(&bot_a, &ga);
                k.face(&bot_b, &gb);
                emitted_half_annulus = true;
            }
        }
        if !emitted_half_annulus {
            for i in 0..m {
                let j = (i + 1) % m;
                // The two annulus caps.
                k.face(&[r0[i], r0[j], h0[j], h0[i]], &[EdgeGeom::Line; 4]);
                k.face(&[r1[i], h1[i], h1[j], r1[j]], &[EdgeGeom::Line; 4]);
            }
        }
    } else {
        return Err(refuse(
            RefusalKind::ProfileCorrespondenceMismatch,
            "section prism with more than one hole is not authored yet",
        ));
    }

    orient_outward(&mut k);
    let _ = og;

    let (uc, vc) = centroid_2d(&q);
    let wm = (off0 + off1) * 0.5;
    let mid = plane.point(uc, vc, wm);
    let far = add(plane.point(0.0, 0.0, off1), scale(plane.n, 1.0e3));
    let mut probes = vec![mid, far];
    if let Some(hole) = holes.first() {
        let (hp, _) = profile_points(hole);
        let hq: Vec<(f64, f64)> = hp.iter().map(|p| plane.project(*p)).collect();
        let (hu, hv) = centroid_2d(&hq);
        probes.push(plane.point(hu, hv, wm));
    }

    let area = planar_area(&q);
    let vol = area * (off1 - off0).abs();
    // The authored volume is exact for the closed polyhedral boundary; the
    // realized signed volume is the same quantity summed triangle-wise, so the
    // bracket carries only the f64 accumulation slack of that summation (the
    // 49-gon trimmed sill moves by a few ulps at this coordinate scale).
    let slack = vol.abs() * f64::EPSILON * 64.0;
    Ok(LeafBuilt {
        k,
        chi: 2,
        volume: [vol - slack, vol + slack],
        probes,
    })
}

/// The prism's own membership predicate: inside the extrusion slab and inside
/// the outer ring but outside every hole.
pub(crate) fn contains(spec: &SolidSpec, p: P3) -> Option<bool> {
    let (outer, holes, amount, both) = match spec {
        SolidSpec::Prism {
            profile,
            amount,
            both,
        } => (profile, &[][..], *amount, *both),
        SolidSpec::SectionPrism {
            profile,
            holes,
            amount,
            both,
        } => (profile, &holes[..], *amount, *both),
        SolidSpec::TrimPrism {
            profile,
            amount,
            both,
            ..
        } => (profile, &[][..], *amount, *both),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Lathe { .. }
        | SolidSpec::SectionLathe { .. }
        | SolidSpec::Loft { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. } => return None,
    };
    let (op, _) = profile_points(outer);
    let plane = plane_of(&op)?;
    let w = dot(sub(p, plane.origin), plane.n);
    let (wlo, whi) = slab(amount, both);
    if w < wlo || w > whi {
        return Some(false);
    }
    let uv = plane.project(p);
    let q: Vec<(f64, f64)> = op.iter().map(|x| plane.project(*x)).collect();
    if !point_in_polygon(&q, uv) {
        return Some(false);
    }
    for hole in holes {
        let (hp, _) = profile_points(hole);
        let hq: Vec<(f64, f64)> = hp.iter().map(|x| plane.project(*x)).collect();
        if point_in_polygon(&hq, uv) {
            return Some(false);
        }
    }
    Some(true)
}

/// A planar frame: a point, a unit normal and a right-handed in-plane basis
/// (`e1 x e2 = n`).
struct Plane {
    origin: P3,
    n: P3,
    e1: P3,
    e2: P3,
}

impl Plane {
    fn project(&self, p: P3) -> (f64, f64) {
        let d = sub(p, self.origin);
        (dot(d, self.e1), dot(d, self.e2))
    }

    fn point(&self, u: f64, v: f64, w: f64) -> P3 {
        let mut q = self.origin;
        let qe1 = scale(self.e1, u);
        let qe2 = scale(self.e2, v);
        let qn = scale(self.n, w);
        q = add(q, qe1);
        q = add(q, qe2);
        add(q, qn)
    }
}

fn plane_of(pts: &[P3]) -> Option<Plane> {
    let n = unit(newell(pts))?;
    let origin = *pts.first()?;
    let seed = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let e1 = unit(cross(n, seed))?;
    let e2 = cross(n, e1);
    Some(Plane { origin, n, e1, e2 })
}

fn signed_area(pts: &[P3], plane: &Plane) -> f64 {
    let q: Vec<(f64, f64)> = pts.iter().map(|p| plane.project(*p)).collect();
    planar_area_signed(&q)
}

/// One authored station ring assembled from recorded profile edges: the closed
/// 3-D polyline (the closing duplicate removed), the carrier class of each
/// resulting segment, whether the recorded runs chain into a closed ring, and
/// the per-run reverse flags (RZ-36).
pub(crate) struct ProfileRing {
    pub(crate) pts: Vec<P3>,
    pub(crate) geoms: Vec<EdgeGeom>,
    pub(crate) closed: bool,
    pub(crate) run_reversals: Vec<bool>,
}

/// Assembles recorded profile edges into one station ring.
///
/// A recorded run whose start does not meet the running ring's end but whose
/// END does is re-represented in the opposite traversal -- the exact
/// reorientation `bd_bridge::spline_math::orient_profile_ring` performs for the
/// boundary path. The points are reversed, never resampled. A run that neither
/// starts nor ends at the running end is kept as recorded (the open-chain
/// fallback), so a genuine seam-origin problem still refuses downstream.
///
/// The seam between two chaining runs is ONE ring vertex: the next run's first
/// point is not appended a second time. That is the chaining relation, not a
/// coordinate-equality interning pass over the ring (D7).
pub(crate) fn profile_ring(edges: &[ProfileEdge]) -> ProfileRing {
    let mut pts: Vec<P3> = Vec::new();
    let mut geoms: Vec<EdgeGeom> = Vec::new();
    let mut run_reversals: Vec<bool> = Vec::with_capacity(edges.len());
    let mut first: Option<P3> = None;
    let mut end: Option<P3> = None;
    let mut chained = true;
    for (mut run, geom) in station_points(edges) {
        if run.is_empty() {
            run_reversals.push(false);
            chained = false;
            continue;
        }
        let mut reversed = false;
        let mut joins_previous = false;
        if let Some(previous_end) = end {
            if run.first() == Some(&previous_end) {
                joins_previous = true;
            } else if run.last() == Some(&previous_end) {
                run.reverse();
                reversed = true;
                joins_previous = true;
            } else {
                chained = false;
            }
        }
        if first.is_none() {
            first = run.first().copied();
        }
        for (i, p) in run.iter().enumerate() {
            // The seam point is the same ring vertex, not an appended copy:
            // the chaining relation (not a coordinate search) is the identity.
            if i == 0 && joins_previous {
                continue;
            }
            pts.push(*p);
            geoms.push(geom);
        }
        end = run.last().copied();
        run_reversals.push(reversed);
    }
    if pts.len() >= 2 && pts.first() == pts.last() {
        pts.pop();
        let _ = geoms.pop();
    }
    geoms.truncate(pts.len());
    while geoms.len() < pts.len() {
        let fallback = geoms.last().copied().unwrap_or(EdgeGeom::Line);
        geoms.push(fallback);
    }
    // A whole conic is self-closed by construction; every other ring closes
    // only when all recorded runs chained and the last end meets the first
    // point (the authored chord is otherwise a `Line` wrap).
    let whole_conic = matches!(
        edges,
        [ProfileEdge::Circle { .. }] | [ProfileEdge::Ellipse { .. }]
    );
    let closed = if whole_conic {
        true
    } else {
        chained && pts.len() >= 3 && first.is_some() && end == first
    };
    ProfileRing {
        pts,
        geoms,
        closed,
        run_reversals,
    }
}

/// Converts recorded profile edges into a closed 3-D polyline plus the carrier
/// class of each resulting segment (conics/splines keep their fallback data).
pub(crate) fn profile_points(edges: &[ProfileEdge]) -> (Vec<P3>, Vec<EdgeGeom>) {
    let ring = profile_ring(edges);
    (ring.pts, ring.geoms)
}

// RZ-37 reconciliation: OCCT 8.0.1 `BRepFill_CompatibleWires` rules (discrete
// origin, polar insertion for closed star-shaped sections, ACR otherwise;
// `CheckCompatibility` defaults ON) as referenced splits of the original run.

/// OCCT's polar rule for closed star-shaped sections, ACR otherwise.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum InsertionRule {
    Polar,
    Acr,
}

/// `inserted[i]` marks a referenced split point, never a new control point.
#[derive(Clone, Debug)]
struct Run {
    original: usize,
    pts: Vec<P3>,
    inserted: Vec<bool>,
    geom: EdgeGeom,
    reversed: bool,
}

#[derive(Clone, Debug)]
struct RingState {
    runs: Vec<Run>,
    closed: bool,
    run_reversals: Vec<bool>,
}

#[derive(Clone, Debug)]
pub(crate) struct ReconciledRing {
    pub(crate) pts: Vec<P3>,
    pub(crate) geoms: Vec<EdgeGeom>,
    pub(crate) closed: bool,
    pub(crate) run_reversals: Vec<bool>,
    pub(crate) candidates: Vec<usize>,
}

/// Reconciled stations plus referenced insertions; loft applies the shift.
pub(crate) struct ReconciledSections {
    pub(crate) rings: Vec<ReconciledRing>,
    pub(crate) insertions: Vec<Vec<SplitParameter>>,
    pub(crate) reordered: bool,
    pub(crate) correspondence: Vec<CorrespondenceRecord>,
    pub(crate) fired: bool,
}

/// The two typed RZ-37 refusal buckets. Loft maps them to the taxonomy's
/// `CorrespondenceAmbiguous` / `RefinementImpossible` cause tags.
#[derive(Clone, Debug)]
pub(crate) enum ReconcileError {
    /// Two candidate origins are separated by at most `tau`.
    Ambiguous {
        station: usize,
        best: f64,
        runner_up: f64,
        tau: f64,
    },
    Impossible {
        station: usize,
        detail: String,
    },
}

fn reverse_run(run: &mut Run) {
    run.pts.reverse();
    run.inserted.reverse();
}

fn run_measure(run: &Run, rule: InsertionRule, centroid: P3) -> f64 {
    if run.pts.len() < 2 {
        return 0.0;
    }
    let mut total = 0.0;
    for i in 1..run.pts.len() {
        total += match rule {
            InsertionRule::Acr => norm(sub(run.pts[i], run.pts[i - 1])),
            InsertionRule::Polar => {
                let a = angle_of(sub(run.pts[i - 1], centroid));
                let b = angle_of(sub(run.pts[i], centroid));
                let d = wrap_angle(b - a);
                d.abs()
            }
        };
    }
    total
}

fn run_fractions(run: &Run, rule: InsertionRule, centroid: P3) -> Vec<f64> {
    let n = run.pts.len();
    let mut out = vec![0.0; n];
    if n < 2 {
        return out;
    }
    let total = run_measure(run, rule, centroid);
    if !(total > f64::MIN_POSITIVE) {
        return out;
    }
    let mut cum = 0.0;
    for i in 1..n {
        cum += match rule {
            InsertionRule::Acr => norm(sub(run.pts[i], run.pts[i - 1])),
            InsertionRule::Polar => {
                let a = angle_of(sub(run.pts[i - 1], centroid));
                let b = angle_of(sub(run.pts[i], centroid));
                wrap_angle(b - a).abs()
            }
        };
        out[i] = cum / total;
    }
    out
}

fn angle_of(v: P3) -> f64 {
    v[1].atan2(v[0])
}

fn wrap_angle(a: f64) -> f64 {
    let mut x = a;
    while x > std::f64::consts::PI {
        x -= 2.0 * std::f64::consts::PI;
    }
    while x <= -std::f64::consts::PI {
        x += 2.0 * std::f64::consts::PI;
    }
    x
}

fn centroid(pts: &[P3]) -> P3 {
    if pts.len() < 3 {
        let mut c = [0.0, 0.0, 0.0];
        for p in pts {
            for axis in 0..3 {
                c[axis] += p[axis];
            }
        }
        return if pts.is_empty() {
            c
        } else {
            scale(c, 1.0 / pts.len() as f64)
        };
    }
    let Some(n) = unit(newell(pts)) else {
        let mut c = [0.0, 0.0, 0.0];
        for p in pts {
            for axis in 0..3 {
                c[axis] += p[axis];
            }
        }
        return scale(c, 1.0 / pts.len() as f64);
    };
    let p0 = pts[0];
    let mut weight = 0.0;
    let mut c = [0.0, 0.0, 0.0];
    for i in 1..pts.len() - 1 {
        let w = dot(cross(sub(pts[i], p0), sub(pts[i + 1], p0)), n);
        let tri = scale(add(add(p0, pts[i]), pts[i + 1]), 1.0 / 3.0);
        c = add(c, scale(tri, w));
        weight += w;
    }
    if weight.abs() <= f64::MIN_POSITIVE {
        let mut mean = [0.0, 0.0, 0.0];
        for p in pts {
            for axis in 0..3 {
                mean[axis] += p[axis];
            }
        }
        return scale(mean, 1.0 / pts.len() as f64);
    }
    scale(c, 1.0 / weight)
}

fn star_shaped(pts: &[P3]) -> bool {
    if pts.len() < 3 {
        return false;
    }
    let c = centroid(pts);
    let mut positive = true;
    let mut negative = true;
    for i in 0..pts.len() {
        let a = angle_of(sub(pts[i], c));
        let b = angle_of(sub(pts[(i + 1) % pts.len()], c));
        let d = wrap_angle(b - a);
        if d <= 0.0 {
            positive = false;
        }
        if d >= 0.0 {
            negative = false;
        }
    }
    positive || negative
}

fn raw_runs(edges: &[ProfileEdge]) -> Vec<Run> {
    let mut runs = Vec::new();
    for (original, (pts, geom)) in station_points(edges).into_iter().enumerate() {
        if pts.is_empty() {
            continue;
        }
        runs.push(Run {
            original,
            inserted: vec![false; pts.len()],
            pts,
            geom,
            reversed: false,
        });
    }
    runs
}

fn assemble_recorded(edges: &[ProfileEdge]) -> (RingState, bool) {
    let mut runs = Vec::new();
    let mut run_reversals = vec![false; edges.len()];
    let mut first: Option<P3> = None;
    let mut end: Option<P3> = None;
    let mut chained = true;
    for (original, (mut pts, geom)) in station_points(edges).into_iter().enumerate() {
        if pts.is_empty() {
            chained = false;
            continue;
        }
        let mut inserted = vec![false; pts.len()];
        let mut reversed = false;
        if let Some(previous_end) = end {
            if pts.first() == Some(&previous_end) {
                // The chaining relation joins the seam by identity.
            } else if pts.last() == Some(&previous_end) {
                pts.reverse();
                inserted.reverse();
                reversed = true;
            } else {
                chained = false;
            }
        }
        if first.is_none() {
            first = pts.first().copied();
        }
        end = pts.last().copied();
        run_reversals[original] = reversed;
        runs.push(Run {
            original,
            pts,
            inserted,
            geom,
            reversed,
        });
    }
    let flat_len = flat_point_count(&runs, false);
    let whole_conic = matches!(
        edges,
        [ProfileEdge::Circle { .. }] | [ProfileEdge::Ellipse { .. }]
    );
    let closed = whole_conic || (chained && flat_len >= 3 && first.is_some() && end == first);
    (
        RingState {
            runs,
            closed,
            run_reversals,
        },
        chained,
    )
}

fn assemble_generalized(edges: &[ProfileEdge]) -> Option<RingState> {
    let raw = raw_runs(edges);
    if raw.is_empty() {
        return None;
    }
    let mut fallback: Option<RingState> = None;
    for start in 0..raw.len() {
        for flip in [false, true] {
            let mut used = vec![false; raw.len()];
            let mut first_run = raw[start].clone();
            if flip {
                reverse_run(&mut first_run);
                first_run.reversed = true;
            }
            let first = *first_run.pts.first()?;
            let mut end = *first_run.pts.last()?;
            used[start] = true;
            let mut runs = vec![first_run];
            let mut complete = true;
            while runs.len() < raw.len() {
                let mut found: Option<(usize, bool)> = None;
                for (j, run) in raw.iter().enumerate() {
                    if used[j] {
                        continue;
                    }
                    if run.pts.first() == Some(&end) {
                        found = Some((j, false));
                        break;
                    }
                    if run.pts.last() == Some(&end) {
                        found = Some((j, true));
                        break;
                    }
                }
                let Some((j, reverse)) = found else {
                    complete = false;
                    break;
                };
                let mut run = raw[j].clone();
                if reverse {
                    reverse_run(&mut run);
                    run.reversed = true;
                }
                end = *run.pts.last()?;
                used[j] = true;
                runs.push(run);
            }
            if !complete {
                continue;
            }
            let mut run_reversals = vec![false; edges.len()];
            for run in &runs {
                run_reversals[run.original] = run.reversed;
            }
            let closed = end == first;
            let state = RingState {
                runs,
                closed,
                run_reversals,
            };
            if closed {
                return Some(state);
            }
            if fallback.is_none() {
                fallback = Some(state);
            }
        }
    }
    fallback
}

fn flat_point_count(runs: &[Run], closed: bool) -> usize {
    let mut pts: Vec<P3> = Vec::new();
    for (r, run) in runs.iter().enumerate() {
        let joins = r > 0 && run.pts.first() == pts.last();
        for (i, p) in run.pts.iter().enumerate() {
            if r > 0 && i == 0 && joins {
                continue;
            }
            pts.push(*p);
        }
    }
    if closed && pts.len() >= 2 && pts.first() == pts.last() {
        pts.pop();
    }
    pts.len()
}

fn flatten_state(state: &RingState) -> ReconciledRing {
    let mut pts: Vec<P3> = Vec::new();
    let mut geoms: Vec<EdgeGeom> = Vec::new();
    let mut inserted: Vec<bool> = Vec::new();
    let mut run_starts: Vec<usize> = Vec::new();
    for (r, run) in state.runs.iter().enumerate() {
        let joins = r > 0 && run.pts.first() == pts.last();
        if r == 0 {
            run_starts.push(0);
        } else if joins {
            run_starts.push(pts.len() - 1);
        } else {
            run_starts.push(pts.len());
        }
        for (i, p) in run.pts.iter().enumerate() {
            if r > 0 && i == 0 && joins {
                continue;
            }
            pts.push(*p);
            geoms.push(run.geom);
            inserted.push(run.inserted[i]);
        }
    }
    if state.closed && pts.len() >= 2 && pts.first() == pts.last() {
        pts.pop();
        geoms.pop();
        inserted.pop();
    }
    let mut candidates = run_starts.clone();
    for (i, was_inserted) in inserted.iter().enumerate() {
        if *was_inserted {
            candidates.push(i);
        }
    }
    candidates.sort_unstable();
    candidates.dedup();
    ReconciledRing {
        pts,
        geoms,
        closed: state.closed,
        run_reversals: state.run_reversals.clone(),
        candidates,
    }
}

fn ring_fractions(ring: &ReconciledRing, state: &RingState, rule: InsertionRule) -> Vec<f64> {
    let c = centroid(&ring.pts);
    let measures: Vec<f64> = state
        .runs
        .iter()
        .map(|run| run_measure(run, rule, c))
        .collect();
    let total: f64 = measures.iter().sum();
    let mut out = Vec::with_capacity(ring.pts.len());
    if !(total > f64::MIN_POSITIVE) {
        return vec![0.0; ring.pts.len()];
    }
    let mut cum = 0.0;
    let mut last: Option<P3> = None;
    for (r, run) in state.runs.iter().enumerate() {
        let local = run_fractions(run, rule, c);
        let joins = r > 0 && run.pts.first() == last.as_ref();
        for (i, _) in run.pts.iter().enumerate() {
            if r > 0 && i == 0 && joins {
                continue;
            }
            out.push((cum + local[i] * measures[r]) / total);
        }
        cum += measures[r];
        last = run.pts.last().copied();
    }
    out.truncate(ring.pts.len());
    out
}

fn run_start_fractions(state: &RingState, rule: InsertionRule) -> Vec<f64> {
    // Use the flat ring points (duplicate seam points removed) so a run split
    // does not bias the polar centroid used for the angular landmarks.
    let c = centroid(&flatten_state(state).pts);
    let measures: Vec<f64> = state
        .runs
        .iter()
        .map(|run| run_measure(run, rule, c))
        .collect();
    let total: f64 = measures.iter().sum();
    if !(total > f64::MIN_POSITIVE) {
        return vec![0.0; state.runs.len()];
    }
    let mut out = Vec::with_capacity(state.runs.len());
    let mut cum = 0.0;
    for measure in measures {
        out.push(cum / total);
        cum += measure;
    }
    out
}

fn nearest_distance(f: f64, landmarks: &[f64]) -> f64 {
    landmarks
        .iter()
        .map(|g| (f - g).abs())
        .fold(f64::INFINITY, f64::min)
}

/// Selects exactly `needed` missing landmarks: biggest gaps first, then
/// subdivide the largest remaining gaps. [`LANDMARK_EPS`] only avoids a
/// duplicate split; it never decides geometry.
fn choose_missing(target: &[f64], reference: &[f64], needed: usize) -> Vec<f64> {
    if needed == 0 {
        return Vec::new();
    }
    let mut candidates: Vec<f64> = reference
        .iter()
        .copied()
        .filter(|f| *f > LANDMARK_EPS && *f < 1.0 - LANDMARK_EPS)
        .filter(|f| nearest_distance(*f, target) > LANDMARK_EPS)
        .collect();
    candidates.sort_by(|a, b| a.total_cmp(b));
    candidates.dedup_by(|a, b| (*a - *b).abs() <= LANDMARK_EPS);
    if candidates.len() > needed {
        candidates.sort_by(|a, b| {
            nearest_distance(*b, target)
                .total_cmp(&nearest_distance(*a, target))
                .then_with(|| a.total_cmp(b))
        });
        candidates.truncate(needed);
        candidates.sort_by(|a, b| a.total_cmp(b));
    }
    while candidates.len() < needed {
        let mut marks = target.to_vec();
        marks.extend(candidates.iter().copied());
        marks.push(0.0);
        marks.push(1.0);
        marks.sort_by(|a, b| a.total_cmp(b));
        let mut best = None;
        for pair in marks.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if b - a <= LANDMARK_EPS {
                continue;
            }
            let gap = b - a;
            if best.map(|(g, _)| gap > g).unwrap_or(true) {
                best = Some((gap, 0.5 * (a + b)));
            }
        }
        match best {
            Some((_, f)) => candidates.push(f),
            None => break,
        }
    }
    candidates.sort_by(|a, b| a.total_cmp(b));
    candidates
}

/// Splits one run at referenced parameters; a split at a recorded point adds
/// no materialized point.
fn split_run(run: &Run, params: &[f64]) -> Result<Vec<Run>, String> {
    if params.is_empty() {
        return Ok(vec![run.clone()]);
    }
    if run.pts.len() < 2 {
        return Err("a degenerate run has no parameter to split".to_string());
    }
    let mut cum = vec![0.0; run.pts.len()];
    for i in 1..run.pts.len() {
        cum[i] = cum[i - 1] + norm(sub(run.pts[i], run.pts[i - 1]));
    }
    let total = *cum.last().unwrap_or(&0.0);
    if !(total > f64::MIN_POSITIVE) {
        return Err("a zero-length run has no parameter to split".to_string());
    }
    let mut point_cuts: Vec<usize> = Vec::new();
    let mut interior: Vec<(usize, f64)> = Vec::new();
    for t in params {
        let d = t * total;
        if d <= f64::MIN_POSITIVE || d >= total - f64::MIN_POSITIVE {
            continue;
        }
        let mut seg = 1usize;
        while seg < cum.len() && cum[seg] < d - LANDMARK_EPS * total {
            seg += 1;
        }
        if seg >= cum.len() {
            continue;
        }
        if (cum[seg] - d).abs() <= LANDMARK_EPS * total {
            if seg > 0 && seg + 1 < run.pts.len() {
                point_cuts.push(seg);
            }
        } else {
            let seg_len = cum[seg] - cum[seg - 1];
            if seg_len <= f64::MIN_POSITIVE {
                return Err("an ill-conditioned run segment has zero length".to_string());
            }
            let u = (d - cum[seg - 1]) / seg_len;
            if !(u > LANDMARK_EPS && u < 1.0 - LANDMARK_EPS) {
                return Err("an insertion is too close to a recorded point".to_string());
            }
            interior.push((seg - 1, u));
        }
    }
    point_cuts.sort_unstable();
    point_cuts.dedup();
    interior.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    interior.dedup_by(|a, b| a.0 == b.0 && (a.1 - b.1).abs() <= LANDMARK_EPS);

    let mut aug_pts: Vec<P3> = vec![run.pts[0]];
    let mut aug_ins: Vec<bool> = vec![run.inserted[0]];
    let mut aug_cut: Vec<bool> = vec![false];
    let mut ii = 0usize;
    for seg in 0..run.pts.len() - 1 {
        while ii < interior.len() && interior[ii].0 == seg {
            let u = interior[ii].1;
            aug_pts.push(lerp(run.pts[seg], run.pts[seg + 1], u));
            aug_ins.push(true);
            aug_cut.push(true);
            ii += 1;
        }
        aug_pts.push(run.pts[seg + 1]);
        aug_ins.push(run.inserted[seg + 1]);
        aug_cut.push(point_cuts.binary_search(&(seg + 1)).is_ok());
    }

    let mut pieces: Vec<Run> = Vec::new();
    let mut start = 0usize;
    for i in 0..aug_pts.len() {
        if aug_cut[i] && i + 1 < aug_pts.len() {
            if i + 1 - start < 2 {
                return Err("a split would author a degenerate run".to_string());
            }
            pieces.push(Run {
                original: run.original,
                pts: aug_pts[start..=i].to_vec(),
                inserted: aug_ins[start..=i].to_vec(),
                geom: run.geom,
                reversed: run.reversed,
            });
            start = i;
        }
    }
    if aug_pts.len() - start < 2 {
        if pieces.is_empty() {
            return Err("a split would author a degenerate run".to_string());
        }
        return Ok(pieces);
    }
    pieces.push(Run {
        original: run.original,
        pts: aug_pts[start..].to_vec(),
        inserted: aug_ins[start..].to_vec(),
        geom: run.geom,
        reversed: run.reversed,
    });
    Ok(pieces)
}

/// Applies referenced insertions, recording the ORIGINAL run and parameter.
fn apply_insertions(
    state: &mut RingState,
    station: usize,
    params: &[f64],
    rule: InsertionRule,
) -> Result<Vec<SplitParameter>, ReconcileError> {
    if params.is_empty() {
        return Ok(Vec::new());
    }
    let c = centroid(&flatten_state(state).pts);
    let measures: Vec<f64> = state
        .runs
        .iter()
        .map(|run| run_measure(run, rule, c))
        .collect();
    let total: f64 = measures.iter().sum();
    if !(total > f64::MIN_POSITIVE) {
        return Err(ReconcileError::Impossible {
            station,
            detail: "the station has zero perimeter/angular measure".to_string(),
        });
    }
    let mut per_run: Vec<Vec<f64>> = vec![Vec::new(); state.runs.len()];
    let mut records = Vec::with_capacity(params.len());
    for f in params {
        let mut found = false;
        let mut running = 0.0;
        for (r, measure) in measures.iter().enumerate() {
            let start = running / total;
            let end = (running + measure) / total;
            if *f > start + LANDMARK_EPS && *f < end - LANDMARK_EPS && *measure > 0.0 {
                let local = (f * total - running) / measure;
                if !(local > LANDMARK_EPS && local < 1.0 - LANDMARK_EPS) {
                    return Err(ReconcileError::Impossible {
                        station,
                        detail: "an insertion parameter is ill-conditioned on its run".to_string(),
                    });
                }
                per_run[r].push(local);
                records.push(SplitParameter {
                    run: state.runs[r].original,
                    t: local,
                });
                found = true;
                break;
            }
            running += measure;
        }
        if !found {
            return Err(ReconcileError::Impossible {
                station,
                detail: "an insertion parameter has no owning run".to_string(),
            });
        }
    }
    let mut runs = Vec::new();
    for (r, run) in state.runs.iter().enumerate() {
        let mut t = per_run[r].clone();
        t.sort_by(|a, b| a.total_cmp(b));
        t.dedup_by(|a, b| (*a - *b).abs() <= LANDMARK_EPS);
        let pieces =
            split_run(run, &t).map_err(|detail| ReconcileError::Impossible { station, detail })?;
        runs.extend(pieces);
    }
    state.runs = runs;
    Ok(records)
}

/// Reconciles every station at recipe-to-K authoring (RZ-37): semantic-seam
/// re-chaining and referenced splits to a common run/point indexing.
pub(crate) fn reconcile_sections(
    sections: &[Vec<ProfileEdge>],
) -> Result<ReconciledSections, ReconcileError> {
    let n = sections.len();
    let mut states: Vec<RingState> = Vec::with_capacity(n);
    let mut reordered = false;
    for (station, edges) in sections.iter().enumerate() {
        let (recorded, chained) = assemble_recorded(edges);
        let use_recorded = recorded.closed || edges.len() <= 1 || chained;
        let state = if use_recorded {
            recorded
        } else {
            match assemble_generalized(edges) {
                Some(general) if general.closed => {
                    reordered = true;
                    general
                }
                _ => {
                    return Err(ReconcileError::Impossible {
                        station,
                        detail: "the recorded runs do not chain into a ring and no seam \
                                 origin closes them"
                            .to_string(),
                    });
                }
            }
        };
        states.push(state);
    }

    // A zero-length or one-point run has no split parameter: RefinementImpossible.
    for (station, state) in states.iter().enumerate() {
        if state.runs.iter().any(|run| {
            run.pts.len() < 2
                || run_measure(run, InsertionRule::Acr, run.pts[0]) <= f64::MIN_POSITIVE
        }) {
            return Err(ReconcileError::Impossible {
                station,
                detail: "a recorded run is degenerate".to_string(),
            });
        }
    }

    // A single-run open section is the D5 authored floor chord, not a seam
    // problem. All other non-closed stations cannot be banded.
    if states.iter().any(|state| !state.closed) {
        let all_single_open = states
            .iter()
            .all(|state| !state.closed && state.runs.len() == 1);
        if all_single_open {
            let rings: Vec<ReconciledRing> = states.iter().map(flatten_state).collect();
            let m = rings.first().map(|ring| ring.pts.len()).unwrap_or(0);
            if rings.iter().all(|ring| ring.pts.len() == m) {
                return Ok(ReconciledSections {
                    rings,
                    insertions: vec![Vec::new(); states.len()],
                    reordered: false,
                    correspondence: Vec::new(),
                    fired: false,
                });
            }
            // Unequal sample counts: the stations are equalized below by the
            // same dense-point insertion the closed rings use (one run per
            // station, so the run equalization is a no-op).
            truck_shapeops::boolean::witness::event("leaf", "loft_open_counts_equalized");
        // @witness(leaf.loft_open_counts_equalized)
        } else {
            let station = states.iter().position(|state| !state.closed).unwrap_or(0);
            return Err(ReconcileError::Impossible {
                station,
                detail: "a multi-run station is not a closed ring and cannot be refined"
                    .to_string(),
            });
        }
    }

    let flat: Vec<Vec<P3>> = states
        .iter()
        .map(|state| flatten_state(state).pts)
        .collect();
    let rule = if flat.iter().all(|pts| star_shaped(pts)) {
        InsertionRule::Polar
    } else {
        InsertionRule::Acr
    };

    let max_runs = states
        .iter()
        .map(|state| state.runs.len())
        .max()
        .unwrap_or(0);
    let run_source = states
        .iter()
        .position(|state| state.runs.len() == max_runs)
        .unwrap_or(0);
    let run_landmarks = run_start_fractions(&states[run_source], rule);

    let mut insertion_records: Vec<Vec<SplitParameter>> = vec![Vec::new(); n];
    for (station, state) in states.iter_mut().enumerate() {
        let needed = max_runs.saturating_sub(state.runs.len());
        if needed == 0 {
            continue;
        }
        let target = run_start_fractions(state, rule);
        let params = choose_missing(&target, &run_landmarks, needed);
        let records = apply_insertions(state, station, &params, rule)?;
        insertion_records[station].extend(records);
    }

    // Equalize the dense point counts per corresponding parameter. This is
    // a no-op when the recorded runs already share their sample counts.
    let point_counts: Vec<usize> = states
        .iter()
        .map(|state| flat_point_count(&state.runs, state.closed))
        .collect();
    let max_points = point_counts.iter().copied().max().unwrap_or(0);
    let point_source = point_counts
        .iter()
        .position(|count| *count == max_points)
        .unwrap_or(0);
    let point_landmarks = {
        let ring = flatten_state(&states[point_source]);
        ring_fractions(&ring, &states[point_source], rule)
    };
    for (station, state) in states.iter_mut().enumerate() {
        let count = flat_point_count(&state.runs, state.closed);
        if count >= max_points {
            continue;
        }
        let ring = flatten_state(state);
        let target = ring_fractions(&ring, state, rule);
        let params = choose_missing(&target, &point_landmarks, max_points - count);
        let records = apply_insertions(state, station, &params, rule)?;
        insertion_records[station].extend(records);
    }

    let rings: Vec<ReconciledRing> = states.iter().map(flatten_state).collect();
    let m = rings.first().map(|ring| ring.pts.len()).unwrap_or(0);
    if rings.iter().any(|ring| ring.pts.len() != m) {
        return Err(ReconcileError::Impossible {
            station: 0,
            detail: "the refined stations do not share a dense point count".to_string(),
        });
    }
    Ok(ReconciledSections {
        rings,
        insertions: insertion_records,
        reordered,
        correspondence: Vec::new(),
        fired: false,
    })
}

fn edge_points(edge: &ProfileEdge) -> (Vec<P3>, EdgeGeom) {
    match edge {
        ProfileEdge::Line { a, b } => (vec![*a, *b], EdgeGeom::Line),
        ProfileEdge::Spline { points, .. } => (points.clone(), EdgeGeom::Spline),
        ProfileEdge::Circle {
            center,
            radius,
            normal,
        } => {
            let n = unit(*normal).unwrap_or([0.0, 0.0, 1.0]);
            let (x0, y0) = in_plane(n);
            let pts = (0..RING_SEGMENTS)
                .map(|k| {
                    let t = 2.0 * std::f64::consts::PI * (k as f64) / (RING_SEGMENTS as f64);
                    let (s, c) = t.sin_cos();
                    add(*center, add(scale(x0, radius * c), scale(y0, radius * s)))
                })
                .collect();
            (pts, EdgeGeom::Conic)
        }
        ProfileEdge::Ellipse {
            center,
            x_radius,
            y_radius,
            normal,
            x_dir,
        } => {
            let n = unit(*normal).unwrap_or([0.0, 0.0, 1.0]);
            let x0 = unit(*x_dir).unwrap_or([1.0, 0.0, 0.0]);
            let y0 = cross(n, x0);
            let pts = (0..RING_SEGMENTS)
                .map(|k| {
                    let t = 2.0 * std::f64::consts::PI * (k as f64) / (RING_SEGMENTS as f64);
                    let (s, c) = t.sin_cos();
                    add(
                        *center,
                        add(scale(x0, x_radius * c), scale(y0, y_radius * s)),
                    )
                })
                .collect();
            (pts, EdgeGeom::Conic)
        }
        ProfileEdge::Arc {
            center,
            radius,
            normal,
            x_dir,
            start_angle,
            end_angle,
        } => {
            let n = unit(*normal).unwrap_or([0.0, 0.0, 1.0]);
            let x0 = unit(*x_dir).unwrap_or([1.0, 0.0, 0.0]);
            let y0 = cross(n, x0);
            let a0 = start_angle.to_radians();
            let a1 = end_angle.to_radians();
            let steps = RING_SEGMENTS.max(2);
            let pts = (0..steps)
                .map(|k| {
                    let t = a0 + (a1 - a0) * (k as f64) / ((steps - 1) as f64);
                    let (s, c) = t.sin_cos();
                    add(*center, add(scale(x0, radius * c), scale(y0, radius * s)))
                })
                .collect();
            (pts, EdgeGeom::Conic)
        }
    }
}

/// The sampled runs of one station or profile, with each ARC's computed
/// endpoints welded onto an authored endpoint of another edge of the same
/// station when they coincide within the S9a rounding scale (owner amendment
/// 2026-11-15: points within 1e-6 mm are one point, graded Snapped). An arc
/// is recorded by centre, frame and angles, so its endpoints are recomputed
/// with sin/cos and miss the neighbouring line's exact endpoint by ulps;
/// without the weld the chaining relation (exact identity) never closes a
/// rounded-polygon station. Line/spline endpoints are authored exactly and are
/// never moved; only arc ends move, and only onto an authored point.
fn station_points(edges: &[ProfileEdge]) -> Vec<(Vec<P3>, EdgeGeom)> {
    const S9A: f64 = 1.0e-6;
    let mut runs: Vec<(Vec<P3>, EdgeGeom)> = edges.iter().map(edge_points).collect();
    let is_arc: Vec<bool> = edges
        .iter()
        .map(|edge| matches!(edge, ProfileEdge::Arc { .. }))
        .collect();
    if !is_arc.iter().any(|a| *a) {
        return runs;
    }
    let anchors: Vec<P3> = runs
        .iter()
        .zip(&is_arc)
        .filter(|(_, arc)| !**arc)
        .flat_map(|((pts, _), _)| pts.first().into_iter().chain(pts.last()).copied())
        .collect();
    let mut snapped = false;
    for (r, (pts, _)) in runs.iter_mut().enumerate() {
        if !is_arc[r] || pts.len() < 2 {
            continue;
        }
        let last = pts.len() - 1;
        for idx in [0, last] {
            let p = pts[idx];
            let best = anchors
                .iter()
                .map(|a| (norm(sub(*a, p)), *a))
                .filter(|(d, _)| *d <= S9A)
                .min_by(|x, y| x.0.total_cmp(&y.0));
            if let Some((d, a)) = best {
                if d > 0.0 {
                    pts[idx] = a;
                    snapped = true;
                }
            }
        }
    }
    // Arc-to-arc seams (no authored point there): the later arc's end takes
    // the earlier arc's computed point, so the chain closes by identity.
    let ends: Vec<(usize, P3)> = runs
        .iter()
        .enumerate()
        .filter(|(r, (pts, _))| is_arc[*r] && !pts.is_empty())
        .flat_map(|(r, (pts, _))| [(r, pts[0]), (r, pts[pts.len() - 1])])
        .collect();
    for (r, (pts, _)) in runs.iter_mut().enumerate() {
        if !is_arc[r] || pts.len() < 2 {
            continue;
        }
        let last = pts.len() - 1;
        for idx in [0, last] {
            let p = pts[idx];
            if let Some((_, a)) = ends
                .iter()
                .filter(|(o, q)| *o < r && *q != p && norm(sub(*q, p)) <= S9A)
                .min_by(|x, y| norm(sub(x.1, p)).total_cmp(&norm(sub(y.1, p))))
            {
                pts[idx] = *a;
                snapped = true;
            }
        }
    }
    if snapped {
        truck_shapeops::boolean::witness::event("leaf", "arc_end_snapped_s9a");
        // @witness(leaf.arc_end_snapped_s9a)
    }
    runs
}

fn norm2(a: P3) -> f64 {
    dot(a, a)
}

fn norm(a: P3) -> f64 {
    norm2(a).sqrt()
}

fn lerp(a: P3, b: P3, t: f64) -> P3 {
    add(a, scale(sub(b, a), t))
}

/// An orthonormal in-plane basis for a plane with unit normal `n`.
fn in_plane(n: P3) -> (P3, P3) {
    let seed = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let x0 = unit(cross(n, seed)).unwrap_or([1.0, 0.0, 0.0]);
    let y0 = cross(n, x0);
    (x0, y0)
}

fn newell(pts: &[P3]) -> P3 {
    let m = pts.len();
    let mut n = [0.0, 0.0, 0.0];
    for i in 0..m {
        let p = pts[i];
        let q = pts[(i + 1) % m];
        n[0] += (p[1] - q[1]) * (p[2] + q[2]);
        n[1] += (p[2] - q[2]) * (p[0] + q[0]);
        n[2] += (p[0] - q[0]) * (p[1] + q[1]);
    }
    n
}

fn planar_area_signed(q: &[(f64, f64)]) -> f64 {
    let n = q.len();
    let mut a = 0.0;
    for i in 0..n {
        let (x0, y0) = q[i];
        let (x1, y1) = q[(i + 1) % n];
        a += x0 * y1 - x1 * y0;
    }
    a * 0.5
}

fn planar_area(q: &[(f64, f64)]) -> f64 {
    planar_area_signed(q).abs()
}

fn centroid_2d(q: &[(f64, f64)]) -> (f64, f64) {
    let n = q.len();
    let mut a = 0.0;
    let mut cx = 0.0;
    let mut cy = 0.0;
    for i in 0..n {
        let (x0, y0) = q[i];
        let (x1, y1) = q[(i + 1) % n];
        let cross = x0 * y1 - x1 * y0;
        a += cross;
        cx += (x0 + x1) * cross;
        cy += (y0 + y1) * cross;
    }
    if a.abs() <= f64::MIN_POSITIVE {
        return q.first().copied().unwrap_or((0.0, 0.0));
    }
    (cx / (3.0 * a), cy / (3.0 * a))
}

fn point_in_polygon(poly: &[(f64, f64)], p: (f64, f64)) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > p.1) != (yj > p.1) {
            let x_int = (xj - xi) * (p.1 - yi) / (yj - yi) + xi;
            if p.0 < x_int {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: P3) -> Option<P3> {
    let n = dot(a, a).sqrt();
    if n <= f64::MIN_POSITIVE {
        None
    } else {
        Some(scale(a, 1.0 / n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use truck_epistemics::realize::ClaimVerdict;

    trait TestExpect<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T;
    }

    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Some(v) => v,
                None => panic!("{msg}"),
            }
        }
    }

    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }
    fn square() -> Vec<ProfileEdge> {
        vec![
            ProfileEdge::Line {
                a: [-1.0, -1.0, 0.0],
                b: [1.0, -1.0, 0.0],
            },
            ProfileEdge::Line {
                a: [1.0, -1.0, 0.0],
                b: [1.0, 1.0, 0.0],
            },
            ProfileEdge::Line {
                a: [1.0, 1.0, 0.0],
                b: [-1.0, 1.0, 0.0],
            },
            ProfileEdge::Line {
                a: [-1.0, 1.0, 0.0],
                b: [-1.0, -1.0, 0.0],
            },
        ]
    }

    #[test]
    fn a_square_prism_is_a_closed_box() {
        let spec = SolidSpec::Prism {
            profile: square(),
            amount: 2.0,
            both: false,
        };
        let b = build(&spec).must("prism builds");
        assert_eq!(b.chi, 2);
        assert!(b.k.validate().is_ok());
        assert_eq!(b.k.faces.len(), 6, "four walls and two polygon caps");
        assert!((b.k.signed_volume() - 8.0).abs() < 1e-9);
        assert_eq!(contains(&spec, [0.0, 0.0, 1.0]), Some(true));
        assert_eq!(contains(&spec, [0.0, 0.0, 3.0]), Some(false));
    }

    #[test]
    fn a_both_prism_is_centered_on_the_profile_plane() {
        let spec = SolidSpec::Prism {
            profile: square(),
            amount: 1.0,
            both: true,
        };
        let b = build(&spec).must("prism builds");
        assert!((b.k.signed_volume() - 8.0).abs() < 1e-9);
        assert_eq!(contains(&spec, [0.0, 0.0, 0.0]), Some(true));
    }

    #[test]
    fn a_circular_prism_keeps_its_conic_carrier_and_is_genus_zero() {
        let spec = SolidSpec::Prism {
            profile: vec![ProfileEdge::Circle {
                center: [0.0, 0.0, 0.0],
                radius: 1.0,
                normal: [0.0, 0.0, 1.0],
            }],
            amount: 2.0,
            both: true,
        };
        let b = build(&spec).must("circular prism builds");
        assert_eq!(b.chi, 2);
        assert!(b.k.validate().is_ok());
        let steps = RING_SEGMENTS as f64;
        let faceted_volume = 2.0 * steps * (std::f64::consts::TAU / steps).sin();
        assert!((b.k.signed_volume() - faceted_volume).abs() < 1e-9);
        assert_eq!(contains(&spec, [0.0, 0.0, 0.0]), Some(true));
    }

    /// The exact RZ-67 captured `_sill_cutter` trim prism: a three-line profile
    /// closed by the authored chord, extruded symmetrically. Its 8-face leaf
    /// has four all-Line side quads (faces 0-3) and four earclip cap triangles
    /// (faces 4-7), with no authored nets.
    fn sill_trim_prism() -> SolidSpec {
        SolidSpec::TrimPrism {
            profile: vec![
                ProfileEdge::Line {
                    a: [-3490.0, 0.0, 324.27528211805554],
                    b: [-3490.0, 0.0, 90.0],
                },
                ProfileEdge::Line {
                    a: [-3490.0, 0.0, 90.0],
                    b: [-1650.0, 0.0, 90.0],
                },
                ProfileEdge::Line {
                    a: [-1650.0, 0.0, 90.0],
                    b: [-1650.0, 0.0, 593.0],
                },
            ],
            amount: 1300.0,
            both: true,
            trim_curve: Vec::new(),
            trim_net: Vec::new(),
            tolerance: 0.001,
        }
    }

    /// RZ-69 stage 1: every earclip cap triangle carries its authored rational
    /// net, so the sill leaf's four cap triangles join the four all-Line side
    /// quads. The cover is complete and the carrier-refused count is 0. The
    /// side quads themselves are unchanged: four-vertex all-Line faces 0-3.
    #[test]
    fn the_rz67_sill_trim_prism_quads_certify_face_locally() {
        use crate::csg::{Placement, Recipe};
        use truck_shapeops::boolean::contact::nary_contact;
        use truck_shapeops::boolean::nary::{CarrierClass, ExhaustivenessTier};

        let recipe = Recipe::Solid(sill_trim_prism());
        let place: Placement = serde_json::from_value(serde_json::json!({
            "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                           [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "det_sign": 1
        }))
        .must("identity placement");
        let leaf = super::super::build_leaf(&recipe, &place).must("the sill leaf builds");
        assert_eq!(leaf.boundary().faces().len(), 8);

        // The four side quads are all-Line quads; the four cap triangles carry
        // their authored triangle nets.
        for face in 0..4usize {
            let record = &leaf.boundary().faces()[face];
            assert_eq!(record.loop_().len(), 4, "quad {face} keeps four edges");
            assert!(
                record
                    .carriers()
                    .iter()
                    .all(|carrier| *carrier == CarrierClass::Line),
                "quad {face} keeps its all-Line carriers"
            );
        }

        let leaves = std::slice::from_ref(&leaf);
        let contacts = nary_contact(leaves).must("the sill leaf reaches R2");
        let cover = contacts.cover();
        assert_eq!(cover.tier(), ExhaustivenessTier::Complete);
        assert_eq!(cover.regular().len(), 8);
        assert_eq!(cover.excluded().len(), 0, "carrier-refused 4 -> 0");
        for face in 0..8u32 {
            assert!(
                cover
                    .regular()
                    .iter()
                    .any(|cell| cell.leaf() == 0 && cell.face() == face),
                "face {face} certifies face-locally"
            );
        }
        truck_shapeops::boolean::nsplit::nary_split(leaves, &contacts)
            .must("the complete sill cover splits");
    }

    /// RZ-70 stage 2: the recorded `_sill_cutter` trim composition realizes the
    /// trimmed prism, not the chord prism. The authored boundary is the three
    /// line edges plus the 47-sample sill spline (the door's appended closure
    /// sample is not a boundary segment), giving a 49-gon: 49 all-Line side
    /// walls and 47 earclip triangles per cap (143 faces / 98 vertices). The
    /// exact prism volume is area x 2600 and the R2 cover certifies all of it.
    #[test]
    fn the_recorded_sill_trim_composition_realizes_the_trimmed_prism() {
        use crate::TreeNode;
        use crate::csg::{Placement, Recipe};
        use truck_shapeops::boolean::contact::nary_contact;
        use truck_shapeops::boolean::nary::{CarrierClass, ExhaustivenessTier};

        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("corpus")
            .join("ttc")
            .join("trees")
            .join("f1")
            .join("fixtures")
            .join("engine_cover_sill_trimmed.json");
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let TreeNode::Part { part } =
            serde_json::from_str::<TreeNode>(&text).must("a recorded sill part")
        else {
            panic!("the sill fixture is not a single part");
        };
        let recipe = Recipe::Solid(part.solid);
        let place: Placement = serde_json::from_value(serde_json::json!({
            "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                           [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "det_sign": 1
        }))
        .must("identity placement");

        let local = super::super::build_local(&recipe).must("the trimmed sill builds");
        let volume = local.k.signed_volume();
        assert!(
            (volume - 1_556_085_548.782_222).abs() <= 1.0e-6 * volume.abs().max(1.0),
            "trimmed prism volume {volume} is not the recorded 1556085548.782222 baseline"
        );
        assert!(volume >= local.volume[0] && volume <= local.volume[1]);

        let leaf = super::super::build_leaf(&recipe, &place).must("the trimmed sill leaf");
        assert_eq!(leaf.boundary().faces().len(), 143);
        assert_eq!(leaf.boundary().vertices().len(), 98);
        for face in 0..49usize {
            let record = &leaf.boundary().faces()[face];
            assert_eq!(record.loop_().len(), 4, "side wall {face} keeps four edges");
            assert!(
                record
                    .carriers()
                    .iter()
                    .all(|carrier| *carrier == CarrierClass::Line),
                "side wall {face} keeps its all-Line carriers"
            );
        }
        for face in 49..143usize {
            assert!(
                leaf.boundary().faces()[face].net().is_some(),
                "cap triangle {face} carries its authored rational net"
            );
        }

        let leaves = std::slice::from_ref(&leaf);
        let contacts = nary_contact(leaves).must("the trimmed sill reaches R2");
        let cover = contacts.cover();
        assert_eq!(cover.tier(), ExhaustivenessTier::Complete);
        assert_eq!(cover.regular().len(), 143);
        assert_eq!(cover.excluded().len(), 0);
        for face in 0..143u32 {
            assert!(
                cover
                    .regular()
                    .iter()
                    .any(|cell| cell.leaf() == 0 && cell.face() == face),
                "face {face} certifies face-locally"
            );
        }
        truck_shapeops::boolean::nsplit::nary_split(leaves, &contacts)
            .must("the complete trimmed sill cover splits");

        let again = super::super::build_leaf(&recipe, &place).must("rebuilt");
        assert_eq!(
            again.witness(),
            leaf.witness(),
            "the trimmed sill is deterministic"
        );
        assert_eq!(again.boundary(), leaf.boundary());
    }

    #[test]
    fn the_checker_proves_a_clean_prism() {
        use crate::csg::{Placement, Recipe};
        let recipe = Recipe::Solid(SolidSpec::Prism {
            profile: square(),
            amount: 2.0,
            both: false,
        });
        let place: Placement = serde_json::from_value(serde_json::json!({
            "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                           [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "det_sign": 1
        }))
        .must("identity placement");
        let leaf = super::super::build_leaf(&recipe, &place).must("leaf builds");
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
    }
}
