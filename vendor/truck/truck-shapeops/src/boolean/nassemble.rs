#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R6-assemble: the result assembly and homology gate (`realize.yaml`, S10).
//!
//! RZ-12 lands the honest `NotBuilt` stub; the implementation (kept-fragment
//! assembly, closed/manifold/oriented gate, `check_realized`) lands in RZ-30.
//!
//! RZ-40 de-branching: assembly consumes only the carrier-agnostic
//! `Fragments`/`Selected` seam values and never matches on a surface kind, so
//! a spline trace cannot be refused here for being spline (the E7 defect).

use truck_epistemics::realize::Cause;

use super::nary::{not_built, Fragments, Realized, Selected};

/// The closed, manifold, oriented result assembled from kept fragments.
///
/// Not built yet: the honest `NotBuilt { link: "R6-assemble" }` cause.
// @theorem S10
pub fn nary_assemble(_fragments: &Fragments, _selected: &Selected) -> Result<Realized, Cause> {
    Err(not_built("R6-assemble"))
}
