//! LP-POINT-FORM-1 required suite -- the degenerate-cell point-form fast path
//! and its per-site attribution.
//!
//! Coverage (PACKET.md done-when 2):
//! * (i) `site_attribution_partitions_the_population` -- the new per-site
//!   sub-counters partition the width records, and the range site splits into
//!   degenerate-cell vs non-degenerate traffic.
//! * (ii) `fast_path_contains_the_true_point_value` -- the degenerate-cell fast
//!   path returns a sound enclosure of the true point value on constructed
//!   unit-weight and rational patches (range and point derivatives).
//! * (iii) `fast_path_width_is_bounded_by_the_landed_width` -- the fast path's
//!   width at the same cell is a small multiple of the landed path's.
//! * (iv) `non_degenerate_cells_are_byte_identical` -- with the fast path
//!   toggled off, every restricted entry point is bit-identical on a box.
//! * (v) `point_form_and_census_are_deterministic` -- repeated runs agree.
//! * plus the rank-3 near-singular constructed pair containment.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-WIDTH-FOLD-1 /
//! LP-PERF-INSTR-1 precedent).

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
    Iv, Patch, WIDTH_SITES, WidthSite, format_local_eval_width_site_diag, local_eval_width_census,
    patch_eval, patch_from_nets, point_form_enabled, reset_local_eval_width_census,
    restricted_patch_derivative_u, restricted_patch_derivative_v, restricted_patch_hessian,
    restricted_patch_range, set_point_form_enabled,
};

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// `P(u,v) = (u, v, 0.5 - (u-0.5)^2 - (v-0.5)^2)`: a curved unit-weight patch
/// whose exact value at `(0.5, 0.5)` is `(0.5, 0.5, 0.5)` and whose point
/// derivatives there are exactly `(1,0,0)` and `(0,1,0)`.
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

/// The exact rationalization of [`bump_patch`] (`w = 2`, `A = 2 P`): the
/// quotient `A / W` is the same surface, so the same exact values hold.
fn rational_bump_patch() -> Patch {
    let a = [0.25_f64, -0.25, 0.25];
    let mut data = vec![[0.0_f64; 3]; 9];
    for i in 0..3 {
        for j in 0..3 {
            let unit = [i as f64 / 2.0, j as f64 / 2.0, 0.5 - a[i] - a[j]];
            data[i * 3 + j] = [unit[0] * 2.0, unit[1] * 2.0, unit[2] * 2.0];
        }
    }
    patch_from_nets(3, 3, data, vec![2.0; 9], 1.0).expect("an admitted rational patch")
}

fn iv(lo: f64, hi: f64) -> Iv {
    Iv { lo, hi }
}

fn bits_range(r: ([f64; 3], [f64; 3])) -> Vec<u64> {
    let mut out = Vec::with_capacity(6);
    for axis in 0..3 {
        out.push(r.0[axis].to_bits());
        out.push(r.1[axis].to_bits());
    }
    out
}

fn bits_ivs(v: [Iv; 3]) -> Vec<u64> {
    let mut out = Vec::with_capacity(6);
    for entry in v {
        out.push(entry.lo.to_bits());
        out.push(entry.hi.to_bits());
    }
    out
}

fn bits_hessian(h: [[[Iv; 2]; 2]; 3]) -> Vec<u64> {
    let mut out = Vec::with_capacity(24);
    for component in h {
        for row in component {
            for entry in row {
                out.push(entry.lo.to_bits());
                out.push(entry.hi.to_bits());
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// (i) Per-site attribution.
// ---------------------------------------------------------------------------

#[test]
fn site_attribution_partitions_the_population() {
    assert!(point_form_enabled(), "the fast path defaults on");
    assert_eq!(WIDTH_SITES, 4);

    let patch = bump_patch();
    reset_local_eval_width_census();

    let _ = restricted_patch_range(&patch, iv(0.2, 0.8), iv(0.2, 0.8));
    let _ = restricted_patch_range(&patch, iv(0.5, 0.5), iv(0.5, 0.5));
    let _ = restricted_patch_derivative_u(&patch, iv(0.2, 0.8), iv(0.2, 0.8));
    let _ = restricted_patch_derivative_v(&patch, iv(0.2, 0.8), iv(0.2, 0.8));
    let _ = restricted_patch_hessian(&patch, iv(0.2, 0.8), iv(0.2, 0.8));

    let census = local_eval_width_census();
    let sites: u64 = census.site_samples.iter().sum();
    assert_eq!(sites, census.samples, "every width has exactly one site");
    assert!(census.site_samples[WidthSite::Range as usize] > 0);
    assert!(census.site_samples[WidthSite::DerivativeU as usize] > 0);
    assert!(census.site_samples[WidthSite::DerivativeV as usize] > 0);
    assert!(census.site_samples[WidthSite::Hessian as usize] > 0);
    assert_eq!(
        census.range_degenerate, 1,
        "the point query is the degenerate range record"
    );
    assert_eq!(
        census.range_non_degenerate, 1,
        "the box query is the non-degenerate range record"
    );

    let line = format_local_eval_width_site_diag(&census);
    assert!(line.starts_with("local_eval_width_site_diag"));
    assert!(line.contains("local_eval_width_range_degenerate=1"));
    assert!(line.contains("local_eval_width_range_non_degenerate=1"));
}

// ---------------------------------------------------------------------------
// (ii) Soundness of the point-form enclosure.
// ---------------------------------------------------------------------------

#[test]
fn fast_path_contains_the_true_point_value() {
    let unit = bump_patch();
    let rational = rational_bump_patch();
    let exact_range = [0.5, 0.5, 0.5];
    let exact_du = [1.0, 0.0, 0.0];
    let exact_dv = [0.0, 1.0, 0.0];
    let point = iv(0.5, 0.5);

    for patch in [&unit, &rational] {
        let (lo, hi) = restricted_patch_range(patch, point, point);
        for axis in 0..3 {
            assert!(
                lo[axis] <= exact_range[axis] && exact_range[axis] <= hi[axis],
                "range axis {axis}: [{}, {}] must contain {}",
                lo[axis],
                hi[axis],
                exact_range[axis]
            );
        }

        let du = restricted_patch_derivative_u(patch, point, point);
        let dv = restricted_patch_derivative_v(patch, point, point);
        for axis in 0..3 {
            assert!(
                du[axis].lo <= exact_du[axis] && exact_du[axis] <= du[axis].hi,
                "du axis {axis}: must contain {}",
                exact_du[axis]
            );
            assert!(
                dv[axis].lo <= exact_dv[axis] && exact_dv[axis] <= dv[axis].hi,
                "dv axis {axis}: must contain {}",
                exact_dv[axis]
            );
        }

        // The landed restricted path is sound at the same cell too.
        set_point_form_enabled(false);
        let (llo, lhi) = restricted_patch_range(patch, point, point);
        set_point_form_enabled(true);
        for axis in 0..3 {
            assert!(
                llo[axis] <= exact_range[axis] && exact_range[axis] <= lhi[axis],
                "landed range axis {axis} must contain the point value"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (iii) The fast path width is a small multiple of the landed width.
// ---------------------------------------------------------------------------

#[test]
fn fast_path_width_is_bounded_by_the_landed_width() {
    let patch = bump_patch();
    let points = [0.25, 0.5, 0.75];

    for &u in &points {
        for &v in &points {
            set_point_form_enabled(true);
            let (flo, fhi) = restricted_patch_range(&patch, iv(u, u), iv(v, v));
            set_point_form_enabled(false);
            let (llo, lhi) = restricted_patch_range(&patch, iv(u, u), iv(v, v));
            set_point_form_enabled(true);

            for axis in 0..3 {
                let fast = fhi[axis] - flo[axis];
                let landed = lhi[axis] - llo[axis];
                assert!(
                    fast <= 8.0 * landed + f64::MIN_POSITIVE,
                    "fast width {fast} at ({u},{v}) axis {axis} must be within 8x of landed {landed}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// (iv) Non-degenerate cells are byte-identical with the fast path off.
// ---------------------------------------------------------------------------

#[test]
fn non_degenerate_cells_are_byte_identical() {
    let patch = bump_patch();
    let u = iv(0.2, 0.8);
    let v = iv(0.1, 0.9);

    set_point_form_enabled(true);
    let on_range = restricted_patch_range(&patch, u, v);
    let on_du = restricted_patch_derivative_u(&patch, u, v);
    let on_dv = restricted_patch_derivative_v(&patch, u, v);
    let on_h = restricted_patch_hessian(&patch, u, v);

    set_point_form_enabled(false);
    let off_range = restricted_patch_range(&patch, u, v);
    let off_du = restricted_patch_derivative_u(&patch, u, v);
    let off_dv = restricted_patch_derivative_v(&patch, u, v);
    let off_h = restricted_patch_hessian(&patch, u, v);
    set_point_form_enabled(true);

    assert_eq!(bits_range(on_range), bits_range(off_range), "range");
    assert_eq!(bits_ivs(on_du), bits_ivs(off_du), "derivative_u");
    assert_eq!(bits_ivs(on_dv), bits_ivs(off_dv), "derivative_v");
    assert_eq!(bits_hessian(on_h), bits_hessian(off_h), "hessian");
}

// ---------------------------------------------------------------------------
// The rank-3 near-singular constructed pair: containment of the residual.
// ---------------------------------------------------------------------------

/// A near-singular pair: `Q` is `P` tilted by a tiny `z` slope, so at the
/// contact point `(0.5, 0.5)` the two tangent planes are almost parallel and the
/// pair system's 3x3 minors are tiny. The point-form residual enclosure must
/// still contain the true residual.
#[test]
fn near_singular_pair_residual_containment() {
    let p = bump_patch();
    let shear = 1.0e-7;
    let a = [0.25_f64, -0.25, 0.25];
    let mut q_data = vec![[0.0_f64; 3]; 9];
    for i in 0..3 {
        for j in 0..3 {
            let u = i as f64 / 2.0;
            q_data[i * 3 + j] = [u, j as f64 / 2.0, 0.5 - a[i] - a[j] + shear * (u - 0.5)];
        }
    }
    let q = patch_from_nets(3, 3, q_data, vec![1.0; 9], 1.0).expect("an admitted tilted patch");

    let point = iv(0.5, 0.5);
    let (plo, phi) = restricted_patch_range(&p, point, point);
    let (qlo, qhi) = restricted_patch_range(&q, point, point);
    let exact_p = patch_eval(&p, 0.5, 0.5);
    let exact_q = patch_eval(&q, 0.5, 0.5);

    for axis in 0..3 {
        let residual_lo = plo[axis] - qhi[axis];
        let residual_hi = phi[axis] - qlo[axis];
        let exact = exact_p[axis] - exact_q[axis];
        assert!(
            residual_lo <= exact && exact <= residual_hi,
            "residual axis {axis}: [{residual_lo}, {residual_hi}] must contain {exact}"
        );
    }
}

// ---------------------------------------------------------------------------
// (v) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn point_form_and_census_are_deterministic() {
    let patch = bump_patch();
    let run = || {
        reset_local_eval_width_census();
        let range = restricted_patch_range(&patch, iv(0.5, 0.5), iv(0.5, 0.5));
        let du = restricted_patch_derivative_u(&patch, iv(0.5, 0.5), iv(0.5, 0.5));
        let dv = restricted_patch_derivative_v(&patch, iv(0.5, 0.5), iv(0.5, 0.5));
        let h = restricted_patch_hessian(&patch, iv(0.5, 0.5), iv(0.5, 0.5));
        (
            bits_range(range),
            bits_ivs(du),
            bits_ivs(dv),
            bits_hessian(h),
            local_eval_width_census(),
        )
    };
    let first = run();
    let second = run();
    assert_eq!(
        first, second,
        "the fast path and census must be deterministic"
    );
}
