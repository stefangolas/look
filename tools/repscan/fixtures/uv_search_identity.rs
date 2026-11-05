// Historical incident: an identity was recovered by a nearest uv search under
// a fixed tolerance. The names carry no kernel vocabulary, so the rule must
// see the two tagged derivations and the tolerance comparison.

const POINT_TOL: f64 = 1.0e-12; // H-3

/// @rep(entity=V, form=uv_per_arc, role=authoritative)
pub fn image_for(index: usize) -> [f64; 2] {
    [index as f64, 0.0]
}

/// @rep(entity=V, form=uv_on_partner_face, role=authoritative)
pub fn image_partner(index: usize) -> [f64; 2] {
    [index as f64 + 1.0e-12, 0.0] // H-3
}

pub type SlotIndex = usize;

pub fn locate_slot(seed: usize) -> Option<SlotIndex> {
    let query = image_partner(seed);
    let mut best: Option<(SlotIndex, f64)> = None;
    for index in 0..4 {
        let candidate = image_for(index);
        let dx = candidate[0] - query[0];
        let dy = candidate[1] - query[1];
        let distance = dx * dx + dy * dy;
        if distance <= POINT_TOL * POINT_TOL {
            match best {
                Some((_, best_distance)) if best_distance <= distance => {}
                _ => best = Some((index, distance)),
            }
        }
    }
    best.map(|(index, _)| index)
}
