// Historical incident: canonical_cell_identity compared two derivations of
// one face identity by coordinate bits.

/// @rep(entity=F, form=face_a, role=authoritative)
pub fn face_a_bits(face: u64) -> u64 {
    face
}

/// @rep(entity=F, form=face_b, role=authoritative)
pub fn face_b_bits(face: u64) -> u64 {
    face ^ 1
}

pub fn same_face(a: u64, b: u64) -> bool {
    let left = face_a_bits(a);
    let right = face_b_bits(b);
    left.to_bits() == right.to_bits()
}
