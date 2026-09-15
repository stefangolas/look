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
