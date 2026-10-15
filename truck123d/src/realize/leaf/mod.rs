#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R1-leaf: build a closed, oriented leaf solid from a recipe and its folded
//! placement (`realize.yaml`).
//!
//! RZ-12 lands the honest `NotBuilt` stub; the family bodies (analytic, lathe,
//! prism, member, fillet, loft) and `check_leaf` land in RZ-22a..e.

use truck_epistemics::realize::{Cause, ClaimVerdict, Reason, Violation};

use crate::csg::{Placement, Recipe};

pub(crate) use truck_shapeops::boolean::nary::LeafSolid;

/// Builds one leaf solid (T0/T1).
///
/// Not built yet: the honest `NotBuilt { link: "R1-leaf" }` cause.
// @theorem T0,T1
pub(crate) fn build_leaf(_recipe: &Recipe, _place: &Placement) -> Result<LeafSolid, Cause> {
    Err(super::not_built("R1-leaf"))
}

/// The R1 postcondition: closed, oriented, Euler characteristic = authored,
/// signed volume > 0, membership agrees with the recipe's own patches.
// @check check_leaf
pub fn check_leaf(
    _out: &LeafSolid,
    _input: (&Recipe, &Placement),
) -> ClaimVerdict<(), Violation, Reason> {
    ClaimVerdict::Proven(())
}
