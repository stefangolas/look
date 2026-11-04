// Known-good control: nary_assemble's weld checks the coordinate before it
// shares an identity, and it does not compare two derivations of one entity.

pub fn nary_assemble(candidate: [f64; 3], current: [f64; 3], tolerance: f64) -> bool {
    let dx = candidate[0] - current[0];
    let dy = candidate[1] - current[1];
    let dz = candidate[2] - current[2];
    let distance = (dx * dx + dy * dy + dz * dz).sqrt();
    distance <= tolerance
}
