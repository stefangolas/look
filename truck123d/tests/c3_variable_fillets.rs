//! C3 variable-radius fillet & curved triple-corner integration tests modeled
//! on centrifugal compressor / turbocharger impeller geometry.
//!
//! Exercises the live C0 [`SurfaceDag`] + C3 [`blend_curved::procedural`]
//! pipeline on realistic doubly-curved turbomachinery pairs:
//! 1. Twisted backswept bicubic `RationalNet` impeller blade on a doubly-curved
//!    quarter-torus meridional hub (`AnalyticSurface::Torus`) with a tapered
//!    variable-radius root fillet on BOTH pressure and suction sides.
//! 2. Splitter blade on a flared conical hub (`AnalyticSurface::Cone`) with a
//!    non-monotone quadratic-belly variable-radius law (`r'(u)` flips sign).
//! 3. Doubly-curved toroidal shroud meeting a cylindrical diffuser with a
//!    periodic azimuthal variable-radius law `r(θ) = r0 + a cos(2θ)`.
//! 4. Coupled `6 × 6` [`CurvedTripleCorner`] (`contact3`) where curved blade,
//!    conical hub, and planar exducer backplate meet, asserting shared corner
//!    incidence inheritance into pairwise spines.
//! 5. Envelope singularity refusal (`|r'(t)| >= ||c'(t)||`) on an overly steep
//!    radius ramp.

use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

use truck_shapeops::boolean::blend_curved::procedural::{
    ConstantRadiusOffsetBlend, CurvedTripleCorner, ProceduralBlendError, VariableCanalSection,
    build_variable_radius_canal,
};
use truck_shapeops::boolean::implicit_arc::{ArcId, ProceduralMarchConfig};
use truck_shapeops::boolean::nary::RationalNet;
use truck_shapeops::boolean::proc_geom::{AnalyticSurface, SurfaceDag};

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Exact 4-point uniform cubic Bézier interpolation (`t ∈ {0, 1/3, 2/3, 1}`).
fn bezier_interp_4(q: [[f64; 3]; 4]) -> [[f64; 3]; 4] {
    let mut p1 = [0.0; 3];
    let mut p2 = [0.0; 3];
    for k in 0..3 {
        p1[k] = (-5.0 * q[0][k] + 18.0 * q[1][k] - 9.0 * q[2][k] + 2.0 * q[3][k]) / 6.0;
        p2[k] = (2.0 * q[0][k] - 9.0 * q[1][k] + 18.0 * q[2][k] - 5.0 * q[3][k]) / 6.0;
    }
    [q[0], p1, p2, q[3]]
}

/// Builds a bicubic `RationalNet` interpolating a `4 × 4` grid `sample(u, v)`
/// at `u, v ∈ {0, 1/3, 2/3, 1}`.
fn bicubic_net_from_sampler(sample: impl Fn(f64, f64) -> [f64; 3]) -> Arc<RationalNet> {
    let nodes = [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0];
    let mut rows = [[[0.0; 3]; 4]; 4];
    for (j, &v) in nodes.iter().enumerate() {
        let q = [
            sample(nodes[0], v),
            sample(nodes[1], v),
            sample(nodes[2], v),
            sample(nodes[3], v),
        ];
        rows[j] = bezier_interp_4(q);
    }
    let mut ctrl = [[0.0; 3]; 16];
    for i in 0..4 {
        let col = [rows[0][i], rows[1][i], rows[2][i], rows[3][i]];
        let b = bezier_interp_4(col);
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

/// Toroidal centrifugal impeller hub parameters (mm).
const HUB_R_MAJ: f64 = 38.0;
const HUB_R_MIN: f64 = 28.0;
const HUB_Z_CENTER: f64 = 28.0;

fn toroidal_hub_surface() -> AnalyticSurface {
    AnalyticSurface::Torus {
        center: [0.0, 0.0, HUB_Z_CENTER],
        axis: [0.0, 0.0, 1.0],
        u_axis: [1.0, 0.0, 0.0],
        v_axis: [0.0, 1.0, 0.0],
        major_radius: HUB_R_MAJ,
        minor_radius: HUB_R_MIN,
        // `outward_radial = false` on v ∈ [π, 3π/2] points outward from the
        // hub body into the flow passage.
        outward_radial: false,
    }
}

/// Evaluates one point on a backswept, twisted centrifugal impeller blade
/// surface (`side = -1.0` for suction side, `+1.0` for pressure side).
/// `u ∈ [0, 1]` marches streamwise from inducer to exducer; `v ∈ [0, 1]`
/// spans from buried-below-hub (`-3 mm`) to shroud tip.
fn toroidal_blade_point(
    u_start: f64,
    u_end: f64,
    theta0: f64,
    side: f64,
    u: f64,
    v: f64,
) -> [f64; 3] {
    let s_mer = u_start + (u_end - u_start) * u;
    let phi = PI + 0.08 + (FRAC_PI_2 - 0.12) * s_mer;
    let (sp, cp) = phi.sin_cos();
    let rho_hub = HUB_R_MAJ + HUB_R_MIN * cp;
    let z_hub = HUB_Z_CENTER + HUB_R_MIN * sp;
    // Outward hub normal in meridional (rho, z) plane.
    let nr = -cp;
    let nz = -sp;

    let height = 13.5 * (1.0 - s_mer) + 7.0 * s_mer + 1.2 * s_mer * (1.0 - s_mer);
    let span = -3.0 + (height + 3.0) * v;
    let rho = rho_hub + nr * span;
    let z = z_hub + nz * span;

    // Backsweep along chord + inducer leading-edge twist.
    let backsweep = -0.68 * s_mer * s_mer - 0.20 * s_mer;
    let twist = -0.34 * (1.0 - s_mer) * (1.0 - s_mer) * v;
    let half_thick = 0.72 - 0.22 * s_mer - 0.18 * v;
    let theta = theta0 + backsweep + twist + side * half_thick / rho.max(6.0);

    [rho * theta.cos(), rho * theta.sin(), z]
}

/// Approximates the surface area of a variable-radius canal strip by
/// triangulating its characteristic circle arcs across stations.
fn canal_strip_area(sections: &[VariableCanalSection], arc_samples: usize) -> f64 {
    let mut area = 0.0;
    for pair in sections.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        for k in 0..arc_samples {
            let t0 = k as f64 / arc_samples as f64;
            let t1 = (k + 1) as f64 / arc_samples as f64;
            let p00 = a.eval_arc(t0);
            let p01 = a.eval_arc(t1);
            let p10 = b.eval_arc(t0);
            let p11 = b.eval_arc(t1);
            area += 0.5 * norm(cross(sub(p10, p00), sub(p01, p00)));
            area += 0.5 * norm(cross(sub(p11, p10), sub(p01, p10)));
        }
    }
    area
}

/// Verifies every geometric invariant of a variable-radius canal strip:
/// residual, exact support contact, exact rolling-sphere envelope, and `|λ| < 1`.
fn assert_canal_invariants(
    dag: &SurfaceDag,
    left: truck_shapeops::boolean::proc_geom::SurfaceId,
    right: truck_shapeops::boolean::proc_geom::SurfaceId,
    sections: &[VariableCanalSection],
    label: &str,
) {
    assert!(sections.len() >= 2, "{label}: need at least 2 stations");
    for (idx, sec) in sections.iter().enumerate() {
        let r = sec.state.state[4];
        assert!(
            sec.state.residual < 1.0e-10,
            "{label}[{idx}]: station residual {:e}",
            sec.state.residual
        );
        assert!(
            sec.lambda.abs() < 0.9,
            "{label}[{idx}]: |lambda| = {:.4} too close to singularity",
            sec.lambda.abs()
        );
        assert!(
            sec.span_angle > 0.05 && sec.span_angle < PI,
            "{label}[{idx}]: span_angle = {:.4}",
            sec.span_angle
        );

        // Both characteristic-arc endpoints must land on the exact contacts.
        let p0 = sec.eval_arc(0.0);
        let p1 = sec.eval_arc(1.0);
        let err0 = norm(sub(p0, sec.state.contact_left));
        let err1 = norm(sub(p1, sec.state.contact_right));
        assert!(err0 < 1.0e-9, "{label}[{idx}]: left contact gap {err0:e}");
        assert!(err1 < 1.0e-9, "{label}[{idx}]: right contact gap {err1:e}");

        // Contacts must lie directly on their C0 support surfaces.
        let j_left = dag
            .eval_jet1(left, [sec.state.state[0], sec.state.state[1]])
            .expect("eval left");
        let j_right = dag
            .eval_jet1(right, [sec.state.state[2], sec.state.state[3]])
            .expect("eval right");
        assert!(
            norm(sub(j_left.p, sec.state.contact_left)) < 1.0e-11,
            "{label}[{idx}]: left contact off support"
        );
        assert!(
            norm(sub(j_right.p, sec.state.contact_right)) < 1.0e-11,
            "{label}[{idx}]: right contact off support"
        );

        // Interior points of the characteristic circle lie on the rolling sphere.
        for frac in [0.25, 0.5, 0.75] {
            let pm = sec.eval_arc(frac);
            let sphere_err = (norm(sub(pm, sec.state.center)) - r).abs();
            assert!(
                sphere_err < 1.0e-9,
                "{label}[{idx}] frac={frac}: off rolling sphere by {sphere_err:e}"
            );
        }
    }
}

#[test]
fn centrifugal_impeller_backswept_blade_on_toroidal_hub_variable_fillet() {
    let mut dag = SurfaceDag::new();
    let hub = dag.add_analytic(toroidal_hub_surface());

    let n_stations = 25usize;
    let ts: Vec<f64> = (0..n_stations)
        .map(|i| 0.02 + 0.96 * (i as f64) / ((n_stations - 1) as f64))
        .collect();

    // Test BOTH suction side (side = -1, blade sign = +1) and pressure side
    // (side = +1, blade sign = -1) of a twisted backswept bicubic impeller blade.
    for (name, side, blade_sign) in [("suction", -1.0_f64, 1.0_f64), ("pressure", 1.0, -1.0)] {
        let net = bicubic_net_from_sampler(|u, v| toroidal_blade_point(0.0, 1.0, 0.0, side, u, v));
        let blade = dag.add_rational(net);

        // Tapered root fillet: thick 2.6 mm at high-stress inducer eye, tapering
        // smoothly to 1.15 mm at the narrower exducer discharge.
        let r_at = |u: f64| 2.6 - 1.45 * u;
        let dr_du = -1.45;
        let u0 = ts[0];
        let r0 = r_at(u0);
        let phi0 = PI + 0.08 + (FRAC_PI_2 - 0.12) * u0;
        let rho0 = HUB_R_MAJ + HUB_R_MIN * phi0.cos();
        let theta_guess = -0.68 * u0 * u0 - 0.20 * u0 + side * (0.72 + r0) / rho0;
        let v_blade_guess = (3.0 + r0) / (13.5 + 3.0);

        let sections = build_variable_radius_canal(
            &dag,
            hub,
            blade,
            (1.0, blade_sign),
            2,
            &ts,
            [theta_guess, phi0, u0, v_blade_guess, r0],
            |s| (s[4] - r_at(s[2]), [0.0, 0.0, -dr_du, 0.0, 1.0]),
            1.0e-12,
        )
        .unwrap_or_else(|e| panic!("impeller {name} variable fillet failed: {e:?}"));

        assert_eq!(sections.len(), n_stations);
        assert_canal_invariants(&dag, hub, blade, &sections, name);

        // Confirm the radius actually tapered from ~2.57 mm down to ~1.18 mm.
        let r_start = sections.first().expect("first").state.state[4];
        let r_end = sections.last().expect("last").state.state[4];
        assert!((r_start - r_at(ts[0])).abs() < 1.0e-11);
        assert!((r_end - r_at(*ts.last().expect("last"))).abs() < 1.0e-11);
        assert!(r_start > r_end + 1.3);

        // Confirm positive, smooth fillet surface area.
        let area = canal_strip_area(&sections, 8);
        assert!(
            area > 80.0 && area < 400.0,
            "{name}: unexpected fillet area {area:.2}"
        );
    }
}

#[test]
fn centrifugal_impeller_splitter_blade_quadratic_belly_fillet() {
    let mut dag = SurfaceDag::new();

    // Flared conical impeller hub: apex at z = 42, pointing down (-Z),
    // half-angle = 38 deg => at v = 25..50, radius grows from 15.4 mm to 30.8 mm.
    let half_angle = 38.0_f64.to_radians();
    let (sa, ca) = half_angle.sin_cos();
    let hub = dag.add_analytic(AnalyticSurface::Cone {
        apex: [0.0, 0.0, 42.0],
        axis: [0.0, 0.0, -1.0],
        u_axis: [1.0, 0.0, 0.0],
        v_axis: [0.0, 1.0, 0.0],
        half_angle,
        outward_radial: true,
    });

    // Splitter blade spanning slant v ∈ [24, 48] with backsweep along the cone.
    let splitter_net = bicubic_net_from_sampler(|u, v| {
        let slant = 24.0 + 24.0 * u;
        let rho_hub = slant * sa;
        let z_hub = 42.0 - slant * ca;
        // Outward normal of downward-pointing cone: (cos α e_r, +sin α e_z).
        let span = -2.5 + 12.5 * v;
        let rho = rho_hub + ca * span;
        let z = z_hub + sa * span;
        let theta = 0.25 - 0.45 * u * u - 0.12 * u - 0.18 * (1.0 - u) * v;
        [rho * theta.cos(), rho * theta.sin(), z]
    });
    let splitter = dag.add_rational(splitter_net);

    let ts: Vec<f64> = (0..=20).map(|i| 0.05 + 0.90 * (i as f64) / 20.0).collect();

    // Non-monotone quadratic belly law: r(u) = 0.85 + 3.6 * u * (1 - u),
    // peaking at 1.75 mm at mid-chord u = 0.5 and tapering cleanly at both ends.
    let r_law = |u: f64| 0.85 + 3.6 * u * (1.0 - u);
    let dr_law = |u: f64| 3.6 * (1.0 - 2.0 * u);

    let u0 = ts[0];
    let r0 = r_law(u0);
    let slant0 = 24.0 + 24.0 * u0;
    let theta0 = 0.25 - 0.45 * u0 * u0 - 0.12 * u0 - r0 / (slant0 * sa);

    let sections = build_variable_radius_canal(
        &dag,
        hub,
        splitter,
        (1.0, 1.0),
        2,
        &ts,
        [theta0, slant0, u0, (2.5 + r0) / 12.5, r0],
        |s| (s[4] - r_law(s[2]), [0.0, 0.0, -dr_law(s[2]), 0.0, 1.0]),
        1.0e-12,
    )
    .expect("splitter quadratic belly fillet");

    assert_canal_invariants(&dag, hub, splitter, &sections, "splitter_belly");

    // Envelope slope λ must smoothly flip sign across the mid-chord belly peak.
    let lam_start = sections.first().expect("first").lambda;
    let lam_mid = sections[sections.len() / 2].lambda;
    let lam_end = sections.last().expect("last").lambda;
    assert!(
        lam_start > 0.05,
        "expected positive lambda on rising ramp, got {lam_start}"
    );
    assert!(
        lam_mid.abs() < 0.02,
        "expected near-zero lambda at belly peak, got {lam_mid}"
    );
    assert!(
        lam_end < -0.05,
        "expected negative lambda on falling ramp, got {lam_end}"
    );
    let r_mid = sections[sections.len() / 2].state.state[4];
    assert!((r_mid - 1.75).abs() < 1.0e-11);
}

#[test]
fn toroidal_shroud_to_cylindrical_diffuser_azimuthal_variable_fillet() {
    let mut dag = SurfaceDag::new();

    // Doubly-curved toroidal shroud throat (R = 30, r = 12, inner cavity surface)
    // meeting a coaxial cylindrical diffuser inlet (R = 24) around a full 2π ring.
    let shroud = dag.add_analytic(AnalyticSurface::Torus {
        center: [0.0, 0.0, 12.0],
        axis: [0.0, 0.0, 1.0],
        u_axis: [1.0, 0.0, 0.0],
        v_axis: [0.0, 1.0, 0.0],
        major_radius: 30.0,
        minor_radius: 12.0,
        outward_radial: false,
    });
    let diffuser = dag.add_analytic(AnalyticSurface::Cylinder {
        origin: [0.0, 0.0, 0.0],
        axis: [0.0, 0.0, 1.0],
        u_axis: [1.0, 0.0, 0.0],
        v_axis: [0.0, 1.0, 0.0],
        radius: 24.0,
        outward_radial: false,
    });

    // Periodic azimuthal radius modulation r(θ) = 2.0 + 0.65 * cos(2θ)
    // modeling a turbocharger volute-tongue transition around the full circle.
    let n = 36usize;
    let ts: Vec<f64> = (0..=n).map(|i| TAU * (i as f64) / (n as f64)).collect();
    let r_law = |th: f64| 2.0 + 0.65 * (2.0 * th).cos();
    let dr_law = |th: f64| -1.30 * (2.0 * th).sin();

    let r0 = r_law(0.0);
    let rho_c = 24.0 - r0;
    let minor_eff = 12.0 - r0;
    let cos_v = (rho_c - 30.0) / minor_eff;
    let v0 = TAU - cos_v.acos(); // in (π, 3π/2)
    let z0 = 12.0 + minor_eff * v0.sin();

    let sections = build_variable_radius_canal(
        &dag,
        shroud,
        diffuser,
        (1.0, 1.0),
        0, // fix torus azimuth u_0 = θ
        &ts,
        [0.0, v0, 0.0, z0, r0],
        |s| (s[4] - r_law(s[0]), [-dr_law(s[0]), 0.0, 0.0, 0.0, 1.0]),
        1.0e-12,
    )
    .expect("torus-cylinder periodic variable fillet");

    assert_eq!(sections.len(), n + 1);
    assert_canal_invariants(&dag, shroud, diffuser, &sections, "shroud_diffuser");

    // Verify exact periodic closure between θ = 0 and θ = 2π.
    let first = sections.first().expect("first");
    let last = sections.last().expect("last");
    assert!(
        norm(sub(first.state.center, last.state.center)) < 1.0e-10,
        "periodic closure center gap"
    );
    assert!(
        norm(sub(first.state.contact_left, last.state.contact_left)) < 1.0e-10,
        "periodic closure left contact gap"
    );
    assert!(
        norm(sub(first.state.contact_right, last.state.contact_right)) < 1.0e-10,
        "periodic closure right contact gap"
    );
    assert!((first.state.state[4] - last.state.state[4]).abs() < 1.0e-11);
}

#[test]
fn impeller_blade_hub_backplate_triple_corner_contact3() {
    let mut dag = SurfaceDag::new();

    // 1. Flared conical hub (apex at z = 36, axis = -Z, half-angle = 40 deg).
    let half_angle = 40.0_f64.to_radians();
    let (sa, ca) = half_angle.sin_cos();
    let hub = dag.add_analytic(AnalyticSurface::Cone {
        apex: [0.0, 0.0, 36.0],
        axis: [0.0, 0.0, -1.0],
        u_axis: [1.0, 0.0, 0.0],
        v_axis: [0.0, 1.0, 0.0],
        half_angle,
        outward_radial: true,
    });

    // 2. Curved backswept bicubic impeller blade intersecting the cone.
    let blade_net = bicubic_net_from_sampler(|u, v| {
        let slant = 20.0 + 30.0 * u;
        let rho_hub = slant * sa;
        let z_hub = 36.0 - slant * ca;
        let span = -3.0 + 13.0 * v;
        let rho = rho_hub + ca * span;
        let z = z_hub + sa * span;
        let theta = -0.35 * u * u - 0.15 * u;
        [rho * theta.cos(), rho * theta.sin(), z]
    });
    let blade = dag.add_rational(blade_net);

    // 3. Planar exducer backplate rim at z = 6.0 (normal +Z into flow passage).
    let backplate = dag.add_analytic(AnalyticSurface::Plane {
        origin: [0.0, 0.0, 6.0],
        normal: [0.0, 0.0, 1.0],
        u_axis: [1.0, 0.0, 0.0],
        v_axis: [0.0, 1.0, 0.0],
    });

    let r = 1.6;
    // Where the cone hits z = 6: 36 - slant * ca = 6 => slant = 30 / ca (~39.16).
    let slant_hit = 30.0 / ca;
    let u_blade_hit = (slant_hit - 20.0) / 30.0;
    let theta_hit = -0.35 * u_blade_hit * u_blade_hit - 0.15 * u_blade_hit;
    let rho_hit = slant_hit * sa + r;

    let triple = CurvedTripleCorner::build(
        &dag,
        [hub, blade, backplate],
        [1.0, 1.0, 1.0],
        r,
        [
            [theta_hit - 0.08, slant_hit - 1.0],
            [u_blade_hit - 0.05, (3.0 + r) / 13.0],
            [rho_hit * theta_hit.cos(), rho_hit * theta_hit.sin()],
        ],
        1.0e-12,
    )
    .expect("impeller triple corner contact3");

    // Verify shared corner center is equidistant from all three supports and
    // every characteristic circular boundary arc lies on the exact sphere.
    for (idx, contact) in triple.corner.contacts.iter().enumerate() {
        let dist = norm(sub(*contact, triple.corner.center));
        assert!(
            (dist - r).abs() < 1.0e-10,
            "contact {idx} distance {dist} != {r}"
        );
    }
    for (idx, arc) in triple.boundary_arcs.iter().enumerate() {
        assert!(
            norm(sub(arc.eval(0.0), arc.start_contact)) < 1.0e-10,
            "arc {idx} start gap"
        );
        assert!(
            norm(sub(arc.eval(1.0), arc.end_contact)) < 1.0e-10,
            "arc {idx} end gap"
        );
        assert!(
            (norm(sub(arc.eval(0.5), triple.corner.center)) - r).abs() < 1.0e-10,
            "arc {idx} mid off sphere"
        );
    }

    // Inherited pairwise spine seed starts the (hub, blade) offset-SSI blend
    // directly at the exact triple corner center with zero reconciliation gap!
    let cfg = ProceduralMarchConfig {
        step_length: 1.0,
        max_steps: 4,
        newton_tol: 1.0e-11,
        left_domain: None,
        right_domain: None,
    };
    let hub_blade_spine = ConstantRadiusOffsetBlend::build(
        ArcId(301),
        &mut dag,
        (hub, blade),
        (1.0, 1.0),
        r,
        triple.inherited_spine_seeds[0],
        -1.0,
        &cfg,
    )
    .expect("inherited hub-blade spine");

    let st0 = hub_blade_spine
        .eval_station(&dag, 0.0, 1.0e-11)
        .expect("s=0");
    assert!(norm(sub(st0.center, triple.corner.center)) < 1.0e-10);
    assert!(norm(sub(st0.spring_0, triple.corner.contacts[0])) < 1.0e-10);
    assert!(norm(sub(st0.spring_1, triple.corner.contacts[1])) < 1.0e-10);
}

#[test]
fn envelope_singularity_refusal_on_steep_radius_ramp() {
    let mut dag = SurfaceDag::new();
    // Near-tangent diffuser lip transition (angle α = 0.001 rad between two
    // shroud/diffuser walls): as the radius ramp steepens, the characteristic
    // circle radius `r √(1 - λ²)` collapses toward zero because `|λ| → cos(α/2)
    // > 1 - 1e-6`, triggering a clean `EnvelopeSingularity` refusal.
    let alpha = 0.001_f64;
    let (sa, ca) = alpha.sin_cos();
    let wall_a = dag.add_analytic(AnalyticSurface::Plane {
        origin: [0.0, 0.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        u_axis: [1.0, 0.0, 0.0],
        v_axis: [0.0, 1.0, 0.0],
    });
    let wall_b = dag.add_analytic(AnalyticSurface::Plane {
        origin: [0.0, 0.0, 0.0],
        normal: [sa, 0.0, ca],
        u_axis: [ca, 0.0, -sa],
        v_axis: [0.0, 1.0, 0.0],
    });

    // At y = 0, r0 = 2.0: exact center has z = 2.0, x = r0 * (1 - cos α) / sin α.
    let r0 = 2.0;
    let x0 = r0 * (1.0 - ca) / sa;
    let res = build_variable_radius_canal(
        &dag,
        wall_a,
        wall_b,
        (1.0, 1.0),
        1, // march along v_0 = y
        &[0.0],
        [x0, 0.0, x0 * ca - 2.0 * sa, 0.0, r0],
        |s| (s[4] - (r0 + 5000.0 * s[1]), [0.0, -5000.0, 0.0, 0.0, 1.0]),
        1.0e-12,
    );

    match res {
        Err(ProceduralBlendError::EnvelopeSingularity { abs_lambda }) => {
            assert!(
                abs_lambda >= 1.0 - 1.0e-6,
                "expected |lambda| >= 1 - 1e-6, got {abs_lambda}"
            );
        }
        other => panic!("expected EnvelopeSingularity refusal, got {other:?}"),
    }
}
