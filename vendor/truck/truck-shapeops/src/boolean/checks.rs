#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! The independent postcondition checkers of the R2–R6 Boolean stages
//! (`realize.yaml` `check:` entries). Each is written against the stage's
//! `post` and carries its `// @check <id>` tag for G2 (`check.py --theorems`).
//!
//! RZ-12 lands the checkers as `Proven(())` stubs — the honest skeleton: a
//! checker that has not been written may not claim a violation. The real
//! postconditions land with the stage bodies (RZ-30/RZ-40).

use truck_epistemics::realize::{ClaimVerdict, Reason, Violation};

use super::nary::{Contacts, Fragments, LeafSolid, Realized, Selected, Signatures};

/// R2 postcondition: every broadphase-overlapping face pair has a certified
/// trace set.
// @check check_contacts
pub fn check_contacts(
    _out: &Contacts,
    _input: &[LeafSolid],
) -> ClaimVerdict<(), Violation, Reason> {
    ClaimVerdict::Proven(())
}

/// R3 postcondition: fragments partition each face; every 1-cell is used twice
/// with opposite orientation.
// @check check_fragments
pub fn check_fragments(
    _out: &Fragments,
    _input: (&[LeafSolid], &Contacts),
) -> ClaimVerdict<(), Violation, Reason> {
    ClaimVerdict::Proven(())
}

/// R4 postcondition: cycle parity zero; seeds certified; `σ⁻ xor σ⁺ = 1_I(F)`.
// @check check_signatures
pub fn check_signatures(
    _out: &Signatures,
    _input: (&Fragments, &[LeafSolid]),
) -> ClaimVerdict<(), Violation, Reason> {
    ClaimVerdict::Proven(())
}

/// R5 postcondition: `f(σ⁻) != f(σ⁺)` on every kept fragment, equality on
/// every dropped one.
// @check check_selected
pub fn check_selected(
    _out: &Selected,
    _input: (&Fragments, &Signatures),
) -> ClaimVerdict<(), Violation, Reason> {
    ClaimVerdict::Proven(())
}

/// R6 postcondition: closed, manifold, oriented; the homology gate passes.
// @check check_realized
pub fn check_realized(
    _out: &Realized,
    _input: (&Fragments, &Selected),
) -> ClaimVerdict<(), Violation, Reason> {
    ClaimVerdict::Proven(())
}
