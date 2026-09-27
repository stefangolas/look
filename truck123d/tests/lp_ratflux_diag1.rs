//! LP-RATFLUX-DIAG-1 required suite -- the six-stage rational-flux stage-trace
//! instrument on a synthetic rational pair with a controlled declining stage.
//!
//! The packet is a diagnosis: it must name the declining stage of the landed
//! `certified_face_flux` cascade (and the downstream funnel solver-budget
//! gate), record the hypothesis values, and prove its own attribution by
//! re-running the cascade with the named stage's hypothesis asserted false.
//!
//! The fixtures:
//!
//! (a) `unit_weight_pair_reaches_constant_weight` -- the monocoque-class
//!     carrier (a unit-weight spline loft) takes the exact polynomial stage 4,
//!     never the reciprocal-power tail; the recorded result is exact.
//! (b) `synthetic_rational_pair_declines_at_reciprocal_power` -- a genuinely
//!     non-affine positive weight whose tail does not close within the granted
//!     order; the trace names stage 6 and reports `needed > granted`.
//! (c) `positivity_stage_reproduces_the_typed_refusal` -- the self-attribution
//!     for stage 1: forcing the positivity hypothesis false on the same data
//!     that the landed `certified_face_flux` refuses reproduces the typed
//!     `RationalWeightPositivityUncertified`.
//! (d) `solver_budget_stage_reproduces_the_witness` -- the self-attribution
//!     for the funnel's refinement-budget stage: forcing its gate false maps to
//!     the same `deviation_uncertified` witness through the landed refusal
//!     mapping.
//! (e) `six_stage_order_is_stable` -- the cascade ordinal vocabulary.
//!
//! `bd_bridge`, `flux_rational` and `flux_poly` are private/frozen-spine
//! leaves, so the suite compiles the module tree directly with `#[path]` (the
//! TOPO-ATLAS-A4W precedent).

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

use atlas::flux_poly::Rat;
use flux_rational::{FacePrecision, RationalRefusal, certified_face_flux};

use bd_bridge::membership::{
    BooleanVolumeRefusal, FaceFluxStageTrace, FaceFluxTraceStage, ParamCell, Patch,
    cell_flux_stage_trace, patch_from_nets, refinement_budget_stage_trace,
    univariate_face_flux_stage_trace,
};
use truck_base::evidence::{Refusal, UnresolvedWitness};

fn rat(num: i128, den: i128) -> Rat {
    Rat::new(num, den)
}

/// A 2x2 bilinear patch `P(u, v) = (u, v, u v)` with the supplied weight net.
fn patch_with_weights(weights: [f64; 4]) -> Patch {
    let data = vec![
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
    ];
    patch_from_nets(2, 2, data, weights.to_vec(), 1.0).expect("a valid positive-weight patch")
}

// ---------------------------------------------------------------------------
// (a) The monocoque-class carrier reaches the exact constant-weight stage.
// ---------------------------------------------------------------------------

#[test]
fn unit_weight_pair_reaches_constant_weight() {
    let patch = patch_with_weights([1.0, 1.0, 1.0, 1.0]);
    let trace = cell_flux_stage_trace(&patch, &ParamCell::unit());
    assert!(
        trace.weight_is_unit,
        "the unit carrier must be exact: {trace:?}"
    );
    assert_eq!(trace.reached, FaceFluxTraceStage::ConstantWeight);
    assert_eq!(trace.declined, None, "the exact stage must not decline");
    assert_eq!(trace.declined_code(), "none");
    assert_eq!(trace.reciprocal_granted_order, 0);
    assert!(trace.reciprocal_closed);
    assert!(
        trace.bracket.is_some(),
        "the exact polynomial stage must certify: {trace:?}"
    );
    assert!(trace.refusal.is_none());
}

// ---------------------------------------------------------------------------
// (b) A synthetic rational pair declines at stage 6 (the tail budget).
// ---------------------------------------------------------------------------

#[test]
fn synthetic_rational_pair_declines_at_reciprocal_power() {
    // A non-affine, strictly-positive weight with a relative radius close to
    // one: the granted order (min(24, M2_MAX_DEGREE / step)) cannot close the
    // certified tail. A uniform [1, 1, 1, 1] net is excluded (constant); the
    // skewed net below is genuinely non-affine and its hull is [0.001, 1.0].
    let patch = patch_with_weights([1.0, 0.001, 0.001, 0.001]);
    let trace = cell_flux_stage_trace(&patch, &ParamCell::unit());
    assert!(!trace.weight_is_unit);
    assert_eq!(trace.reached, FaceFluxTraceStage::ReciprocalPower);
    assert_eq!(trace.declined, Some(FaceFluxTraceStage::ReciprocalPower));
    assert_eq!(trace.declined_code(), "reciprocal_power");
    assert!(
        !trace.reciprocal_closed,
        "the granted order must not close the tail: {trace:?}"
    );
    assert!(
        trace.reciprocal_needed_order > trace.reciprocal_granted_order,
        "the needed order {} must exceed the granted order {}",
        trace.reciprocal_needed_order,
        trace.reciprocal_granted_order
    );
    assert!(
        trace.declined_inequality.contains("M2_TAIL_TARGET"),
        "the failing inequality must name the tail target: {}",
        trace.declined_inequality
    );
    assert!(
        trace.reciprocal_rho > 0.99,
        "rho = {}",
        trace.reciprocal_rho
    );
    assert!(
        trace.weight_lo > 0.0,
        "the positivity stage holds: {trace:?}"
    );
}

// ---------------------------------------------------------------------------
// (c) The stage-1 self-attribution: forcing positivity false reproduces the
//     typed refusal through the landed `certified_face_flux`.
// ---------------------------------------------------------------------------

#[test]
fn positivity_stage_reproduces_the_typed_refusal() {
    // W(t) = -1/2 + t has a zero inside [0, 1]; the Bernstein weight hull is
    // not strictly positive. N(t) = 1.
    let numerator = [1.0f64, 0.0];
    let weight = [-0.5f64, 1.0];
    let trace = univariate_face_flux_stage_trace(&numerator, &weight, 2);
    assert_eq!(trace.declined, Some(FaceFluxTraceStage::Positivity));
    assert_eq!(trace.declined_code(), "positivity");
    assert!(trace.weight_lo <= 0.0, "weight_lo = {}", trace.weight_lo);
    assert!(
        trace.declined_inequality.contains("<= 0"),
        "{}",
        trace.declined_inequality
    );

    // The landed six-stage cascade refuses the same typed cause on the same
    // exact data: the instrument's named stage reproduces the refusal.
    let numerator = vec![Rat::int(1), Rat::zero()];
    let weight = vec![rat(-1, 2), Rat::one()];
    let outcome = certified_face_flux(&numerator, &weight, 2, &Rat::one(), FacePrecision::Full);
    assert_eq!(
        outcome.unwrap_err(),
        RationalRefusal::RationalWeightPositivityUncertified,
        "stage 1 must reproduce the typed positivity refusal"
    );
}

// ---------------------------------------------------------------------------
// (d) The solver-budget self-attribution: forcing the refinement gate false
//     reproduces the `deviation_uncertified` witness.
// ---------------------------------------------------------------------------

#[test]
fn solver_budget_stage_reproduces_the_witness() {
    // The monocoque-class carrier is unit weight, so the refusal cannot come
    // from the rational weight hull; the mapped `deviation_uncertified` witness
    // is produced by the funnel's finite refinement budget. Force the gate
    // false: the trace names SOLVER_BUDGET and the landed mapping yields the
    // same witness.
    let trace = refinement_budget_stage_trace(500_000, 500_000, 1.0, 1.0e-3);
    assert_eq!(trace.reached, FaceFluxTraceStage::SolverBudget);
    assert_eq!(trace.declined, Some(FaceFluxTraceStage::SolverBudget));
    assert_eq!(trace.refusal.as_deref(), Some("refinement_budget_exceeded"));
    assert!(
        trace.declined_inequality.contains("max_cells"),
        "{}",
        trace.declined_inequality
    );

    assert_eq!(
        bd_bridge::boolean_volume_refusal_stage(BooleanVolumeRefusal::RefinementBudgetExceeded),
        ("SOLVER_BUDGET", "refinement_budget_exceeded")
    );
    match bd_bridge::boolean_volume_refusal_to_refusal(
        BooleanVolumeRefusal::RefinementBudgetExceeded,
    ) {
        Refusal::NumericallyUnresolved {
            witness: UnresolvedWitness::DeviationUncertified,
            ..
        } => {}
        other => panic!("expected deviation_uncertified, got {other:?}"),
    }

    // Raising the granted budget clears the gate: the same geometry closes.
    let lifted = refinement_budget_stage_trace(500_000, 1_000_000, 1.0, 1.0e-3);
    assert_eq!(lifted.declined, None);
    assert!(lifted.bracket.is_some());
}

// ---------------------------------------------------------------------------
// (e) The cascade ordinal vocabulary.
// ---------------------------------------------------------------------------

#[test]
fn six_stage_order_is_stable() {
    let stages = [
        FaceFluxTraceStage::Positivity,
        FaceFluxTraceStage::NumeratorSign,
        FaceFluxTraceStage::Coarse,
        FaceFluxTraceStage::ConstantWeight,
        FaceFluxTraceStage::ExactAffine,
        FaceFluxTraceStage::ReciprocalPower,
        FaceFluxTraceStage::SolverBudget,
    ];
    for (index, stage) in stages.iter().enumerate() {
        assert_eq!(stage.ordinal(), index as u8 + 1);
    }
    assert_eq!(FaceFluxTraceStage::Positivity.code(), "positivity");
    assert_eq!(
        FaceFluxTraceStage::ReciprocalPower.code(),
        "reciprocal_power"
    );
    assert_eq!(FaceFluxTraceStage::SolverBudget.code(), "solver_budget");
}
