#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R4-classify: the graph classification of the arrangement 2-cells
//! (`realize.yaml`, T3).
//!
//! RZ-12 lands the honest `NotBuilt` stub; the implementation (one certified
//! seed per component, propagation by J(e) flips, `check_signatures`) lands in
//! RZ-30/RZ-40.
//!
//! RZ-40 de-branching: the eventual classifier consumes only the
//! carrier-agnostic `Fragments`/`LeafSolid` seam values. It must never match on
//! a surface kind: a spline trace and an analytic trace take the same
//! classification path.

use truck_epistemics::realize::Cause;

use super::nary::{not_built, Fragments, LeafSolid, Signatures};

/// One side signature per arrangement 2-cell (T3).
///
/// Not built yet: the honest `NotBuilt { link: "R4-classify" }` cause.
// @theorem T3
pub fn nary_classify(_fragments: &Fragments, _leaves: &[LeafSolid]) -> Result<Signatures, Cause> {
    Err(not_built("R4-classify"))
}
