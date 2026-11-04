// Historical monocoque slit: two per-arc uv images of ONE seed identity were
// merged by placing both under a fixed uv tolerance.

const POINT_TOL: f64 = 1.0e-12; // H-3

/// @rep(entity=Seed, form=uv_per_arc, role=authoritative)
pub fn seed_uv_per_arc(seed: usize) -> [f64; 2] {
    [seed as f64, 0.0]
}

/// @rep(entity=Seed, form=uv_on_partner_face, role=authoritative)
pub fn seed_uv_on_partner_face(seed: usize) -> [f64; 2] {
    [seed as f64 + 1.0e-12, 0.0] // H-3
}

pub fn canonical_points(seed: usize) -> bool {
    let left = seed_uv_per_arc(seed);
    let right = seed_uv_on_partner_face(seed);
    let mut best = f64::INFINITY;
    for _ in 0..1 {
        let dx = left[0] - right[0];
        let distance = dx * dx;
        if distance <= POINT_TOL * POINT_TOL {
            best = best.min(distance);
        }
    }
    best <= POINT_TOL
}
