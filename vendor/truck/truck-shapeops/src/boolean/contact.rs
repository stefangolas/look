#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R2-contact: the n-ary broadphase + certified-trace stage (`realize.yaml`).
//!
//! RZ-12 lands the honest `NotBuilt` stub; the implementation (analytic and
//! spline carrier traces, `check_contacts`) lands in RZ-30/RZ-40.

use truck_epistemics::realize::Cause;

use super::nary::{not_built, Contacts, LeafSolid};

/// The certified contacts over every broadphase-overlapping face pair.
///
/// Not built yet: the honest `NotBuilt { link: "R2-contact" }` cause.
// @theorem S0-S5
pub fn nary_contact(_leaves: &[LeafSolid]) -> Result<Contacts, Cause> {
    Err(not_built("R2-contact"))
}
