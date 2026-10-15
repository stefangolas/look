#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! The tree-level estimate `Bound` (RZ-25): the pre-realization estimate a
//! caller may form from the tree. It is a DISTINCT type that can never
//! masquerade as a measurement — there is deliberately no `From<Bound> for
//! Facts` (G3; RZ-25's stop condition).

/// A tree-level estimate. Private interior; producer-only construction.
#[derive(Clone, Debug, PartialEq)]
pub struct Bound {
    witness: u64,
}

impl Bound {
    /// The producer-only constructor (R7/R8 callers that estimate before
    /// realization).
    pub(crate) const fn from_witness(witness: u64) -> Self {
        Self { witness }
    }

    /// The opaque witness (read-only).
    pub(crate) const fn witness(&self) -> u64 {
        self.witness
    }
}
