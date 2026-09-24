//! TOPO-E4-FLOATARM required suite — the cleared control net and its E4
//! derivatives for the float search arm.
//!
//! The suite pins spec E2(4) / E4 (docs/RECURSIVE_TOPOLOGY_SPEC.md):
//!
//! * (a) E4 first/second derivatives of a synthetic rational patch match the
//!   landed interval quotient-rule oracle (`patch_hessian_global`) within the
//!   enclosure width;
//! * (b) the cleared net `g_ijkl = w_ij w'_kl (P_ij - Q_kl)` reproduces the
//!   cleared contact residual at sampled points to float roundoff;
//! * (c) the E4 cleared-net float Newton converges on a synthetic transversal
//!   fixture (the previously-dead regime: the landed evaluator polish produced
//!   zero proposals there, PROBE-2 D5's E4 arm revives them);
//! * (d) `pole_in_domain` fires on a constructed non-positive-weight pair and
//!   `non_bicubic_pair` on an out-of-scope degree.
//!
//! `bd_bridge` is a private module of the `truck123d` library and `lib.rs` is
//! outside this packet's `write_allow`, so the suite compiles the crate's module
//! tree directly with `#[path]` (the LP-DIAG-4 / PROBE-1 / PROBE-2 precedent).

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

use atlas::chart_inclusion::Interval;
use atlas_tangent_tube::characteristic::{Box4, CharacteristicPair, Point4, e4_propose_point};
use bd_bridge::membership::{
    Iv, PairNetRefusal, Patch, build_pair_net, pair_net_from_raw, patch_derivative_u,
    patch_derivative_v, patch_eval, patch_from_nets, patch_hessian_global, rational_derivative_e4,
    rational_second_e4,
};

// ---------------------------------------------------------------------------
// The synthetic bicubic fixtures and local Bernstein evaluation.
// ---------------------------------------------------------------------------

type Net = [[[f64; 3]; 4]; 4];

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

/// A well-conditioned rational bicubic patch with strictly positive, non-unit
/// weights: `P = A / W` with `A_ij = w_ij P_ij`.
fn rational_fixture() -> Patch {
    let control: Net = [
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
    ];
    let mut data = Vec::with_capacity(16);
    let mut weights = Vec::with_capacity(16);
    let mut index = 0usize;
    for i in 0..4 {
        for j in 0..4 {
            let w = 1.0 + 0.1 * index as f64;
            let p = control[i][j];
            data.push([p[0] * w, p[1] * w, p[2] * w]);
            weights.push(w);
            index += 1;
        }
    }
    patch_from_nets(4, 4, data, weights, 1.0).expect("rational fixture")
}

fn unit_patch(control: &Net) -> Patch {
    patch_from_nets(
        4,
        4,
        control.iter().flatten().copied().collect(),
        vec![1.0; 16],
        1.0,
    )
    .expect("unit fixture")
}

/// The rational weight `W(u, v)` of a knot-4 unit/rational patch from its raw
/// weight net (independent of the production evaluator).
fn weight_at(weights: &[[f64; 4]], u: f64, v: f64) -> f64 {
    let mut acc = 0.0f64;
    for i in 0..4 {
        for j in 0..4 {
            acc += bern(3, i, u) * bern(3, j, v) * weights[i][j];
        }
    }
    acc
}

fn fixture_weights() -> [[f64; 4]; 4] {
    let mut w = [[0.0f64; 4]; 4];
    let mut index = 0usize;
    for row in w.iter_mut() {
        for slot in row.iter_mut() {
            *slot = 1.0 + 0.1 * index as f64;
            index += 1;
        }
    }
    w
}

/// A `CharacteristicPair` adapter that answers only the E4 route (the float
/// proposal consumes nothing else).
struct NetPair {
    net: bd_bridge::membership::PairNet,
}

impl CharacteristicPair for NetPair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        self.net.eval(point)
    }
    fn residual_interval(&self, _box_: &Box4) -> [Interval; 3] {
        unimplemented!("the E4 float arm never consults the interval residual")
    }
    fn jacobian(&self, _box_: &Box4) -> [[Interval; 4]; 3] {
        unimplemented!("the E4 float arm never consults the interval Jacobian")
    }
    fn hessian(&self, _box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        unimplemented!("the E4 float arm never consults the interval Hessian")
    }
    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        unimplemented!("the E4 float arm never consults the normals")
    }
    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        unimplemented!("the E4 float arm never consults the normals")
    }
    fn e4_residual(&self, point: Point4) -> Option<[f64; 3]> {
        Some(self.net.eval(point))
    }
    fn e4_gradient(&self, point: Point4) -> Option<[[f64; 4]; 3]> {
        Some(self.net.gradient(point))
    }
}

fn point_iv(x: f64) -> Iv {
    Iv { lo: x, hi: x }
}

// ---------------------------------------------------------------------------
// (a) E4 first/second derivatives vs the interval quotient-rule oracle.
// ---------------------------------------------------------------------------

#[test]
fn e4_first_second_derivatives_match_the_interval_quotient_rule_oracle() {
    let patch = rational_fixture();
    let weights = fixture_weights();
    let mut evaluator_defects = 0usize;
    for &(u, v) in &[(0.25, 0.25), (0.5, 0.5), (0.75, 0.4), (0.1, 0.9)] {
        // First derivatives: the E4 quotient-rule value must lie in the landed
        // interval quotient-rule enclosure.
        let h_iv = |var: usize| {
            if var == 0 {
                patch_derivative_u(&patch, point_iv(u), point_iv(v))
            } else {
                patch_derivative_v(&patch, point_iv(u), point_iv(v))
            }
        };
        for var in 0..2 {
            let e4 = rational_derivative_e4(&patch, u, v, var);
            let oracle = h_iv(var);
            for comp in 0..3 {
                let value = e4[comp];
                let (lo, hi) = (oracle[comp].lo, oracle[comp].hi);
                assert!(
                    value >= lo - 1.0e-9 && value <= hi + 1.0e-9,
                    "E4 d{var} comp {comp} at ({u},{v}) = {value} outside oracle [{lo},{hi}]"
                );
            }
        }
        // Second derivatives: the E4 twice-applied value vs the interval
        // quotient-rule Hessian. A finite value outside the reference enclosure
        // is recorded as evaluator_defect evidence (never silently accepted).
        let hessian = patch_hessian_global(&patch, point_iv(u), point_iv(v));
        let _ = weight_at(&weights, u, v);
        for (a, b) in [(0usize, 0usize), (0, 1), (1, 1)] {
            let e4 = rational_second_e4(&patch, u, v, a, b);
            for comp in 0..3 {
                let value = e4[comp];
                let (lo, hi) = (hessian[comp][a][b].lo, hessian[comp][a][b].hi);
                let width = hi - lo;
                if !(value >= lo - 1.0e-9 * (1.0 + value.abs())
                    && value <= hi + 1.0e-9 * (1.0 + value.abs()))
                {
                    evaluator_defects += 1;
                    eprintln!(
                        "evaluator_defect risk: E4 d2 comp {comp} ({a},{b}) at ({u},{v}) = {value} \
                         outside reference [{lo},{hi}] width {width}"
                    );
                }
            }
        }
    }
    // The synthetic fixture is well conditioned: the E4 value must lie in the
    // reference enclosure (the evaluator-defect premise is not exercised here,
    // only evidenced).
    assert_eq!(
        evaluator_defects, 0,
        "E4 second derivatives escaped the interval quotient-rule enclosure"
    );
}

// ---------------------------------------------------------------------------
// (b) The cleared net reproduces the cleared residual.
// ---------------------------------------------------------------------------

#[test]
fn cleared_net_reproduces_the_cleared_contact_residual() {
    let control_a: Net = [
        [
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 2.0, 0.0],
            [0.0, 3.0, 0.0],
        ],
        [
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 2.0, 0.0],
            [1.0, 3.0, 0.0],
        ],
        [
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [2.0, 2.0, 0.0],
            [2.0, 3.0, 0.0],
        ],
        [
            [3.0, 0.0, 0.0],
            [3.0, 1.0, 0.0],
            [3.0, 2.0, 0.0],
            [3.0, 3.0, 0.0],
        ],
    ];
    let control_b: Net = [
        [
            [0.0, 0.0, -0.5],
            [0.0, 1.0, -0.5],
            [0.0, 2.0, -0.5],
            [0.0, 3.0, -0.5],
        ],
        [
            [1.0, 0.0, -0.5],
            [1.0, 1.0, -0.5],
            [1.0, 2.0, -0.5],
            [1.0, 3.0, -0.5],
        ],
        [
            [2.0, 0.0, 1.5],
            [2.0, 1.0, 1.5],
            [2.0, 2.0, 1.5],
            [2.0, 3.0, 1.5],
        ],
        [
            [3.0, 0.0, 2.5],
            [3.0, 1.0, 2.5],
            [3.0, 2.0, 2.5],
            [3.0, 3.0, 2.5],
        ],
    ];
    // Non-unit positive weights on the A side exercise the fully rational form.
    let weights_a = fixture_weights();
    let mut data_a = Vec::with_capacity(16);
    for i in 0..4 {
        for j in 0..4 {
            let w = weights_a[i][j];
            let p = control_a[i][j];
            data_a.push([p[0] * w, p[1] * w, p[2] * w]);
        }
    }
    let patch_a = patch_from_nets(
        4,
        4,
        data_a,
        weights_a.iter().flatten().copied().collect(),
        1.0,
    )
    .expect("A");
    let patch_b = unit_patch(&control_b);
    let net = build_pair_net(&patch_a, &patch_b).expect("cleared net");

    for &(u, v, s, t) in &[
        (0.2, 0.3, 0.4, 0.5),
        (0.5, 0.5, 0.5, 0.5),
        (0.8, 0.1, 0.6, 0.9),
        (0.35, 0.75, 0.15, 0.25),
    ] {
        let got = net.eval([u, v, s, t]);
        let pa = patch_eval(&patch_a, u, v);
        let pb = patch_eval(&patch_b, s, t);
        let wa = weight_at(&weights_a, u, v);
        let wb = 1.0f64;
        for comp in 0..3 {
            let expected = wa * wb * (pa[comp] - pb[comp]);
            let scale = 1.0 + expected.abs();
            assert!(
                (got[comp] - expected).abs() <= 1.0e-10 * scale,
                "cleared net comp {comp} at ({u},{v},{s},{t}): got {} expected {expected}",
                got[comp]
            );
        }
    }
}

// ---------------------------------------------------------------------------
// (c) E4 cleared-net float Newton converges on the transversal fixture.
// ---------------------------------------------------------------------------

#[test]
fn e4_newton_converges_on_the_transversal_fixture() {
    // A: the plane z = 0. B: the plane z = s - 0.5. They cross transversally
    // along {u = s, v = t, s = 0.5}. The E4 proposal starts off the root, in the
    // near-contact regime the landed evaluator polish could not leave.
    let control_a: Net =
        std::array::from_fn(|i| std::array::from_fn(|j| [i as f64 / 3.0, j as f64 / 3.0, 0.0]));
    let control_b: Net = std::array::from_fn(|k| {
        std::array::from_fn(|l| [k as f64 / 3.0, l as f64 / 3.0, k as f64 / 3.0 - 0.5])
    });
    let patch_a = unit_patch(&control_a);
    let patch_b = unit_patch(&control_b);
    let net = build_pair_net(&patch_a, &patch_b).expect("cleared net");
    let pair = NetPair { net };

    for &start in &[
        [0.52, 0.50, 0.48, 0.50],
        [0.47, 0.52, 0.52, 0.49],
        [0.55, 0.45, 0.45, 0.55],
    ] {
        let found = e4_propose_point(&pair, start).expect("E4 proposal converged");
        let (root, _correction, basin) = found;
        let residual = pair.net.eval(root);
        let magnitude =
            (residual[0] * residual[0] + residual[1] * residual[1] + residual[2] * residual[2])
                .sqrt();
        assert!(
            magnitude < 1.0e-8,
            "E4 Newton residual {magnitude} at root {root:?} from start {start:?}"
        );
        assert!(basin >= 1.0e-2, "E4 basin radius {basin} below 1e-2");
    }
}

// ---------------------------------------------------------------------------
// (d) Typed refusals.
// ---------------------------------------------------------------------------

#[test]
fn pole_in_domain_fires_on_a_nonpositive_weight_pair() {
    let data = vec![[0.0f64; 3]; 16];
    let mut bad_weights = vec![1.0f64; 16];
    bad_weights[5] = -0.25;
    let good_weights = vec![1.0f64; 16];
    let refusal = pair_net_from_raw(4, 4, &data, &bad_weights, 4, 4, &data, &good_weights)
        .expect_err("non-positive weight must refuse");
    assert_eq!(refusal, PairNetRefusal::PoleInDomain);
    assert_eq!(refusal.code(), "pole_in_domain");

    let non_bicubic = pair_net_from_raw(
        3,
        4,
        &vec![[0.0f64; 3]; 12],
        &vec![1.0; 12],
        4,
        4,
        &data,
        &good_weights,
    )
    .expect_err("degree (2,3) must refuse");
    assert_eq!(non_bicubic, PairNetRefusal::NonBicubicPair);
    assert_eq!(non_bicubic.code(), "non_bicubic_pair");
}
