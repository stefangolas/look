// Historical incident: canonical_cell_identity compared two derivations of
// one face identity by coordinate bits.

/// @rep(entity=F, form=face_a, role=authoritative)
pub fn derive_left(face: u64) -> u64 {
    face
}

/// @rep(entity=F, form=face_b, role=authoritative)
pub fn derive_right(face: u64) -> u64 {
    face ^ 1
}

pub fn compare_bits(a: u64, b: u64) -> bool {
    let left = derive_left(a);
    let right = derive_right(b);
    left.to_bits() == right.to_bits()
}
