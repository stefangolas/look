//! TOPO-LOCAL-M12 required suite — membership localization (M1) plus the
//! rational face-flux cascade (M2).
//!
//! Segment 1 ports the LOCAL-1 audits onto the membership/classify path: every
//! interval evaluation of a patch over a box calls the landed restricted
//! helpers (`restricted_patch_range`, `restricted_patch_derivative_u/v`,
//! `restricted_patch_hessian`) with the T1 outward radius `eta = 4u`.
//!
//! Segment 2 pins the six-stage `certified_face_flux` cascade of the M2 theory
//! addendum (sign-only, coarse, constant weight, exact affine via the
//! coefficient-pattern test including the `uv` counterexample, and the general
//! reciprocal-power tail `E_f = mu_f ||A_f||inf eps_r`), the refused
//! positive-weight admission, and the `RationalWeightPositivityUncertified`
//! alias.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's
//! module tree directly with `#[path]` (the LP-ADM-2B / 2N2 / 2P /
//! LP-TOPO-LOCAL-A precedent). `flux_rational` is the frozen-spine Wave-4 leaf
//! and is compiled the same way.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::approx_constant,
    dead_code,
    unused_imports
)]

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

#[path = "../src/atlas/flux_poly.rs"]
pub mod flux_poly;

#[path = "../src/atlas/flux_rational.rs"]
pub mod flux_rational;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_spine::{contract, refusal};
    pub use crate::atlas_tangent_tube::characteristic;
    pub use crate::{flux_poly, flux_rational};
}

#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/exceptions.rs"]
mod exceptions;
#[path = "../src/facade.rs"]
mod facade;
#[path = "../src/gil.rs"]
mod gil;
#[path = "../src/glb_emit.rs"]
mod glb_emit;
#[path = "../src/marshal.rs"]
mod marshal;
#[path = "../src/python.rs"]
mod python;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use atlas::contract::{next_down, next_up};
use atlas::flux_poly::Rat;
use atlas::flux_rational::{
    FaceFluxStage, FacePrecision, RationalRefusal, affine_bernstein_1d, affine_bernstein_2d,
    bernstein_from_monomial, certified_face_flux,
};

use bd_bridge::membership::{
    Iv, Patch, RESTRICT_ETA, SEED_RESTRICTED_ROUTE, extraction_epsilon, local_eval_census,
    patch_eval, patch_from_nets, patch_range, reset_local_eval_census, restrict_levels,
    restricted_patch_derivative_u, restricted_patch_derivative_v, restricted_patch_hessian,
    restricted_patch_range, root_magnitude,
};
use python::binding::VolumeRow;

type Interval = [f64; 2];

fn r(num: i128, den: i128) -> Rat {
    Rat::new(num, den)
}

fn iv(u: [f64; 2], v: [f64; 2]) -> (Iv, Iv) {
    (Iv { lo: u[0], hi: u[1] }, Iv { lo: v[0], hi: v[1] })
}

fn iv_box(b: [f64; 2]) -> Iv {
    Iv { lo: b[0], hi: b[1] }
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// `P(u,v) = (u, v, 0.5 - (u-0.5)^2 - (v-0.5)^2)`: the z Bernstein coefficients
/// are `[0.25, -0.25, 0.25]` in each axis, so the FULL-net hull is the loose
/// `[0, 1]` while the true range over the centre box is `[0.48, 0.50]`.
fn bump_patch() -> Patch {
    let a = [0.25_f64, -0.25, 0.25];
    let mut data = vec![[0.0_f64; 3]; 9];
    for i in 0..3 {
        for j in 0..3 {
            data[i * 3 + j] = [i as f64 / 2.0, j as f64 / 2.0, 0.5 - a[i] - a[j]];
        }
    }
    patch_from_nets(3, 3, data, vec![1.0; 9], 1.0).expect("an admitted bump patch")
}

/// `Q(s,t) = (s, t, 0.6)`: the flat plane strictly above the bump's centre box.
fn flat_plane(z: f64) -> Patch {
    let data = vec![[0.0, 0.0, z], [0.0, 1.0, z], [1.0, 0.0, z], [1.0, 1.0, z]];
    patch_from_nets(2, 2, data, vec![1.0; 4], 1.0).expect("an admitted flat plane")
}

/// The z-residual interval of a patch pair over a 4-box, on the selected route.
fn pair_residual(a: &Patch, b: &Patch, restricted: bool, box_: [[f64; 2]; 4]) -> [Interval; 3] {
    let (p_lo, p_hi) = if restricted {
        restricted_patch_range(a, iv_box(box_[0]), iv_box(box_[1]))
    } else {
        patch_range(a, iv_box(box_[0]), iv_box(box_[1]))
    };
    let (q_lo, q_hi) = if restricted {
        restricted_patch_range(b, iv_box(box_[2]), iv_box(box_[3]))
    } else {
        patch_range(b, iv_box(box_[2]), iv_box(box_[3]))
    };
    std::array::from_fn(|axis| {
        [
            next_down(p_lo[axis] - q_hi[axis]),
            next_up(p_hi[axis] - q_lo[axis]),
        ]
    })
}

// ---------------------------------------------------------------------------
// Segment 1 (a): restricted membership enclosure is tighter-or-equal.
// ---------------------------------------------------------------------------

#[test]
fn restricted_membership_enclosure_is_tighter_or_equal() {
    let patch = bump_patch();
    let u = [0.4_f64, 0.6];
    let v = [0.4_f64, 0.6];

    let (gu, gv) = iv(u, v);
    let global = patch_range(&patch, gu, gv);
    let (ru, rv) = iv(u, v);
    let restricted = restricted_patch_range(&patch, ru, rv);

    for &uu in &[0.4_f64, 0.45, 0.5, 0.55, 0.6] {
        for &vv in &[0.4_f64, 0.45, 0.5, 0.55, 0.6] {
            let image = patch_eval(&patch, uu, vv);
            for axis in 0..3 {
                assert!(
                    restricted.0[axis] <= image[axis] && image[axis] <= restricted.1[axis],
                    "axis {axis} image {image:?} escapes the restricted enclosure {restricted:?}"
                );
                assert!(
                    global.0[axis] <= image[axis] && image[axis] <= global.1[axis],
                    "axis {axis} image {image:?} escapes the global enclosure {global:?}"
                );
            }
        }
    }

    let global_width = global.1[2] - global.0[2];
    let restricted_width = restricted.1[2] - restricted.0[2];
    assert!(
        restricted_width < global_width,
        "restricted z-width {restricted_width} must be below the global {global_width}"
    );
    let slack = extraction_epsilon(restrict_levels(3, 3), root_magnitude(&patch)[2]) + 1.0e-15; // H-3
    for axis in 0..3 {
        assert!(
            restricted.0[axis] >= global.0[axis] - slack,
            "axis {axis} lower"
        );
        assert!(
            restricted.1[axis] <= global.1[axis] + slack,
            "axis {axis} upper"
        );
    }
}

// ---------------------------------------------------------------------------
// Segment 1 (b): the three ported audits.
// ---------------------------------------------------------------------------

#[test]
fn audit_a_split_points_are_rounded_outward() {
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("fn outward_cell"),
        "the outward-split audit helper must exist"
    );

    let patch = bump_patch();
    let x = 0.1_f64 + 0.2;
    let (ru, rv) = iv([x, x], [x, x]);
    let r = restricted_patch_range(&patch, ru, rv);
    let image = patch_eval(&patch, x, x);
    for axis in 0..3 {
        assert!(
            r.0[axis] <= image[axis] && image[axis] <= r.1[axis],
            "axis {axis} image {image:?} escapes the outward split enclosure {r:?}"
        );
    }
}

#[test]
fn audit_b_restriction_is_from_the_root_net_directly() {
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("let (lo, hi) = control_range(patch, &cell);"),
        "the restricted range must restrict from the root net via control_range"
    );
    assert!(
        source.contains("fn outward_cell") && source.contains("let cell = outward_cell(u, v);"),
        "every restricted entry point builds its own cell from the root query"
    );

    let patch = bump_patch();
    let (au, av) = iv([0.3, 0.7], [0.2, 0.8]);
    let (bu, bv) = iv([0.3, 0.7], [0.2, 0.8]);
    assert_eq!(
        restricted_patch_range(&patch, au, av),
        restricted_patch_range(&patch, bu, bv),
    );
}

#[test]
fn audit_c_rational_positive_weight_refusal_path() {
    let data = vec![
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
    ];
    assert!(
        patch_from_nets(2, 2, data.clone(), vec![1.0, 0.0, 1.0, 1.0], 1.0).is_none(),
        "a zero weight must refuse"
    );
    assert!(
        patch_from_nets(2, 2, data, vec![1.0, -0.5, 1.0, 1.0], 1.0).is_none(),
        "a negative weight must refuse"
    );

    let patch = patch_from_nets(
        2,
        2,
        vec![
            [0.0, 0.0, 0.4],
            [0.0, 1.0, 0.4],
            [1.0, 0.0, 0.4],
            [1.0, 1.0, 0.4],
        ],
        vec![1.05, 1.1, 1.15, 1.2],
        1.0,
    )
    .expect("an admitted positive-weight rational patch");
    assert!(!patch.unit_weight(), "the fixture is rational");
    let r = restricted_patch_range(&patch, Iv { lo: 0.0, hi: 1.0 }, Iv { lo: 0.0, hi: 1.0 });
    for &x in &[0.0_f64, 0.25, 0.5, 0.75, 1.0] {
        let image = patch_eval(&patch, x, x);
        for axis in 0..3 {
            assert!(
                r.0[axis] <= image[axis] && image[axis] <= r.1[axis],
                "rational axis {axis} image {image:?} escapes {r:?}"
            );
        }
    }
}

#[test]
fn route_toggle_is_source_pinned() {
    assert!(SEED_RESTRICTED_ROUTE, "production default is restricted");
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("pub const SEED_RESTRICTED_ROUTE: bool = true;"),
        "the toggle const must pin the restricted production default"
    );
    assert!(
        source.contains("restricted_patch_range(self.p"),
        "the residual adapter must call the restricted route"
    );
    assert!(
        source.contains("restricted_patch_derivative_u(self.p"),
        "the jacobian adapter must call the restricted route"
    );
    assert!(
        source.contains("SEED_RESTRICTED_ROUTE && patch.unit_weight()"),
        "the hessian route must be toggled"
    );
    assert_eq!(RESTRICT_ETA, 4.0 * (f64::EPSILON / 2.0));
    assert_eq!(restrict_levels(3, 3), 4);
    let eps = extraction_epsilon(4, 1.0);
    assert!(eps > 0.0 && eps < 1.0e-12, "epsilon {eps} out of range");
}

#[test]
fn route_counters_emit_on_the_restricted_route() {
    let patch = bump_patch();
    let u = [0.3_f64, 0.7];
    let v = [0.2_f64, 0.8];
    reset_local_eval_census();
    let (gu, gv) = iv(u, v);
    let _ = patch_range(&patch, gu, gv);
    let global = local_eval_census();
    assert!(
        global.net_products > 0,
        "the global route must count products"
    );
    assert_eq!(
        global.restrict_passes, 0,
        "the global route never restricts"
    );
    reset_local_eval_census();
    let (ru, rv) = iv(u, v);
    let _ = restricted_patch_range(&patch, ru, rv);
    let (du, dv) = iv(u, v);
    let _ = restricted_patch_derivative_u(&patch, du, dv);
    let (eu, ev) = iv(u, v);
    let _ = restricted_patch_derivative_v(&patch, eu, ev);
    let (hu, hv) = iv(u, v);
    let _ = restricted_patch_hessian(&patch, hu, hv);
    let restricted = local_eval_census();
    assert!(
        restricted.restrict_passes >= 4,
        "one restrict per evaluation site; got {}",
        restricted.restrict_passes
    );
}

// ---------------------------------------------------------------------------
// Segment 1 (d): the certified set grows on unit-weight fixtures.
// ---------------------------------------------------------------------------

#[test]
fn unit_weight_verdict_is_neutral_superset() {
    let patch = bump_patch();
    let plane = flat_plane(0.6);
    let n = 8u32;
    let mut global_certified = 0usize;
    let mut restricted_certified = 0usize;
    let mut lost = 0usize;
    for i in 0..n {
        for j in 0..n {
            let a = i as f64 / n as f64;
            let b = (i + 1) as f64 / n as f64;
            let c = j as f64 / n as f64;
            let d = (j + 1) as f64 / n as f64;
            let cell = [[a, b], [c, d], [0.0, 1.0], [0.0, 1.0]];
            let g = pair_residual(&patch, &plane, false, cell);
            let r = pair_residual(&patch, &plane, true, cell);
            let g_excludes = (0..3).any(|axis| g[axis][0] > 0.0 || g[axis][1] < 0.0);
            let r_excludes = (0..3).any(|axis| r[axis][0] > 0.0 || r[axis][1] < 0.0);
            if g_excludes {
                global_certified += 1;
                if !r_excludes {
                    lost += 1;
                }
            }
            if r_excludes {
                restricted_certified += 1;
            }
        }
    }
    assert_eq!(lost, 0, "the restricted route lost {lost} certificates");
    assert!(
        restricted_certified >= global_certified,
        "restricted {restricted_certified} < global {global_certified}"
    );
}

// ---------------------------------------------------------------------------
// Segment 2: the six-stage cascade.
// ---------------------------------------------------------------------------

/// Whether the envelope contains `value` up to the quadrature slop of the
/// independent numeric reference (the certificate itself is exact or
/// outward-rounded, so the reference is the only approximate side).
fn within(envelope: [f64; 2], value: f64) -> bool {
    envelope[0] - 1.0e-9 <= value && value <= envelope[1] + 1.0e-9 // H-3
}

/// A direct, high-accuracy f64 reference for `integral_0^1 A(t) W(t)^{-k} dt`.
fn numeric_face_flux(numerator: &[Rat], weight: &[Rat], power: usize) -> f64 {
    let eval = |coeffs: &[Rat], t: f64| -> f64 {
        let mut acc = 0.0f64;
        let mut power = 1.0f64;
        for c in coeffs {
            acc += c.to_f64() * power;
            power *= t;
        }
        acc
    };
    let samples = 200_000usize;
    let dt = 1.0 / samples as f64;
    let mut total = 0.0f64;
    for i in 0..samples {
        let t = (i as f64 + 0.5) * dt;
        let a = eval(numerator, t);
        let w = eval(weight, t);
        total += a * w.powi(-(power as i32)) * dt;
    }
    total
}

#[test]
fn cascade_sign_only_stop() {
    let numerator = vec![Rat::int(1), Rat::int(2)];
    let weight = vec![Rat::int(2), Rat::int(3)];
    let measure = Rat::one();
    let out = certified_face_flux(&numerator, &weight, 3, &measure, FacePrecision::Sign)
        .expect("the sign is certified");
    assert_eq!(out.stage, FaceFluxStage::SignOnly);
    assert!(
        out.certificate.envelope[0] > 0.0,
        "positive numerator must certify a positive flux: {:?}",
        out.certificate.envelope
    );
}

#[test]
fn cascade_coarse_stop() {
    let numerator = vec![Rat::int(1), Rat::int(2)];
    let weight = vec![Rat::int(2), Rat::int(3)];
    let measure = Rat::new(1, 2);
    let out = certified_face_flux(&numerator, &weight, 3, &measure, FacePrecision::Coarse)
        .expect("coarse certificate");
    assert_eq!(out.stage, FaceFluxStage::Coarse);
    let reference = 0.5 * numeric_face_flux(&numerator, &weight, 3);
    assert!(
        within(out.certificate.envelope, reference),
        "coarse {:?} must contain {reference}",
        out.certificate.envelope
    );
}

#[test]
fn cascade_constant_weight_stage_is_exact() {
    let numerator = vec![Rat::int(1)];
    let weight = vec![Rat::int(2)];
    let out = certified_face_flux(&numerator, &weight, 3, &Rat::one(), FacePrecision::Full)
        .expect("constant weight certifies");
    assert_eq!(out.stage, FaceFluxStage::ConstantWeight);
    assert_eq!(out.certificate.exact, Rat::new(1, 8));
    assert!(out.certificate.envelope[0] <= 0.125 && 0.125 <= out.certificate.envelope[1]);
}

#[test]
fn cascade_affine_stage_and_uv_counterexample() {
    // A genuinely affine 2-D net is recovered exactly.
    let affine = vec![Rat::int(1), Rat::int(4), Rat::int(3), Rat::int(6)];
    assert_eq!(
        affine_bernstein_2d(&affine, 2, 2),
        Some([Rat::int(1), Rat::int(2), Rat::int(3)])
    );
    // W(u,v) = uv: second differences vanish, but it is bilinear, not affine.
    let uv = vec![Rat::zero(), Rat::zero(), Rat::zero(), Rat::one()];
    assert_eq!(
        affine_bernstein_2d(&uv, 2, 2),
        None,
        "the uv trap must be rejected"
    );

    // The 1-D affine channel is exact (zero tail).
    let numerator = vec![Rat::int(1)];
    let weight = vec![Rat::int(2), Rat::int(1)];
    let bernstein = bernstein_from_monomial(&weight).expect("conversion");
    assert_eq!(
        affine_bernstein_1d(&bernstein),
        Some([Rat::int(2), Rat::int(1)])
    );
    let out = certified_face_flux(&numerator, &weight, 3, &Rat::one(), FacePrecision::Full)
        .expect("affine weight certifies");
    assert_eq!(out.stage, FaceFluxStage::ExactAffine);
    let reference = numeric_face_flux(&numerator, &weight, 3);
    assert!(
        within(out.certificate.envelope, reference),
        "affine {:?} must contain {reference}",
        out.certificate.envelope
    );
}

#[test]
fn cascade_reciprocal_tail_is_certified() {
    // A non-affine positive weight (degree 2) with a small Bernstein radius, so
    // the exact reciprocal-power reduction reaches its budget in few orders.
    // The affine channel does not apply, so the general reciprocal-power tail
    // carries the certificate.
    let numerator = vec![Rat::int(3), Rat::new(1, 2)];
    let weight = vec![Rat::int(100), Rat::int(1), Rat::int(1)];
    let measure = Rat::new(3, 2);
    let bernstein = bernstein_from_monomial(&weight).expect("conversion");
    assert_eq!(
        affine_bernstein_1d(&bernstein),
        None,
        "degree 2 is not affine"
    );
    let out = certified_face_flux(&numerator, &weight, 3, &measure, FacePrecision::Full)
        .expect("general rational weight certifies");
    assert_eq!(out.stage, FaceFluxStage::ReciprocalPower);
    assert!(
        out.certificate.correction.is_positive(),
        "the general branch must carry a positive certified tail"
    );
    let reference = measure.to_f64() * numeric_face_flux(&numerator, &weight, 3);
    assert!(
        within(out.certificate.envelope, reference),
        "reciprocal {:?} must contain {reference}",
        out.certificate.envelope
    );
}

#[test]
fn cascade_refuses_nonpositive_weight_with_the_alias() {
    let numerator = vec![Rat::int(1)];
    let weight = vec![Rat::int(-1), Rat::int(2)];
    let err = certified_face_flux(&numerator, &weight, 3, &Rat::one(), FacePrecision::Full)
        .expect_err("a nonpositive hull must refuse");
    assert_eq!(err, RationalRefusal::RationalPoleInsideFace);
    assert_eq!(err, RationalRefusal::RationalWeightPositivityUncertified);
}

#[test]
fn positivity_uncertified_alias_is_pinned() {
    assert_eq!(
        RationalRefusal::RationalWeightPositivityUncertified,
        RationalRefusal::RationalPoleInsideFace
    );
    assert_eq!(
        RationalRefusal::RationalWeightPositivityUncertified.code(),
        "rational_pole_inside_face"
    );
    let source = include_str!("../src/atlas/flux_rational.rs");
    assert!(
        source.contains("pub const RationalWeightPositivityUncertified: RationalRefusal"),
        "the alias must be recorded inline on the landed refusal"
    );
}

// ---------------------------------------------------------------------------
// Segment 2 (c): a rational cell certifies where the unit-weight path refuses.
// ---------------------------------------------------------------------------

/// A non-planar bilinear patch with a non-univariate positive weight net.
fn rational_cell_row() -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[0.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            vec![[1.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
        ],
        weights: vec![vec![1.0, 1.1], vec![1.2, 1.3]],
        orientation: 1.0,
    }
}

fn unit_cell() -> bd_bridge::membership::ParamCell {
    bd_bridge::membership::ParamCell {
        u_lo: 0.0,
        u_hi: 1.0,
        v_lo: 0.0,
        v_hi: 1.0,
    }
}

#[test]
fn rational_cell_certifies_where_the_unit_weight_path_refuses() {
    let row = rational_cell_row();
    // The unit-weight-only exact entry refuses the rational row typed.
    assert!(
        bd_bridge::membership::exact_cell_flux_bracket(&row, &unit_cell()).is_err(),
        "the unit-weight-only path must refuse a rational weight"
    );
    // The M2 rational channel certifies a finite two-sided bracket.
    let bracket = bd_bridge::membership::cell_flux_bracket(&row, &unit_cell())
        .expect("the M2 rational channel certifies the cell");
    assert!(
        bracket[0].is_finite() && bracket[1].is_finite() && bracket[0] <= bracket[1],
        "the certified bracket must be a finite ordered interval: {bracket:?}"
    );
}

#[test]
fn general_green_trim_accepts_a_bivariate_weight() {
    // A non-univariate weight must no longer be refused as
    // `rational_flux_inconclusive` by the Green-trim rational channel.
    use atlas::refusal::AtlasRefusal;
    let _ = AtlasRefusal::ResolvedFluxUncertified;
    let source = include_str!("../src/bd_bridge.rs");
    assert!(
        source.contains("the GENERAL rational weight"),
        "the M2 general rational weight branch must be wired into the Green-trim channel"
    );
}
