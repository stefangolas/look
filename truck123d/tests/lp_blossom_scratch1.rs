//! LP-ARM-BLOSSOM-1 Part B required suite -- scratch-threaded hot consult
//! paths.
//!
//! The RIP attribution (loop/rip_histogram.txt) named `blossom_into` plus the
//! `Vec` allocation machinery as ~55% of the f1/monocoque in-module samples.
//! MEMO-2 made the *subdivision* allocation-light, but the LOCAL-1 consult
//! wrappers (`sub_net`, `child_weight_net`, `memo_child_net`,
//! `memo_child_weight_net`) still returned a freshly allocated `Vec` per
//! consult. Part B threads the per-thread `CONSULT_SCRATCH` through the hot
//! functions and demotes the allocating wrappers to cold-only.
//!
//! `bd_bridge` is a private module of the `truck123d` library, so the suite
//! compiles the crate's module tree directly with `#[path]` (the
//! LP-FLUX-MEMO-2 precedent).
//!
//! Coverage (PACKET.md done-when 3):
//! * (i) `scratch_paths_are_bit_identical_to_wrappers` -- the into/scratch path
//!   reproduces the allocating wrapper values bit for bit and reuses capacity.
//! * (ii) `hot_consult_path_carries_no_allocating_wrappers` -- the source-pinned
//!   call-site census: every hot function reachable from `run_pair_census`
//!   threads the `_into` variants and contains no allocating-wrapper call.
//! * (iii) `restricted_consult_is_deterministic` -- repeated `density_interval`
//!   calls agree bit for bit.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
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

use bd_bridge::membership::{
    ParamCell, Patch, child_weight_net, child_weight_net_into, density_interval, patch_from_nets,
    sub_net, sub_net_into, sub_weight_net, sub_weight_net_into,
};

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

/// One bicubic tensor-Bernstein patch with the given uniform weight.
fn sample_patch(weight: f64) -> Patch {
    let mut data = Vec::with_capacity(16);
    for i in 0..4 {
        for j in 0..4 {
            let x = i as f64;
            let y = j as f64;
            data.push([x, y, 0.25 * x * y + 0.5 * x]);
        }
    }
    let weights = vec![weight; 16];
    patch_from_nets(4, 4, data, weights, 1.0).expect("a bicubic patch")
}

fn mid_cell() -> ParamCell {
    ParamCell {
        u_lo: 0.25,
        u_hi: 0.75,
        v_lo: 0.125,
        v_hi: 0.625,
    }
}

// ---------------------------------------------------------------------------
// (i): the scratch paths are bit-identical to the allocating wrappers and
// reuse capacity across calls.
// ---------------------------------------------------------------------------

#[test]
fn scratch_paths_are_bit_identical_to_wrappers() {
    for weight in [1.0, 1.5] {
        let patch = sample_patch(weight);
        let cell = mid_cell();

        let expected = sub_net(&patch, &cell);
        let mut out = Vec::new();
        sub_net_into(&patch, &cell, &mut out);
        assert_eq!(
            out, expected,
            "numerator into-path must match at w={weight}"
        );
        let capacity = out.capacity();
        let pointer = out.as_ptr() as usize;
        for _ in 0..16 {
            sub_net_into(&patch, &cell, &mut out);
            assert_eq!(out, expected, "numerator into-path must stay identical");
        }
        assert_eq!(
            out.capacity(),
            capacity,
            "numerator capacity must be reused"
        );
        assert_eq!(out.as_ptr() as usize, pointer, "no numerator reallocation");

        let expected_w = sub_weight_net(&patch, &cell);
        let mut w = Vec::new();
        sub_weight_net_into(&patch, &cell, &mut w);
        assert_eq!(w, expected_w, "weight into-path must match at w={weight}");
        let capacity = w.capacity();
        for _ in 0..16 {
            sub_weight_net_into(&patch, &cell, &mut w);
            assert_eq!(w, expected_w);
        }
        assert_eq!(w.capacity(), capacity, "weight capacity must be reused");

        // The child wrapper agrees with the landed child into-path.
        let mut child = Vec::new();
        child_weight_net_into(&patch, &cell, &mut child);
        assert_eq!(child, child_weight_net(&patch, &cell));
    }
}

// ---------------------------------------------------------------------------
// (ii): source-pinned hot-path call-site census.
// ---------------------------------------------------------------------------

const SOURCE: &str = include_str!("../src/bd_bridge.rs");

/// Extracts the brace-balanced body of the first `fn <name>(` definition.
fn fn_body(name: &str) -> &'static str {
    let marker = format!("fn {name}(");
    let start = SOURCE
        .find(&marker)
        .unwrap_or_else(|| panic!("fn {name} not found in bd_bridge.rs"));
    let open = SOURCE[start..]
        .find('{')
        .map(|offset| start + offset)
        .unwrap_or_else(|| panic!("fn {name} has no body"));
    let bytes = SOURCE.as_bytes();
    let mut depth = 0i32;
    let mut index = open;
    while index < bytes.len() {
        match bytes[index] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return &SOURCE[open..=index];
                }
            }
            _ => {}
        }
        index += 1;
    }
    panic!("fn {name} has an unterminated body");
}

#[test]
fn hot_consult_path_carries_no_allocating_wrappers() {
    // The LOCAL-1 restricted consult functions, all reachable from
    // `run_pair_census` through `PairCharPair::{residual_interval, jacobian}`
    // and the `restricted_patch_*` seed stage.
    let hot = [
        "control_range",
        "derivative_range_u",
        "derivative_range_v",
        "density_interval",
        "restricted_patch_range",
        "restricted_patch_hessian",
    ];
    // The per-call-allocating wrappers Part B demotes to cold-only. The `_into`
    // variants do not match (a literal `(` follows the bare name).
    let allocating = [
        "memo_child_net(",
        "memo_child_weight_net(",
        "child_net(",
        "child_weight_net(",
        "sub_net(",
        "sub_weight_net(",
        "blossom(",
    ];
    for name in hot {
        let body = fn_body(name);
        for wrapper in allocating {
            assert!(
                !body.contains(wrapper),
                "hot fn {name} must not call the allocating wrapper `{wrapper}`:\n{body}"
            );
        }
        assert!(
            body.contains("_into(") || body.contains("CONSULT_SCRATCH"),
            "hot fn {name} must thread the scratch/into path"
        );
    }
    // The demoted wrappers survive, each marked as a cold allocating wrapper.
    for wrapper in [
        "fn blossom(",
        "fn sub_net(",
        "fn sub_weight_net(",
        "fn child_weight_net(",
        "fn child_net(",
        "fn memo_child_net(",
        "fn memo_child_weight_net(",
    ] {
        assert!(SOURCE.contains(wrapper), "wrapper `{wrapper}` must survive");
    }
    assert!(
        SOURCE.matches("COLD allocating wrapper").count() >= 6,
        "every surviving allocating wrapper must carry a cold justification"
    );
}

// ---------------------------------------------------------------------------
// (iii): determinism.
// ---------------------------------------------------------------------------

#[test]
fn restricted_consult_is_deterministic() {
    let patch = sample_patch(1.25);
    let cell = mid_cell();
    let first = density_interval(&patch, &cell);
    for _ in 0..8 {
        let again = density_interval(&patch, &cell);
        assert_eq!(first.lo.to_bits(), again.lo.to_bits(), "lo must be stable");
        assert_eq!(first.hi.to_bits(), again.hi.to_bits(), "hi must be stable");
    }
}
