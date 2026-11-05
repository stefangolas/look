// Historical monocoque slit: two per-arc uv images of ONE seed identity were
// compared by a fixed uv tolerance. The names carry no kernel vocabulary, so
// R2-a must find the pair through the @rep tags alone.

const POINT_TOL: f64 = 1.0e-12; // H-3

/// @rep(entity=Seed, form=uv_per_arc, role=authoritative)
pub fn image_left(seed: usize) -> [f64; 2] {
    [seed as f64, 0.0]
}

/// @rep(entity=Seed, form=uv_on_partner_face, role=authoritative)
pub fn image_right(seed: usize) -> [f64; 2] {
    [seed as f64 + 1.0e-12, 0.0] // H-3
}

pub type SlotIndex = usize;

pub fn merge_pts(seed: usize) -> Option<SlotIndex> {
    let left = image_left(seed);
    let right = image_right(seed);
    let mut best: Option<(SlotIndex, f64)> = None;
    for (index, image) in [left, right].iter().enumerate() {
        let dx = image[0] - right[0];
        let dy = image[1] - right[1];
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
