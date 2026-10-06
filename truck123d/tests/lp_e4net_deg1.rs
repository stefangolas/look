//! LP-E4NET-DEG-1 required suite -- exact Bernstein degree elevation before
//! the cleared pair-net composition.
//!
//! `build_pair_net` used to refuse any pair whose nets were not exactly degree
//! `(3, 3)` (`non_bicubic_pair`). Engine cover's spline loft emits degree
//! `(3, 1)` `4x2` patches, so 512 of its pairs never built a net and the E4
//! float arm stayed inert. This packet degree-elevates BOTH patches to the
//! pair's component-wise maximum degree before the landed composition;
//! elevation is exact up to floating-point rounding, so the composed proposal
//! net is the same cleared contact system. The elevation arm covers the
//! engine-cover shape (cubic `u` profile, lower `v` station degree); a patch
//! whose `u` (row) degree is not already cubic stays outside the arm and keeps
//! its typed refusal.
//!
//! Fixtures: (i) elevation exactness (a `(3,1)` patch evaluated before/after
//! raise to `(3,3)` agrees to rounding; unit-weight and rational); (ii) the
//! previously-refused column-lower pair now builds a net while the row-lower
//! pair stays outside the arm; (iii) an already-admitted pair's net is
//! byte-identical to the landed composition; (iv) the post-fix histogram split
//! (the degree-class arm admits, only the unfixable degree refuses); (v)
//! determinism.
//!
//! `bd_bridge` is a private module of `truck123d`, so the suite compiles the
//! module tree with `#[path]` (the LP-E4NET-READ-1 / LP-MIRROR-HYG-1
//! precedent).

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

#[path = "../src/atlas/mod.rs"]
mod atlas;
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

use bd_bridge::membership::{
    PairNetRefusal, Patch, build_pair_net, pair_net_from_raw, patch_degree_raise, patch_eval,
    patch_from_nets,
};
use bd_bridge::{
    capture_end_of_run_summaries, e4net_census, record_e4net_refusal, reset_e4net_census,
};

// ---------------------------------------------------------------------------
// Fixtures. A degree-(3,1) 4x2 patch (the engine-cover shape), a degree-(3,3)
// pair, and an unfixable degree-(4,4) patch.
// ---------------------------------------------------------------------------

/// The row-major numerator of a degree-(3,1) `4x2` unit-weight patch with
/// distinct control points (8 controls).
fn deg_3_1_data() -> Vec<[f64; 3]> {
    vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.5],
        [0.0, 1.0, 0.5],
        [1.0, 1.0, 1.0],
        [0.0, 2.0, 1.0],
        [1.0, 2.0, 1.5],
        [0.5, 3.0, 1.5],
        [1.5, 3.0, 2.0],
    ]
}

fn deg_3_1() -> Patch {
    patch_from_nets(4, 2, deg_3_1_data(), vec![1.0f64; 8], 1.0).expect("degree (3,1)")
}

/// A degree-(3,1) `4x2` rational patch: the `A_ij = w_ij P_ij` numerator and
/// the strictly positive weights.
fn rational_deg_3_1() -> Patch {
    let num = deg_3_1_data();
    let weights = vec![1.0f64, 1.25, 0.75, 1.5, 1.1, 0.9, 1.3, 0.8];
    let data = num
        .iter()
        .zip(weights.iter())
        .map(|(a, w)| [a[0] * w, a[1] * w, a[2] * w])
        .collect();
    patch_from_nets(4, 2, data, weights, 1.0).expect("rational degree (3,1)")
}

/// A degree-(2,3) `3x4` unit-weight patch with distinct control points (the
/// row-degree-lower shape, raised through the u branch of the helper).
fn deg_2_3() -> Patch {
    let mut data = Vec::with_capacity(12);
    for i in 0..3 {
        for j in 0..4 {
            data.push([i as f64, j as f64, 0.25 * (i + j) as f64]);
        }
    }
    patch_from_nets(3, 4, data, vec![1.0f64; 12], 1.0).expect("degree (2,3)")
}

/// A valid unit-weight bicubic patch (the already-admitted case).
fn unit_bicubic() -> Patch {
    patch_from_nets(4, 4, vec![[0.0f64; 3]; 16], vec![1.0f64; 16], 1.0).expect("unit bicubic")
}

/// A rational bicubic patch with distinct, non-unit positive weights.
fn rational_bicubic() -> (Patch, Vec<[f64; 3]>, Vec<f64>) {
    let mut data = Vec::with_capacity(16);
    let mut weights = Vec::with_capacity(16);
    for i in 0..4 {
        for j in 0..4 {
            let w = 1.0 + 0.05 * (i * 4 + j) as f64;
            let p = [0.2 * i as f64, 0.3 * j as f64, 0.1 * (i + j) as f64];
            weights.push(w);
            data.push([p[0] * w, p[1] * w, p[2] * w]);
        }
    }
    let patch =
        patch_from_nets(4, 4, data.clone(), weights.clone(), 1.0).expect("rational bicubic");
    (patch, data, weights)
}

fn sample_points() -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for &u in &[0.0f64, 0.25, 0.5, 0.75, 1.0] {
        for &v in &[0.0f64, 0.25, 0.5, 0.75, 1.0] {
            out.push((u, v));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// (i) Elevation exactness: the represented surface is unchanged to rounding,
// for both a unit-weight and a rational (3,1) patch.
// ---------------------------------------------------------------------------

#[test]
fn elevation_preserves_the_surface_to_rounding() {
    // (3,1) exercises the column (v) branch; (2,3) exercises the row (u)
    // branch; the rational (3,1) pins the weight channel.
    for patch in [deg_3_1(), rational_deg_3_1(), deg_2_3()] {
        let raised = patch_degree_raise(&patch, 4, 4);
        for (u, v) in sample_points() {
            let before = patch_eval(&patch, u, v);
            let after = patch_eval(&raised, u, v);
            for axis in 0..3 {
                assert!(
                    (before[axis] - after[axis]).abs() < 1e-9,
                    "elevation perturbed the surface at ({u},{v}) axis {axis}: \
                     {before:?} vs {after:?}"
                );
            }
        }
        // Idempotence: raising an already-raised patch is an exact no-op.
        let again = patch_degree_raise(&raised, 4, 4);
        for (u, v) in sample_points() {
            assert_eq!(
                patch_eval(&raised, u, v),
                patch_eval(&again, u, v),
                "a repeat raise to the same target must be a clone"
            );
        }
        // Monotone: a below-current target never lowers the degree.
        let lower_target = patch_degree_raise(&raised, 4, 2);
        for (u, v) in sample_points() {
            assert_eq!(
                patch_eval(&raised, u, v),
                patch_eval(&lower_target, u, v),
                "elevation must never lower an axis below its current degree"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (ii) The previously-refused pair now builds a net at the uniform bicubic
// degree.
// ---------------------------------------------------------------------------

#[test]
fn previously_refused_degree_pair_builds_a_net() {
    let net = build_pair_net(&deg_3_1(), &unit_bicubic())
        .expect("a (3,1) / (3,3) pair elevates and builds a net");
    assert_eq!(net.dims(), [4, 4, 4, 4]);

    // Raising the (3,1) member first and then composing must yield the exact
    // same net: the admission elevates internally and is idempotent.
    let elevated = patch_degree_raise(&deg_3_1(), 4, 4);
    let direct = build_pair_net(&elevated, &unit_bicubic()).expect("the elevated pair admits");
    assert_eq!(
        format!("{net:?}"),
        format!("{direct:?}"),
        "internal elevation must match an explicit pre-elevation"
    );

    // Scope boundary: a patch whose u (row) degree is not already cubic stays
    // outside the elevation arm (this is the engine-cover shape's complement).
    let refusal = build_pair_net(&deg_2_3(), &unit_bicubic())
        .expect_err("a row-degree-2 patch is outside the elevation arm");
    assert_eq!(refusal, PairNetRefusal::NonBicubicPair);
    assert_eq!(refusal.code(), "non_bicubic_pair");
}

// ---------------------------------------------------------------------------
// (iii) An already-admitted bicubic pair's net is byte-identical to the landed
// composition.
// ---------------------------------------------------------------------------

#[test]
fn already_admitted_pair_net_is_byte_identical() {
    let (a, a_data, a_weights) = rational_bicubic();
    let (b, b_data, b_weights) = rational_bicubic();

    let via_build = build_pair_net(&a, &b).expect("bicubic pair admits");
    let via_raw = pair_net_from_raw(4, 4, &a_data, &a_weights, 4, 4, &b_data, &b_weights)
        .expect("landed composition");
    assert_eq!(
        format!("{via_build:?}"),
        format!("{via_raw:?}"),
        "an already-bicubic pair must compose byte-identically"
    );
}

// ---------------------------------------------------------------------------
// (iv) The post-fix histogram split: the degree-class arm now admits, so the
// only `non_bicubic_pair` records come from genuinely unfixable degrees; the
// census rendering is unchanged in shape. All `LOOK_TRACE` mutation lives in
// this one test so the process-global flag is not raced.
// ---------------------------------------------------------------------------

#[test]
fn post_fix_histogram_split_and_determinism() {
    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
    reset_e4net_census();
    // Trace off: a refusal attempt records nothing (strict no-op).
    let unfixable =
        patch_from_nets(5, 5, vec![[0.0f64; 3]; 25], vec![1.0f64; 25], 1.0).expect("degree (4,4)");
    assert!(build_pair_net(&unfixable, &unit_bicubic()).is_err());
    assert_eq!(e4net_census().total, 0);

    unsafe {
        std::env::set_var("LOOK_TRACE", "1");
    }
    reset_e4net_census();

    // The previously-refused degree-class arm now admits: no refusal.
    assert!(build_pair_net(&deg_3_1(), &unit_bicubic()).is_ok());
    // A pair the elevation cannot fix (degree above 3) still refuses.
    let refusal = build_pair_net(&unfixable, &unit_bicubic())
        .expect_err("a degree-(4,4) pair cannot be lowered into scope");
    assert_eq!(refusal, PairNetRefusal::NonBicubicPair);
    assert_eq!(refusal.code(), "non_bicubic_pair");
    record_e4net_refusal(refusal, 1, 2, "lp_e4net_deg1");
    // The pole arm is untouched and still names itself.
    let data = vec![[0.0f64; 3]; 16];
    let mut bad = vec![1.0f64; 16];
    bad[3] = -0.5;
    let good = [1.0f64; 16];
    let pole = pair_net_from_raw(4, 4, &data, &bad, 4, 4, &data, &good)
        .expect_err("a non-positive weight still refuses");
    assert_eq!(pole, PairNetRefusal::PoleInDomain);
    record_e4net_refusal(pole, 3, 4, "lp_e4net_deg1");

    let census = e4net_census();
    assert_eq!(census.total, 2);
    assert_eq!(census.reasons.get("non_bicubic_pair"), Some(&1));
    assert_eq!(census.reasons.get("pole_in_domain"), Some(&1));

    let lines = capture_end_of_run_summaries();
    let summary = lines
        .iter()
        .find(|line| line.starts_with("e4net_diag total="))
        .unwrap_or_else(|| panic!("the end-of-run set must render e4net_diag; got {lines:?}"));
    assert!(summary.contains("total=2"), "{summary}");
    assert!(summary.contains("non_bicubic_pair=1"), "{summary}");
    assert!(summary.contains("pole_in_domain=1"), "{summary}");
    assert!(summary.contains("lp_e4net_deg1=2"), "{summary}");

    // Determinism: an identical refusing run renders identical lines.
    reset_e4net_census();
    record_e4net_refusal(PairNetRefusal::NonBicubicPair, 1, 2, "lp_e4net_deg1");
    record_e4net_refusal(PairNetRefusal::PoleInDomain, 3, 4, "lp_e4net_deg1");
    let again = capture_end_of_run_summaries();
    assert_eq!(lines, again, "the census rendering is deterministic");

    unsafe {
        std::env::remove_var("LOOK_TRACE");
    }
}

// ---------------------------------------------------------------------------
// (v) Determinism of the elevation and the elevated admission.
// ---------------------------------------------------------------------------

#[test]
fn e4net_deg1_elevated_admission_is_deterministic() {
    let first = build_pair_net(&deg_3_1(), &unit_bicubic()).expect("admits");
    let second = build_pair_net(&deg_3_1(), &unit_bicubic()).expect("admits");
    assert_eq!(format!("{first:?}"), format!("{second:?}"));

    let r1 = patch_degree_raise(&rational_deg_3_1(), 4, 4);
    let r2 = patch_degree_raise(&rational_deg_3_1(), 4, 4);
    for (u, v) in sample_points() {
        assert_eq!(patch_eval(&r1, u, v), patch_eval(&r2, u, v));
    }
}
