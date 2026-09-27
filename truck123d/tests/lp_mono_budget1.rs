//! LP-MONO-BUDGET-1 required suite -- the admission cell-budget fix and the κ
//! display fix.
//!
//! The packet raises `BooleanVolumeOptions::max_cells` from 500,000 to
//! 1,000,000 (the fixture-proven value of
//! `lp_ratflux_diag1::solver_budget_stage_reproduces_the_witness`) and makes the
//! `NumericallyUnresolved.spent` (κ) payload report the actually-spent budget
//! rather than the former hardcoded `Budget::new(0, 0, 0)`.
//!
//! The fixtures:
//!
//! (a) `new_default_admits_the_previously_refused_synthetic` -- the DIAG-1
//!     synthetic inverts: at the old cap it declines SOLVER_BUDGET, at the new
//!     default it certifies.
//! (b) `budget_refusal_reports_nonzero_spent` -- the witness producer records
//!     the spent counters and the mapped κ payload carries them, not 0/0/0.
//! (c) `budget_stage_is_deterministic_across_three_runs` -- the trace, the
//!     mapped refusal and a real unit-weight face trace are bit-identical over
//!     three runs.
//!
//! `bd_bridge`, `flux_rational` and `flux_poly` are private/frozen-spine
//! leaves, so the suite compiles the module tree directly with `#[path]` (the
//! TOPO-ATLAS-A4W / LP-RATFLUX-DIAG-1 precedent).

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

use bd_bridge::membership::{
    BooleanVolumeOptions, BooleanVolumeRefusal, FaceFluxTraceStage, ParamCell, Patch,
    cell_flux_stage_trace, patch_from_nets, refinement_budget_stage_trace,
};
use truck_base::evidence::{Budget, Refusal, UnresolvedWitness};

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

/// The `spent` ledger of a numerically-unresolved refusal.
fn unresolved_spent(refusal: Refusal) -> Budget {
    match refusal {
        Refusal::NumericallyUnresolved { spent, .. } => spent,
        other => panic!("expected a numerically unresolved refusal, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// (a) The DIAG-1 fixture inverts: at the new default the synthetic certifies.
// ---------------------------------------------------------------------------

#[test]
fn new_default_admits_the_previously_refused_synthetic() {
    let default_cells = BooleanVolumeOptions::default().max_cells;
    assert_eq!(
        default_cells, 1_000_000,
        "LP-MONO-BUDGET-1 must raise the admission cell budget to the fixture-proven value"
    );

    // The DIAG-1 synthetic: 500,000 refinements against the old 500,000 cap, so
    // the gate `refinement >= max_cells && width > target` declined SOLVER_BUDGET.
    let old_cap = refinement_budget_stage_trace(500_000, 500_000, 1.0, 1.0e-3);
    assert_eq!(old_cap.declined, Some(FaceFluxTraceStage::SolverBudget));
    assert_eq!(
        old_cap.refusal.as_deref(),
        Some("refinement_budget_exceeded")
    );
    assert!(old_cap.bracket.is_none());
    assert!(old_cap.declined_inequality.contains("max_cells"));

    // The same synthetic geometry clears the raised gate and certifies.
    let new_default = refinement_budget_stage_trace(500_000, default_cells, 1.0, 1.0e-3);
    assert_eq!(new_default.declined, None, "{new_default:?}");
    assert!(new_default.refusal.is_none());
    assert!(
        new_default.bracket.is_some(),
        "the raised budget must admit the previously-refused synthetic"
    );
}

// ---------------------------------------------------------------------------
// (b) The κ payload reports the actually-spent budget, never the old 0/0/0.
// ---------------------------------------------------------------------------

#[test]
fn budget_refusal_reports_nonzero_spent() {
    // The fixed witness producer records the actual spend at the gate (the κ
    // field formerly hardcoded `Budget::new(0, 0, 0)`).
    bd_bridge::record_budget_spent(500_000, 12);
    assert_eq!(bd_bridge::budget_spent(), Budget::new(500_000, 0, 12));

    let mapped = bd_bridge::boolean_volume_refusal_to_refusal(
        BooleanVolumeRefusal::RefinementBudgetExceeded,
    );
    match mapped {
        Refusal::NumericallyUnresolved {
            spent,
            witness: UnresolvedWitness::DeviationUncertified,
        } => {
            assert_ne!(
                spent,
                Budget::new(0, 0, 0),
                "the κ payload must report the actual spend, not zero"
            );
            assert_eq!(spent, Budget::new(500_000, 0, 12));
        }
        other => panic!("expected budget-limited deviation_uncertified, got {other:?}"),
    }

    // The explicit-spent marshalling reports exactly the counters it is handed.
    let explicit = bd_bridge::boolean_volume_refusal_to_refusal_spent(
        BooleanVolumeRefusal::BudgetExceeded,
        Budget::new(7, 3, 1),
    );
    assert_eq!(unresolved_spent(explicit), Budget::new(7, 3, 1));
}

// ---------------------------------------------------------------------------
// (c) The budget stage is bit-identical across three runs.
// ---------------------------------------------------------------------------

#[test]
fn budget_stage_is_deterministic_across_three_runs() {
    let mut traces = Vec::new();
    let mut spent = Vec::new();
    let mut faces = Vec::new();
    for _ in 0..3 {
        bd_bridge::record_budget_spent(500_000, 12);
        traces.push(refinement_budget_stage_trace(500_000, 500_000, 1.0, 1.0e-3));
        spent.push(unresolved_spent(
            bd_bridge::boolean_volume_refusal_to_refusal(
                BooleanVolumeRefusal::RefinementBudgetExceeded,
            ),
        ));
        let patch = patch_with_weights([1.0, 1.0, 1.0, 1.0]);
        faces.push(cell_flux_stage_trace(&patch, &ParamCell::unit()));
    }
    // The traces carry NaN diagnostic fields, so compare their full Debug
    // rendering (bit-identical over three runs) rather than `PartialEq`, which
    // is not reflexive on NaN.
    let trace_repr: Vec<String> = traces.iter().map(|trace| format!("{trace:?}")).collect();
    assert_eq!(
        trace_repr[0], trace_repr[1],
        "the budget trace must be deterministic"
    );
    assert_eq!(
        trace_repr[1], trace_repr[2],
        "the budget trace must be deterministic"
    );
    assert_eq!(spent[0], spent[1], "the κ ledger must be deterministic");
    assert_eq!(spent[1], spent[2], "the κ ledger must be deterministic");
    let face_repr: Vec<String> = faces.iter().map(|face| format!("{face:?}")).collect();
    assert_eq!(
        face_repr[0], face_repr[1],
        "the unit-weight face trace must be deterministic"
    );
    assert_eq!(
        face_repr[1], face_repr[2],
        "the unit-weight face trace must be deterministic"
    );
}
