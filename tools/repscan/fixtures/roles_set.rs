// Historical WAVE-4A incident: ConstraintRoles::roles was a set, so the same
// role occurring on many faces collapsed to one element.

use std::collections::BTreeSet;

pub enum ConstraintRole {
    Support,
    Symmetry,
}

pub struct ConstraintRoles {
    pub roles: BTreeSet<ConstraintRole>,
}
