// Historical incident: canonical_vertices / find_dcel_vertex recovered an
// identity by a nearest uv search under a fixed tolerance.

const POINT_TOL: f64 = 1.0e-12; // H-3

/// @rep(entity=V, form=uv_per_arc, role=authoritative)
pub fn per_arc_uv(index: usize) -> [f64; 2] {
    [index as f64, 0.0]
}

pub fn find_dcel_vertex(vertices: &[[f64; 2]], uv: [f64; 2]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (index, candidate) in vertices.iter().enumerate() {
        let dx = candidate[0] - uv[0];
        let dy = candidate[1] - uv[1];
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
