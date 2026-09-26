//! TOPO-ATLAS-A4 required suite -- exact flux reduction: tubes first, then
//! line integration (contact-atlas Parts X-XIII, Theorems 14-18).
//!
//! Stage 1:
//! 1. `antiderivative_matches_the_exact_oracle` -- Theorem 15: the cumulative
//!    Bernstein recurrence produces `H` with `dH/du = rho` exactly, checked
//!    against the standard Bernstein derivative and a closed-form primitive.
//! 2. `tube_bound_contains_the_exact_region_integral` -- Theorem 18:
//!    `|integral_S rho| <= M area(T)`, with the constant case tight.
//! 3. `transverse_split_covers_the_cell_and_thins_the_normal` -- Cor 18.1: the
//!    direction-aware split halves the normal extent and tiles the parent cell.
//!
//! Stage 2:
//! 4. `line_integral_equals_the_exact_region_integral` -- Theorems 14/16: the
//!    assembled contour (straight edges + the synthetic graph arc) equals the
//!    independently computed region integral, and the graph arc's own line
//!    integral matches its closed form.
//! 5. `canonical_sum_contains_the_components` -- Theorem 23E.
//! 6. `flux_reduction_is_deterministic_across_three_runs` -- the exact
//!    assembly and the `flux_reduction_diag` census are bit-identical over three
//!    runs.
//!
//! `bd_bridge` and `flux_rational` are private/frozen-spine leaves, so the
//! suite compiles the module tree directly with `#[path]` (the
//! LP-TOPO-LOCAL-M12 / LP-TOPO-ATLAS-A2 precedent).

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

use crate::flux_rational::{
    RationalRefusal, bernstein_antiderivative_u, bernstein_net_derivative_u, bernstein_net_eval,
    bernstein_net_integral_unit, bernstein_net_sup_abs, canonical_envelope_sum,
    contact_arc_line_integral, tube_flux_envelope,
};
use atlas::flux_poly::{PolyTerm, Rat};

use bd_bridge::membership::{
    ParamCell, charge_integration_work, flux_reduction_census, format_flux_reduction_diag,
    reset_flux_reduction_census,
};

fn r(num: i128, den: i128) -> Rat {
    Rat::new(num, den)
}

fn term(u_pow: u32, v_pow: u32, coeff: Rat) -> PolyTerm {
    PolyTerm {
        u_pow,
        v_pow,
        coeff,
    }
}

// ---------------------------------------------------------------------------
// (1) Theorem 15: the exact Bernstein antiderivative.
// ---------------------------------------------------------------------------

#[test]
fn antiderivative_matches_the_exact_oracle() {
    // rho(u, v) = u v + 2 v, degree (1, 1). Its Bernstein net is the corner
    // grid [[0, 2], [0, 3]] (b00 = 0, b01 = 2, b10 = 0, b11 = 3).
    let rho = vec![r(0, 1), r(2, 1), r(0, 1), r(3, 1)];
    let h = bernstein_antiderivative_u(&rho, 2, 2).expect("admitted net");

    // The construction must reproduce rho under the standard Bernstein
    // derivative (a separate code path): the exact oracle identity dH/du = rho.
    let derivative = bernstein_net_derivative_u(&h, 3, 2).expect("admitted antiderivative");
    assert_eq!(derivative, rho, "dH/du must equal rho exactly");

    // H(0, v) = 0 for every v (the normalization).
    assert_eq!(
        bernstein_net_eval(&h, 3, 2, &r(0, 1), &r(3, 7)).unwrap(),
        r(0, 1)
    );

    // Closed-form oracle: H(u, v) = (u^2 / 2) v + 2 u v. At (1/3, 2/5):
    // (1/45) + (4/15) = 13/45.
    let value = bernstein_net_eval(&h, 3, 2, &r(1, 3), &r(2, 5)).unwrap();
    assert_eq!(value, r(13, 45), "closed-form primitive at (1/3, 2/5)");

    // And at (1, 1/2): H = 1/4 + 1 = 5/4.
    let value = bernstein_net_eval(&h, 3, 2, &r(1, 1), &r(1, 2)).unwrap();
    assert_eq!(value, r(5, 4));
}

// ---------------------------------------------------------------------------
// (2) Theorem 18: the tube flux bound on a known region.
// ---------------------------------------------------------------------------

#[test]
fn tube_bound_contains_the_exact_region_integral() {
    // rho(u, v) = 1 + u + v on the unit square: Bernstein net is the corner
    // grid [[1, 2], [2, 3]].
    let rho = vec![r(1, 1), r(2, 1), r(2, 1), r(3, 1)];
    let exact = bernstein_net_integral_unit(&rho, 2, 2).unwrap();
    assert_eq!(exact, r(2, 1), "integral of 1 + u + v over the unit square");
    let m = bernstein_net_sup_abs(&rho).unwrap();
    assert_eq!(m, r(3, 1), "sup |rho| = max coefficient = 3");
    let area = r(1, 1);

    let envelope = tube_flux_envelope(&m, &area).unwrap();
    assert_eq!(envelope, [r(-3, 1), r(3, 1)]);
    assert!(envelope[0] <= exact && exact <= envelope[1]);

    // The constant case is tight: rho = 5 over the unit square.
    let constant = vec![r(5, 1)];
    let exact_constant = bernstein_net_integral_unit(&constant, 1, 1).unwrap();
    let m_constant = bernstein_net_sup_abs(&constant).unwrap();
    let tight = tube_flux_envelope(&m_constant, &area).unwrap();
    assert_eq!(exact_constant, r(5, 1));
    assert_eq!(tight, [r(-5, 1), r(5, 1)]);
    assert_eq!(tight[1], exact_constant, "bound is tight for constant rho");

    // A negative density is bounded by its magnitude.
    let negative = vec![r(-7, 2)];
    let bound = tube_flux_envelope(&bernstein_net_sup_abs(&negative).unwrap(), &r(1, 1)).unwrap();
    assert_eq!(bound, [r(-7, 2), r(7, 2)]);
    assert!(bound[0] <= bernstein_net_integral_unit(&negative, 1, 1).unwrap());
}

// ---------------------------------------------------------------------------
// (3) Corollary 18.1: transverse-first splitting.
// ---------------------------------------------------------------------------

#[test]
fn transverse_split_covers_the_cell_and_thins_the_normal() {
    let cell = ParamCell {
        u_lo: 0.0,
        u_hi: 1.0,
        v_lo: 0.0,
        v_hi: 1.0,
    };

    // A horizontal arc (du = 1, dv = 0) has a vertical normal, so the split is
    // along v: the u extent is untouched and the normal (v) extent halves.
    let (c0, c1) = cell.transverse_split([1.0, 0.0]);
    assert_eq!((c0.u_lo, c0.u_hi), (0.0, 1.0));
    assert_eq!((c0.v_lo, c0.v_hi), (0.0, 0.5));
    assert_eq!((c1.v_lo, c1.v_hi), (0.5, 1.0));

    // A vertical arc (du = 0, dv = 1) has a horizontal normal: split along u.
    let (d0, d1) = cell.transverse_split([0.0, 1.0]);
    assert_eq!((d0.u_lo, d0.u_hi), (0.0, 0.5));
    assert_eq!((d0.v_lo, d0.v_hi), (0.0, 1.0));
    assert_eq!((d1.u_lo, d1.u_hi), (0.5, 1.0));

    // Tile check: the children partition the parent in both cases.
    for (a, b) in [(c0, c1), (d0, d1)] {
        let area_a = (a.u_hi - a.u_lo) * (a.v_hi - a.v_lo);
        let area_b = (b.u_hi - b.u_lo) * (b.v_hi - b.v_lo);
        assert!((area_a + area_b - 1.0).abs() < 1e-15);
    }
}

// ---------------------------------------------------------------------------
// (4) Theorems 14/16: the stage-2 line integral vs the exact region integral.
// ---------------------------------------------------------------------------

/// Exact univariate polynomial product over `Rat`.
fn poly_mul(a: &[Rat], b: &[Rat]) -> Vec<Rat> {
    let mut out = vec![Rat::zero(); a.len() + b.len() - 1];
    for (i, left) in a.iter().enumerate() {
        for (j, right) in b.iter().enumerate() {
            let product = left.mul(right).unwrap();
            out[i + j] = out[i + j].add(&product).unwrap();
        }
    }
    out
}

/// Exact integral over `[0, 1]`.
fn poly_integral_01(a: &[Rat]) -> Rat {
    let mut total = Rat::zero();
    for (index, coeff) in a.iter().enumerate() {
        total = total
            .add(&coeff.div(&Rat::int(index as i128 + 1)).unwrap())
            .unwrap();
    }
    total
}

/// The exact region integral `integral_0^1 integral_0^{phi(u)} rho dv du`, with
/// `rho = sum c_mn u^m v^n` supplied as `(m, n, num, den)`.
fn region_integral_under_graph(rho: &[(u32, u32, i128, i128)], phi: &[Rat]) -> Rat {
    let mut total = Rat::zero();
    for &(m, n, num, den) in rho {
        let coeff = Rat::new(num, den);
        let mut phi_power = vec![Rat::one()];
        for _ in 0..(n + 1) {
            phi_power = poly_mul(&phi_power, phi);
        }
        let divisor = Rat::int(n as i128 + 1);
        let mut shifted = vec![Rat::zero(); m as usize + phi_power.len()];
        for (index, value) in phi_power.iter().enumerate() {
            shifted[index + m as usize] = value.div(&divisor).unwrap().mul(&coeff).unwrap();
        }
        total = total.add(&poly_integral_01(&shifted)).unwrap();
    }
    total
}

#[test]
fn line_integral_equals_the_exact_region_integral() {
    // rho(u, v) = 2 u v + 1, so H(u, v) = u^2 v + u.
    let antiderivative = vec![term(2, 1, r(1, 1)), term(1, 0, r(1, 1))];
    let rho_terms = [(1u32, 1u32, 2i128, 1i128), (0, 0, 1, 1)];
    // The top boundary graph v = phi(u) = 1/2 + u/4.
    let phi = vec![r(1, 2), r(1, 4)];

    let exact_region = region_integral_under_graph(&rho_terms, &phi);
    assert_eq!(exact_region, r(163, 192), "hand-derived region integral");

    // The graph arc, parameterized left-to-right: u(tau) = tau,
    // v(tau) = 1/2 + tau/4.
    let graph_forward =
        contact_arc_line_integral(&antiderivative, &[r(0, 1), r(1, 1)], &[r(1, 2), r(1, 4)])
            .unwrap();
    assert_eq!(graph_forward, r(35, 192), "plain graph line integral");

    // Closed contour, counter-clockwise:
    // right edge u = 1 (v: 0 -> 3/4), the graph right-to-left, the left and
    // bottom edges (H(0, v) = 0 and dv = 0).
    let right =
        contact_arc_line_integral(&antiderivative, &[r(1, 1)], &[r(0, 1), r(3, 4)]).unwrap();
    assert_eq!(right, r(33, 32));
    let graph_oriented =
        contact_arc_line_integral(&antiderivative, &[r(1, 1), r(-1, 1)], &[r(3, 4), r(-1, 4)])
            .unwrap();
    assert_eq!(graph_oriented, r(-35, 192));
    let left =
        contact_arc_line_integral(&antiderivative, &[r(0, 1)], &[r(1, 2), r(-1, 2)]).unwrap();
    assert_eq!(left, r(0, 1));
    let bottom =
        contact_arc_line_integral(&antiderivative, &[r(0, 1), r(1, 1)], &[r(0, 1)]).unwrap();
    assert_eq!(bottom, r(0, 1));

    let contour = right
        .add(&graph_oriented)
        .unwrap()
        .add(&left)
        .unwrap()
        .add(&bottom)
        .unwrap();
    assert_eq!(contour, exact_region, "contour equals the region integral");
}

// ---------------------------------------------------------------------------
// (5) Theorem 23E: canonical envelope summation.
// ---------------------------------------------------------------------------

#[test]
fn canonical_sum_contains_the_components() {
    let resolved = vec![r(1, 3), r(2, 5)];
    let tubes = vec![[r(-1, 10), r(1, 10)], [r(-1, 20), r(1, 20)]];
    let [lo, hi] = canonical_envelope_sum(&resolved, &tubes).unwrap();
    let exact: Rat = resolved
        .iter()
        .fold(Rat::zero(), |acc, value| acc.add(value).unwrap());
    assert_eq!(lo, exact.add(&r(-3, 20)).unwrap());
    assert_eq!(hi, exact.add(&r(3, 20)).unwrap());
    assert!(lo <= exact && exact <= hi);
}

// ---------------------------------------------------------------------------
// (6) Determinism across three runs.
// ---------------------------------------------------------------------------

fn run_reduction() -> (Rat, Rat, String) {
    reset_flux_reduction_census();
    let antiderivative = vec![term(2, 1, r(1, 1)), term(1, 0, r(1, 1))];
    let phi = vec![r(1, 2), r(1, 4)];
    let exact = region_integral_under_graph(&[(1, 1, 2, 1), (0, 0, 1, 1)], &phi);
    let graph =
        contact_arc_line_integral(&antiderivative, &[r(0, 1), r(1, 1)], &[r(1, 2), r(1, 4)])
            .unwrap();
    charge_integration_work(5);
    let census = flux_reduction_census();
    (exact, graph, format_flux_reduction_diag(&census))
}

#[test]
fn flux_reduction_is_deterministic_across_three_runs() {
    let first = run_reduction();
    let second = run_reduction();
    let third = run_reduction();
    assert_eq!(first, second, "run 2 must be bit-identical to run 1");
    assert_eq!(second, third, "run 3 must be bit-identical to run 2");
    assert_eq!(
        first.2,
        "flux_reduction_diag contact_cell_count=0 integration_work_units=5"
    );
}
