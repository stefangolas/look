#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R5-select: the ONE fragment-selection rule (`realize.yaml`, T2).
//!
//! RZ-12 lands the honest `NotBuilt` stub; the implementation (keep F iff
//! `f(σ⁻) != f(σ⁺)`, `check_selected`, the n = 2 equivalence pin) lands in
//! RZ-23.

use truck_epistemics::realize::Cause;

use super::boolfn::BoolFn;
use super::nary::{not_built, Fragments, Selected, Signatures};

/// The fragments kept by the one selection rule (T2).
///
/// Not built yet: the honest `NotBuilt { link: "R5-select" }` cause.
// @theorem T2
pub fn nary_select(
    _f: &BoolFn,
    _fragments: &Fragments,
    _signatures: &Signatures,
) -> Result<Selected, Cause> {
    Err(not_built("R5-select"))
}
