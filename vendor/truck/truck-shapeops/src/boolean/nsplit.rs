#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R3-split: the arrangement fragmenter (`realize.yaml`).
//!
//! RZ-12 lands the honest `NotBuilt` stub; the implementation (the
//! partition/gluing invariant, `check_split`) lands in RZ-30.

use truck_epistemics::realize::Cause;

use super::nary::{not_built, Contacts, Fragments, LeafSolid};

/// The arrangement fragments partitioning every face of every leaf.
///
/// Not built yet: the honest `NotBuilt { link: "R3-split" }` cause.
// @theorem S9
pub fn nary_split(_leaves: &[LeafSolid], _contacts: &Contacts) -> Result<Fragments, Cause> {
    Err(not_built("R3-split"))
}
