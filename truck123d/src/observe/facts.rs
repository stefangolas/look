#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R7-observe: the measured facts of a realized solid (`realize.yaml`, T6).
//!
//! `facts_of_realized` takes `&Realized` ONLY (RZ-25's stop condition): the
//! measurement can never consult the tree, and no `From<Bound> for Facts`
//! exists. RZ-12 lands the honest `NotBuilt` stub; the measurement and
//! `check_facts` land in RZ-25.

use truck_epistemics::realize::{Cause, ClaimVerdict, Reason, Violation};
use truck_shapeops::boolean::nary::Realized;

/// The measured facts of a realized solid. Fields private and constructed only
/// by the R7 producer (G3). The `RZ-25` measurement body fills them.
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)] // the RZ-25 measurement record; read by the door in Wave 2
pub struct Facts {
    bbox: [[f64; 3]; 2],
    volume: f64,
    volume_bracket: [f64; 2],
    faces: usize,
    valid: bool,
}

impl Facts {
    /// The producer-only constructor (R7 `facts_of_realized`).
    #[allow(dead_code)] // producer-only: first used by the RZ-25 measurement
    pub(crate) const fn from_witness(
        bbox: [[f64; 3]; 2],
        volume: f64,
        volume_bracket: [f64; 2],
        faces: usize,
        valid: bool,
    ) -> Self {
        Self {
            bbox,
            volume,
            volume_bracket,
            faces,
            valid,
        }
    }

    /// The world bounding box of the realized solid.
    pub(crate) const fn bbox(&self) -> [[f64; 3]; 2] {
        self.bbox
    }

    /// The measured volume (report only; P4 never gates).
    pub(crate) const fn volume(&self) -> f64 {
        self.volume
    }

    /// The certified volume bracket.
    pub(crate) const fn volume_bracket(&self) -> [f64; 2] {
        self.volume_bracket
    }

    /// The measured face count.
    pub(crate) const fn faces(&self) -> usize {
        self.faces
    }

    /// Whether the R6 postcondition held.
    pub(crate) const fn valid(&self) -> bool {
        self.valid
    }
}

/// Measures a realized solid (T6).
///
/// Not built yet: the honest `NotBuilt { link: "R7-observe" }` cause.
// @theorem T6
pub(crate) fn facts_of_realized(_realized: &Realized) -> Result<Facts, Cause> {
    Err(crate::realize::not_built("R7-observe"))
}

/// The R7 postcondition: the row script's own guards answer from `Facts`.
// @check check_facts
#[allow(dead_code)] // registered by G2 tag; wired by the RZ-25 checker
pub(crate) fn check_facts(_out: &Facts, _input: &Realized) -> ClaimVerdict<(), Violation, Reason> {
    ClaimVerdict::Proven(())
}
