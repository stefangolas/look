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

use std::f64::consts::PI;

use truck_epistemics::realize::RefusalKind;

use super::{
    AuthoredK, Cause, EdgeGeom, LeafBuilt, P3, RING_SEGMENTS, orient_outward, refuse,
    revolve_profile,
};

/// The number of samples used for an analytic curved meridian (sphere) or a
/// torus minor ring.
const ARC_SAMPLES: usize = 12;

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
    let mut profile: Vec<(f64, f64)> = vec![(0.0, -radius)];
    for i in 1..ARC_SAMPLES {
        let t = -PI * 0.5 + PI * (i as f64) / (ARC_SAMPLES as f64);
        profile.push((radius * t.cos(), radius * t.sin()));
    }
    profile.push((0.0, radius));
    let geoms = vec![EdgeGeom::Conic; profile.len()];
    let k = revolve_profile(&profile, &geoms, 360.0, 0.0, RING_SEGMENTS);
    let vol = 4.0 / 3.0 * PI * radius * radius * radius;
    Ok(LeafBuilt {
        k,
        chi: 2,
        volume: [vol * 0.9, vol * 1.1],
        probes: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 2.0 * radius]],
    })
}

fn torus(major: f64, minor: f64) -> Result<LeafBuilt, Cause> {
    if !(major > 0.0 && minor > 0.0 && minor < major) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "torus needs 0 < minor < major",
        ));
    }
    let mut profile: Vec<(f64, f64)> = Vec::with_capacity(ARC_SAMPLES + 1);
    for i in 0..ARC_SAMPLES {
        let t = 2.0 * PI * (i as f64) / (ARC_SAMPLES as f64);
        profile.push((major + minor * t.cos(), minor * t.sin()));
    }
    let geoms = vec![EdgeGeom::Conic; profile.len()];
    let k = revolve_profile(&profile, &geoms, 360.0, 0.0, RING_SEGMENTS);
    let vol = 2.0 * PI * PI * major * minor * minor;
    Ok(LeafBuilt {
        k,
        chi: 0,
        volume: [vol * 0.9, vol * 1.1],
        probes: vec![[major, 0.0, 0.0], [0.0, 0.0, 0.0]],
    })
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
    use super::*;
    use crate::bd_bridge::SolidSpec;
    use truck_epistemics::realize::ClaimVerdict;

    fn round_trip(spec: SolidSpec) -> LeafBuilt {
        build(&spec).expect("analytic family builds")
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
        assert!(s.k.validate().is_ok());

        let t = round_trip(SolidSpec::Torus {
            major: 3.0,
            minor: 1.0,
        });
        assert_eq!(t.chi, 0);
        assert!(t.k.validate().is_ok());
    }

    #[test]
    fn checker_proves_a_clean_cylinder() {
        use crate::csg::{Placement, Recipe};
        let recipe = Recipe::Solid(SolidSpec::Cylinder {
            radius: 1.5,
            height: 4.0,
            axis: "z".to_string(),
        });
        let place: Placement = serde_json::from_value(serde_json::json!({
            "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                           [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "det_sign": 1
        }))
        .expect("identity placement");
        let leaf = super::super::build_leaf(&recipe, &place).expect("leaf builds");
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
    }
}
