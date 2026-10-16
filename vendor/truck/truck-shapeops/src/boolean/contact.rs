#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R2-contact: the n-ary broadphase + certified-trace stage (`realize.yaml`).
//!
//! RZ-12 lands the honest `NotBuilt` stub. RZ-29 widened the seam so the input
//! ([`LeafSolid`], carrying its authored boundary) and the output ([`Contacts`],
//! carrying the broadphase-overlapping face pairs with their certified
//! [`RegularChart`](super::nary::RegularChart) trace sets) both carry real
//! geometry; the implementation (analytic and spline carrier traces,
//! `check_contacts`) still lands in RZ-30/RZ-40. This stub names the widened
//! output type.

use truck_epistemics::realize::Cause;

use super::nary::{not_built, Contacts, LeafSolid};

/// The certified contacts over every broadphase-overlapping face pair.
///
/// Not built yet: the honest `NotBuilt { link: "R2-contact" }` cause.
// @theorem S0-S5
pub fn nary_contact(_leaves: &[LeafSolid]) -> Result<Contacts, Cause> {
    Err(not_built("R2-contact"))
}
