//! Contact Atlas program spine (CT-000-ATLAS-CONTRACT-SHIM).
//!
//! This module is the frozen contract layer for the Contact Atlas program
//! (`docs/CONTACT_ATLAS_BUILD_SPEC.md`; normative theory
//! `docs/CONTACT_ATLAS_SPEC.md`). Every later packet builds against these
//! types. The module is additive and inert: it changes no solver behavior, and
//! the certified boolean funnel is untouched until the integration packets wire
//! it in.
//!
//! * [`contract`] — the residual object model, the co-support oracle contract,
//!   the construction identity / cache key, and the outward-rounded interval
//!   helpers.
//! * [`scheduler`] — the deterministic best-first scheduler and its three
//!   acceptance gates.
//! * [`refusal`] — the frozen spec §26 refusal vocabulary.

pub mod contract;
pub mod refusal;
pub mod scheduler;

// CT-500 composition registration (LP-ADM-2H, additive): the Wave-4 leaves the
// frozen CT-000 spine did not declare, plus the LP-ADM-2H marching leaf. These
// lines add module paths only; no solver path changes and the wired census
// stays inert outside LOOK_TRACE.
//
// `cfg(not(test))` keeps the production registration from colliding with the
// established `#[path]` spine harnesses (e.g. `lpadm_2b_candidate_ssi`), which
// compile this file under a partial `atlas` alias and compile the leaves they
// consume separately. The leaves are exercised directly by their own `#[path]`
// suites; the production crate sees them unconditionally.
#[cfg(not(test))]
pub mod arrangement;
#[cfg(not(test))]
pub mod chart4;
#[cfg(not(test))]
pub mod chart_exclusion;
#[cfg(not(test))]
pub mod chart_inclusion;
#[cfg(not(test))]
pub mod cover;
#[cfg(not(test))]
pub mod coverage;
// LP-ADM-2L 4-D chart coverage (additive): the continuation-first `R^4`
// trichotomy engine. Same `cfg(not(test))` adaptation as the rest.
#[cfg(not(test))]
pub mod coverage4;
#[cfg(not(test))]
pub mod margin;
// LP-ADM-2I pair contact system (additive): the certified reduction of the
// `R^4 -> R^3` patch-pair contact system to the landed `R^3 -> R^2` chart
// shape. Same `cfg(not(test))` adaptation as the rest of the CT-500
// registration, so the established `#[path]` spine harnesses stay unmodified.
#[cfg(not(test))]
pub mod pair_system;
#[cfg(not(test))]
pub mod trace_march;
// LP-ADM-2N1 homogeneous nets (additive): the exact homogeneous pair polynomial
// (`F = N_p W_q - N_q W_p`), its derivative nets, the per-patch normal fields,
// the corrected section 6 early exit, and the cofactor tangent. Same
// `cfg(not(test))` adaptation as the rest of the CT-500 registration, so the
// established `#[path]` spine harnesses stay unmodified.
#[cfg(not(test))]
pub mod homogeneous;
#[cfg(not(test))]
pub mod tangent;

// LP-ELIGIBILITY-BRIDGE-1 (additive): the certified curve-flux leaf.
// Same `cfg(not(test))` adaptation as the rest of the CT-500
// registration, so the established `#[path]` spine harnesses
// (lp_curveflux1, lp_curveflux_wire1) stay unmodified.
#[cfg(not(test))]
pub mod curve_flux;
// LP-ELIGIBILITY-BRIDGE-1 dependency registration: `curve_flux` imports
// `crate::atlas::tangent_tube` and `crate::atlas::characteristic` (its
// certified slab chain and cofactor gauge), neither of which the frozen
// CT-000 spine declared. Registering the tangent-tube leaf and its
// characteristic submodule here only makes those landed imports resolve
// in the production crate; the `bd_bridge`-private `#[path]` copy is
// unchanged, so no solver path or artifact moves.
#[cfg(not(test))]
#[allow(dead_code, clippy::duplicate_mod)]
pub mod tangent_tube;
#[cfg(not(test))]
pub use tangent_tube::characteristic;

// TH-1: the test-internals door also registers the leaves the 173 `#[path]`
// harnesses included directly. Feature-gated, so the default build's module
// tree is unchanged.
#[cfg(all(feature = "test-internals", not(test)))]
pub mod bvh;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod continuation;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod cosupport;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod events;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod flux;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod flux_poly;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod flux_rational;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod graph;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod hull_gate;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod laws;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod retire;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod tangency;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod tangent_cone;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod trace_approx;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod trace_deriv;
#[cfg(all(feature = "test-internals", not(test)))]
pub mod trace_tube;

pub use contract::{
    CandidatePair, CoSupportAnswer, CoSupportOracle, ConstructionIdentity, ConstructionSubtree,
    FallbackCell, FallbackCellResidual, Orientation, PlacedConstruction, PrecisionTag,
    REFINE_FANOUT, Residual, RigidPlacement, SharedDecomposition, TraceSpanResidual, interval,
    interval_add, interval_hull, interval_scale, interval_width, next_down, next_up,
};
pub use refusal::{AtlasRefusal, LandedBooleanVolumeRefusal};
pub use scheduler::{
    AbsoluteWidthGate, BracketDecision, Candidate, DecisionGate, Gate, MixedWidthGate,
    ScheduleBudget, Scheduler, SchedulerRefusal, VolumeBracket,
};
