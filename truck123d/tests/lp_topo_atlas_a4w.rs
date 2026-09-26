//! TOPO-ATLAS-A4W required suite -- wiring the exact flux reduction into
//! production (A4 stage 2).
//!
//! The packet wires the landed A4 primitives into the resolved-flux path:
//!
//! (a) `schedule_is_not_a_predicate` -- Corollary 18.1: routing contact
//!     refinement through `ParamCell::refine`/`transverse_split` produces the
//!     landed isotropic schedule wherever the certified direction agrees with
//!     it, and a certified refinement of the parent otherwise; the schedule
//!     never decides a bracket.
//! (b) `stitched_arc_region_flux_matches_the_region_integral` -- Theorems 16
//!     and 23E through production assembly: the stitched-graph-arc contour
//!     equals the independently integrated region integral (163/192), and the
//!     resolved arcs plus an unresolved tube assemble into the exact outward
//!     interval.
//! (c) `aggregation_is_bit_identical_across_orders_and_partitions` --
//!     Theorem E.2: exact endpoint accumulation, rounded once, is independent
//!     of insertion order and of 1/4/N partial sums.
//! (d) `budget_refusal_is_typed_and_asserts_no_geometry` -- Theorem F.2.
//! (e) `seg_bound_gate_matches_the_analytic_examples` -- Theorems B.2/B.4 plus
//!     the exact B.3 single-C `pi/4` limit.
//! (f) `flux_reduction_counters_are_deterministic` -- three-run bit identity.
//!
//! `bd_bridge` and `flux_rational` are private/frozen-spine leaves, so the
//! suite compiles the module tree directly with `#[path]` (the TOPO-ATLAS-A4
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

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use crate::flux_rational::{
    ArcFloor, BudgetRefusal, GraphArc, RationalRefusal, SegBound, SegBoundVerdict, allocate_budget,
    assemble_contact_flux, bernstein_antiderivative_u, canonical_envelope_sum,
    contact_arc_line_integral, merge_partial_envelopes, rotation_single_c_admits,
    stitched_arc_flux, tube_flux_envelope,
};
use atlas::flux_poly::{PolyTerm, Rat};

use bd_bridge::membership::{
    ParamCell, Patch, arm_certified_arc_direction, certified_arc_direction,
    charge_integration_work, clear_certified_arc_direction, contact_bracket, flux_reduction_census,
    format_flux_reduction_diag, patch_from_nets, reset_flux_reduction_census,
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

/// A bilinear patch `P(u, v) = (u, v, u v)` (unit weights, positive
/// orientation): a non-constant, sign-definite production density.
fn unit_patch() -> Patch {
    let data = vec![
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
    ];
    patch_from_nets(2, 2, data, vec![1.0, 1.0, 1.0, 1.0], 1.0).expect("valid bilinear patch")
}

// ---------------------------------------------------------------------------
// (a) Cor 18.1: the schedule is never a predicate.
// ---------------------------------------------------------------------------

fn bracket_contains(inner: (f64, f64), outer: (f64, f64)) -> bool {
    outer.0 <= inner.0 && inner.1 <= outer.1
}

fn cell_area(cell: &ParamCell) -> f64 {
    (cell.u_hi - cell.u_lo).max(0.0) * (cell.v_hi - cell.v_lo).max(0.0)
}

#[test]
fn schedule_is_not_a_predicate() {
    reset_flux_reduction_census();
    let patch = unit_patch();
    let cell = ParamCell {
        u_lo: 0.0,
        u_hi: 1.0,
        v_lo: 0.0,
        v_hi: 1.0,
    };

    // A vertical arc direction (du = 0) selects the u split, exactly the landed
    // isotropic `split` on a square cell; the certified brackets coincide.
    let (t0, t1) = cell.refine(Some([0.0, 1.0]));
    let (s0, s1) = cell.split();
    assert_eq!((t0, t1), (s0, s1), "coincident schedule must be identical");
    assert_eq!(contact_bracket(&patch, &t0), contact_bracket(&patch, &s0));
    assert_eq!(contact_bracket(&patch, &t1), contact_bracket(&patch, &s1));

    // A horizontal arc direction splits the normal (v) axis; the children tile
    // the parent and their certified brackets refine the parent's.
    let (h0, h1) = cell.refine(Some([1.0, 0.0]));
    assert_eq!((h0.u_lo, h0.u_hi), (0.0, 1.0));
    assert_eq!((h0.v_lo, h0.v_hi), (0.0, 0.5));
    assert_eq!((h1.v_lo, h1.v_hi), (0.5, 1.0));
    let parent = contact_bracket(&patch, &cell);
    assert!(bracket_contains(contact_bracket(&patch, &h0), parent));
    assert!(bracket_contains(contact_bracket(&patch, &h1), parent));
    assert!((cell_area(&h0) + cell_area(&h1) - cell_area(&cell)).abs() < 1e-15);

    // No certified direction keeps the landed schedule bit-for-bit.
    assert_eq!(cell.refine(None), cell.split());
    clear_certified_arc_direction();
    assert_eq!(cell.refine(certified_arc_direction()), cell.split());

    // The gate direction is what the scheduler consults.
    arm_certified_arc_direction([1.0, 0.0]);
    assert_eq!(certified_arc_direction(), Some([1.0, 0.0]));
    assert_eq!(
        cell.refine(certified_arc_direction()),
        cell.refine(Some([1.0, 0.0]))
    );
    clear_certified_arc_direction();
    assert_eq!(certified_arc_direction(), None);
}

// ---------------------------------------------------------------------------
// (b) Theorems 16/23E: stitched-arc region flux through production assembly.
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

/// The exact region integral `integral_0^1 integral_0^{phi(u)} rho dv du`.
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
fn stitched_arc_region_flux_matches_the_region_integral() {
    // rho(u, v) = 2 u v + 1, so H(u, v) = u^2 v + u; boundary v = 1/2 + u/4.
    let antiderivative = vec![term(2, 1, r(1, 1)), term(1, 0, r(1, 1))];
    let phi = vec![r(1, 2), r(1, 4)];
    let exact_region = region_integral_under_graph(&[(1, 1, 2, 1), (0, 0, 1, 1)], &phi);
    assert_eq!(exact_region, r(163, 192));

    // The closed contour, counter-clockwise, as a stitched chain of graph arcs:
    // right edge, top graph reversed, left edge, bottom edge.
    let arcs = vec![
        GraphArc::new(vec![r(1, 1)], vec![r(0, 1), r(3, 4)]),
        GraphArc::new(vec![r(1, 1), r(-1, 1)], vec![r(3, 4), r(-1, 4)]),
        GraphArc::new(vec![r(0, 1)], vec![r(1, 2), r(-1, 2)]),
        GraphArc::new(vec![r(0, 1), r(1, 1)], vec![r(0, 1)]),
    ];
    let stitched = stitched_arc_flux(&antiderivative, &arcs).unwrap();
    assert_eq!(stitched, exact_region, "Theorem 16 stitched contour");

    // A fully resolved region assembles to the exact zero-width interval.
    let resolved = assemble_contact_flux(&antiderivative, &arcs, &[]).unwrap();
    assert_eq!(resolved, [exact_region.clone(), exact_region.clone()]);

    // An unresolved arc keeps its tube envelope (Theorem 18), and the assembly
    // is the exact outward interval of the partition.
    let tube = tube_flux_envelope(&r(1, 4), &r(1, 2)).unwrap();
    assert_eq!(tube, [r(-1, 8), r(1, 8)]);
    let [lo, hi] = assemble_contact_flux(&antiderivative, &arcs, &[tube]).unwrap();
    assert_eq!(lo, exact_region.add(&r(-1, 8)).unwrap());
    assert_eq!(hi, exact_region.add(&r(1, 8)).unwrap());
    assert!(lo <= exact_region && exact_region <= hi);
}

// ---------------------------------------------------------------------------
// (c) Theorem E.2: order- and partition-independent exact aggregation.
// ---------------------------------------------------------------------------

#[test]
fn aggregation_is_bit_identical_across_orders_and_partitions() {
    let resolved = vec![r(1, 3), r(2, 5), r(7, 11), r(-5, 13)];
    let tubes = vec![
        [r(-1, 10), r(1, 10)],
        [r(-1, 20), r(1, 20)],
        [r(-1, 7), r(1, 7)],
    ];
    let base = canonical_envelope_sum(&resolved, &tubes).unwrap();

    // Reversed insertion order: every endpoint is an exact rational, so the
    // result is bit-identical.
    let reversed_resolved: Vec<Rat> = resolved.iter().rev().cloned().collect();
    let reversed_tubes: Vec<[Rat; 2]> = tubes.iter().rev().cloned().collect();
    assert_eq!(
        canonical_envelope_sum(&reversed_resolved, &reversed_tubes).unwrap(),
        base
    );

    // 1 / 4 / N partial sums, merged exactly (no per-step directed rounding).
    let partials_1 = vec![base.clone()];
    let partials_4 = vec![
        canonical_envelope_sum(&resolved[0..1], &tubes[0..1]).unwrap(),
        canonical_envelope_sum(&resolved[1..2], &tubes[1..2]).unwrap(),
        canonical_envelope_sum(&resolved[2..3], &[]).unwrap(),
        canonical_envelope_sum(&resolved[3..4], &tubes[2..3]).unwrap(),
    ];
    let partials_n = vec![
        canonical_envelope_sum(&resolved[3..4], &tubes[2..3]).unwrap(),
        canonical_envelope_sum(&resolved[2..3], &[]).unwrap(),
        canonical_envelope_sum(&resolved[1..2], &tubes[1..2]).unwrap(),
        canonical_envelope_sum(&resolved[0..1], &tubes[0..1]).unwrap(),
    ];
    assert_eq!(merge_partial_envelopes(&partials_1).unwrap(), base);
    assert_eq!(merge_partial_envelopes(&partials_4).unwrap(), base);
    assert_eq!(merge_partial_envelopes(&partials_n).unwrap(), base);

    // Round once: the RD / RU endpoints are functions of the exact sums alone.
    let rounded = [base[0].to_f64_down(), base[1].to_f64_up()];
    for parts in [&partials_1, &partials_4, &partials_n] {
        let merged = merge_partial_envelopes(parts).unwrap();
        assert_eq!([merged[0].to_f64_down(), merged[1].to_f64_up()], rounded);
    }
    assert!(rounded[0] <= rounded[1]);
}

// ---------------------------------------------------------------------------
// (d) Theorem F.2: the typed budget refusal.
// ---------------------------------------------------------------------------

#[test]
fn budget_refusal_is_typed_and_asserts_no_geometry() {
    let floors = vec![
        ArcFloor {
            lower: r(1, 4),
            upper: r(1, 3),
            width: r(9, 10),
        },
        ArcFloor {
            lower: r(1, 5),
            upper: r(1, 4),
            width: r(7, 10),
        },
    ];
    // sum f_low = 9/20 > B = 2/5: no certificate-only enclosure meets B.
    let refusal: BudgetRefusal = allocate_budget(&floors, &r(2, 5)).unwrap_err();
    assert_eq!(refusal.code(), "budget_refusal");
    assert!(!refusal.asserts_geometry(), "the refusal is not geometric");
    assert_eq!(refusal.requested, r(2, 5));
    assert_eq!(refusal.sum_floor_low, r(9, 20));
    assert_eq!(refusal.sum_floor_high, r(7, 12));
    assert_eq!(refusal.per_arc, floors);

    // A feasible budget returns the certified floor interval.
    assert_eq!(
        allocate_budget(&floors, &r(1, 1)).unwrap(),
        [r(9, 20), r(7, 12)]
    );
}

// ---------------------------------------------------------------------------
// (e) Theorems B.2/B.4 and the exact B.3 single-C limit.
// ---------------------------------------------------------------------------

#[test]
fn seg_bound_gate_matches_the_analytic_examples() {
    // The corrected B.5 example: kappa = 1, beta_0 = phi_0 = 0, g = 1,
    // L_xx = 0, L_x_tau = 1.1, rho_max = 1. SegBound accepts w = 0.1 with
    // rho = 2 kappa g w = 1/5.
    let gate = SegBound {
        kappa: r(1, 1),
        beta_0: r(0, 1),
        phi_0: r(0, 1),
        g: r(1, 1),
        l_xx: r(0, 1),
        l_x_tau: r(11, 10),
        rho_max: r(1, 1),
        w_min: r(1, 1_000_000),
    };
    match gate.predict(&r(1, 10)) {
        SegBoundVerdict::Accept(accepted) => {
            assert_eq!(accepted.w, r(1, 10));
            assert_eq!(accepted.rho, r(1, 5));
        }
        SegBoundVerdict::Refuse => panic!("the corrected B.5 example must accept"),
    }

    // The exact B.3 normal-form limit: with a single C = I the rotation
    // counterexample admits exactly w < pi/4, so 0.78 admits and 0.79 refuses.
    assert_eq!(rotation_single_c_admits(&r(78, 100)), Some(true));
    assert_eq!(rotation_single_c_admits(&r(79, 100)), Some(false));
    assert_eq!(rotation_single_c_admits(&r(1, 2)), Some(true));

    // A vanishing rho_max is a typed refuse, never a certificate.
    let degenerate = SegBound {
        rho_max: r(0, 1),
        ..gate
    };
    assert_eq!(degenerate.predict(&r(1, 10)), SegBoundVerdict::Refuse);
}

// ---------------------------------------------------------------------------
// (f) Determinism of the flux-reduction counters across three runs.
// ---------------------------------------------------------------------------

fn run_reduction() -> (u64, u64, String) {
    reset_flux_reduction_census();
    let patch = unit_patch();
    let cell = ParamCell::unit();
    let _ = contact_bracket(&patch, &cell);
    charge_integration_work(5);
    let census = flux_reduction_census();
    (
        census.contact_cell_count,
        census.integration_work_units,
        format_flux_reduction_diag(&census),
    )
}

#[test]
fn flux_reduction_counters_are_deterministic() {
    let first = run_reduction();
    let second = run_reduction();
    let third = run_reduction();
    assert_eq!(first, second, "run 2 must be bit-identical to run 1");
    assert_eq!(second, third, "run 3 must be bit-identical to run 2");
    assert_eq!(
        first.2,
        "flux_reduction_diag contact_cell_count=1 integration_work_units=5"
    );
}
