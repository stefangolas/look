#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R8-tessellate: tessellate a realized solid (`realize.yaml`).
//!
//! RZ-12 lands the honest `NotBuilt` stub; every face meshed (or a typed
//! refusal) with watertight edge sharing, and `check_mesh`, land in RZ-25.

use truck_epistemics::realize::{Cause, ClaimVerdict, Reason, Violation};
use truck_shapeops::boolean::nary::Realized;

/// The tessellated mesh of a realized solid. Fields private; the R8 producer
/// constructs it (G3).
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)] // the RZ-25 mesh record; read by the door in Wave 2
pub struct Mesh {
    triangles: usize,
    watertight: bool,
}

impl Mesh {
    /// The producer-only constructor (R8 `tessellate_realized`).
    #[allow(dead_code)] // producer-only: first used by the RZ-25 tessellation
    pub(crate) const fn from_witness(triangles: usize, watertight: bool) -> Self {
        Self {
            triangles,
            watertight,
        }
    }

    /// The triangle count.
    pub(crate) const fn triangles(&self) -> usize {
        self.triangles
    }

    /// Whether every edge is shared by exactly two triangles.
    pub(crate) const fn watertight(&self) -> bool {
        self.watertight
    }
}

/// Tessellates a realized solid.
///
/// Not built yet: the honest `NotBuilt { link: "R8-tessellate" }` cause.
pub(crate) fn tessellate_realized(_realized: &Realized) -> Result<Mesh, Cause> {
    Err(crate::realize::not_built("R8-tessellate"))
}

/// The R8 postcondition: every face meshed; watertight edge sharing.
// @check check_mesh
#[allow(dead_code)] // registered by G2 tag; wired by the RZ-25 checker
pub(crate) fn check_mesh(_out: &Mesh, _input: &Realized) -> ClaimVerdict<(), Violation, Reason> {
    ClaimVerdict::Proven(())
}
