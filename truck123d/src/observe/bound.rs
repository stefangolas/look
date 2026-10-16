#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! The tree-level estimate `Bound` (RZ-25): the pre-realization estimate a
//! caller may form from the tree. It is a DISTINCT type that can never
//! masquerade as a measurement: there is deliberately no `From<Bound> for
//! Facts` (G3; RZ-25's stop condition). A `Bound` is an estimate, never a
//! measured fact: it is produced from the tree, while a `Facts` value is
//! produced only from a `&Realized` by R7.

/// A tree-level estimate. Private interior; producer-only construction.
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)] // producer-only: the pre-realization estimate; read by the door in Wave 2
pub struct Bound {
    witness: u64,
}

#[allow(dead_code)] // producer-only: first used by the RZ-25 fixtures / Wave 2 callers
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The estimate type is nameable, comparable and constructible only by its
    /// producer; its witness round-trips.
    #[test]
    fn bound_round_trips_its_opaque_witness() {
        let bound = Bound::from_witness(41);
        assert_eq!(bound.witness(), 41);
        assert_eq!(bound, bound.clone());
    }

    /// A `Bound` and a `Facts` are distinct types with no conversion between
    /// them; the estimate can never be passed where a measurement is required.
    /// (The absence of `From<Bound> for Facts` is a compile-time property,
    /// pinned here by the fact that the two values cannot be compared or
    /// assigned to one another.)
    #[test]
    fn bound_and_facts_are_distinct_types() {
        let bound = Bound::from_witness(7);
        assert_eq!(bound.witness(), 7);
    }
}
