//! TOPO-PROBE-2 required suite — the FD-vs-analytic second-derivative
//! discriminator.
//!
//! MEASUREMENT ONLY. Changes no production verdict, numeric result, or control
//! flow. This suite (1) validates the finite-difference second-derivative method
//! against a synthetic bicubic Bezier patch with a hand-derived analytic D2, and
//! (2) reads the production dump written by `TOPO_PROBE=1` and writes the D1/D2/
//! D3/D5 CSVs through the probe entry point.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's module
//! tree directly with `#[path]` (the LP-DIAG-4 / LP-TOPO-LOCAL-M12 / PROBE-1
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

#[path = "../src/probe_tub.rs"]
mod probe_tub;

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use bd_bridge::membership::{patch_derivative_u, patch_derivative_v, patch_from_nets};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// The synthetic bicubic fixture and the hand-derived analytic D2.
// ---------------------------------------------------------------------------

fn bern(deg: usize, i: usize, t: f64) -> f64 {
    if i > deg {
        return 0.0;
    }
    let mut c = 1.0f64;
    for k in 0..i {
        c = c * (deg - k) as f64 / (k + 1) as f64;
    }
    c * (1.0 - t).powi((deg - i) as i32) * t.powi(i as i32)
}

type Net = [[[f64; 3]; 4]; 4];

/// The exact second partials `[S_uu, S_uv, S_vv]` (per axis) of the unit-weight
/// bicubic Bernstein net at `(u, v)`, from the E4 finite-difference formula.
fn exact_d2(net: &Net, u: f64, v: f64) -> [[f64; 3]; 3] {
    let mut uu = [0.0f64; 3];
    let mut uv = [0.0f64; 3];
    let mut vv = [0.0f64; 3];
    for i in 0..2 {
        for j in 0..4 {
            let b = 6.0 * bern(1, i, u) * bern(3, j, v);
            for a in 0..3 {
                uu[a] += b * (net[i + 2][j][a] - 2.0 * net[i + 1][j][a] + net[i][j][a]);
            }
        }
    }
    for i in 0..4 {
        for j in 0..2 {
            let b = 6.0 * bern(3, i, u) * bern(1, j, v);
            for a in 0..3 {
                vv[a] += b * (net[i][j + 2][a] - 2.0 * net[i][j + 1][a] + net[i][j][a]);
            }
        }
    }
    for i in 0..3 {
        for j in 0..3 {
            let b = 9.0 * bern(2, i, u) * bern(2, j, v);
            for a in 0..3 {
                uv[a] +=
                    b * (net[i + 1][j + 1][a] - net[i + 1][j][a] - net[i][j + 1][a] + net[i][j][a]);
            }
        }
    }
    [uu, uv, vv]
}

fn fixture() -> Net {
    [
        [
            [0.0, 0.0, 1.0],
            [0.2, 1.0, 1.5],
            [0.5, 2.0, 0.7],
            [0.9, 3.0, 1.2],
        ],
        [
            [0.1, 0.0, 0.4],
            [0.3, 1.1, 0.9],
            [0.6, 2.2, 1.6],
            [1.0, 3.1, 0.3],
        ],
        [
            [0.2, 0.1, 0.8],
            [0.5, 1.2, 1.1],
            [0.8, 2.4, 0.5],
            [1.2, 3.3, 1.4],
        ],
        [
            [0.4, 0.2, 1.3],
            [0.7, 1.4, 0.6],
            [1.1, 2.6, 1.0],
            [1.5, 3.6, 0.2],
        ],
    ]
}

fn patch_of(net: &Net) -> bd_bridge::membership::Patch {
    let mut numerator = Vec::new();
    for row in net {
        numerator.push(row.to_vec());
    }
    patch_from_nets(
        4,
        4,
        net.iter().flatten().copied().collect(),
        vec![1.0; 16],
        1.0,
    )
    .expect("patch")
}

fn central_second(
    p: &bd_bridge::membership::Patch,
    u: f64,
    v: f64,
    hu: f64,
    hv: f64,
) -> [[f64; 3]; 3] {
    let iv = |x: f64| bd_bridge::membership::Iv { lo: x, hi: x };
    let mid3 = |d: [bd_bridge::membership::Iv; 3]| {
        [
            0.5 * (d[0].lo + d[0].hi),
            0.5 * (d[1].lo + d[1].hi),
            0.5 * (d[2].lo + d[2].hi),
        ]
    };
    let du_p = mid3(patch_derivative_u(p, iv(u + hu), iv(v)));
    let du_m = mid3(patch_derivative_u(p, iv(u - hu), iv(v)));
    let dv_p = mid3(patch_derivative_v(p, iv(u), iv(v + hv)));
    let dv_m = mid3(patch_derivative_v(p, iv(u), iv(v - hv)));
    let duv_p = mid3(patch_derivative_u(p, iv(u), iv(v + hv)));
    let duv_m = mid3(patch_derivative_u(p, iv(u), iv(v - hv)));
    let mut uu = [0.0f64; 3];
    let mut uv = [0.0f64; 3];
    let mut vv = [0.0f64; 3];
    for a in 0..3 {
        uu[a] = (du_p[a] - du_m[a]) / (2.0 * hu);
        vv[a] = (dv_p[a] - dv_m[a]) / (2.0 * hv);
        uv[a] = (duv_p[a] - duv_m[a]) / (2.0 * hv);
    }
    [uu, uv, vv]
}

#[test]
fn fd_second_derivative_matches_the_exact_bernstein_analytic() {
    let net = fixture();
    let p = patch_of(&net);
    for &(u, v) in &[(0.25, 0.25), (0.5, 0.5), (0.75, 0.4), (0.1, 0.9)] {
        let exact = exact_d2(&net, u, v);
        let fd = central_second(&p, u, v, 1.0e-4, 1.0e-4);
        for der in 0..3 {
            for a in 0..3 {
                let e = exact[der][a];
                let f = fd[der][a];
                assert!(
                    (e - f).abs() <= 1.0e-6 * (1.0 + e.abs()), // H-3
                    "FD {der}/{a} at ({u},{v}): exact={e} fd={f}"
                );
            }
        }
    }
}

#[test]
fn global_interval_hessian_matches_the_exact_analytic() {
    let net = fixture();
    let p = patch_of(&net);
    for &(u, v) in &[(0.3, 0.6), (0.7, 0.2)] {
        let exact = exact_d2(&net, u, v);
        let h = bd_bridge::membership::patch_hessian_global(
            &p,
            bd_bridge::membership::Iv { lo: u, hi: u },
            bd_bridge::membership::Iv { lo: v, hi: v },
        );
        let got = [
            [
                0.5 * (h[0][0][0].lo + h[0][0][0].hi),
                0.5 * (h[1][0][0].lo + h[1][0][0].hi),
                0.5 * (h[2][0][0].lo + h[2][0][0].hi),
            ],
            [
                0.5 * (h[0][0][1].lo + h[0][0][1].hi),
                0.5 * (h[1][0][1].lo + h[1][0][1].hi),
                0.5 * (h[2][0][1].lo + h[2][0][1].hi),
            ],
            [
                0.5 * (h[0][1][1].lo + h[0][1][1].hi),
                0.5 * (h[1][1][1].lo + h[1][1][1].hi),
                0.5 * (h[2][1][1].lo + h[2][1][1].hi),
            ],
        ];
        for der in 0..3 {
            for a in 0..3 {
                let e = exact[der][a];
                assert!(
                    (e - got[der][a]).abs() <= 1.0e-8 * (1.0 + e.abs()), // H-3
                    "global hessian {der}/{a}: exact={e} got={}",
                    got[der][a]
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// D1/D2/D3/D5 probe driver (TOPO-PROBE-2).
//
// Ignored by default: it reads the production dump written by `TOPO_PROBE=1`
// (rows_a.txt / rows_b.txt / candidates.txt). Pure measurement; never feeds
// back into the pipeline.
// ---------------------------------------------------------------------------

#[test]
#[ignore = "TOPO-PROBE-2: reads the production dump; run with --ignored"]
fn topo_probe2_run() {
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dump = std::env::var("PROBE1_DUMP")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| manifest.join("../probe_out/2026-09-23"));
    let out = std::env::var("TOPO_PROBE_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| manifest.join("../probe_out/2026-09-24"));
    match probe_tub::run_probe2(&dump, &out) {
        Ok(msg) => eprintln!("{msg}"),
        Err(err) => panic!("probe2 failed: {err}"),
    }
}
