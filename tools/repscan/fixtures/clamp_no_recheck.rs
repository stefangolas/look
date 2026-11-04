// Historical edge_face_roots incident: a solved tau was clamped with no later
// residual evaluation.

pub fn solve_uv(point: [f64; 2]) -> [f64; 2] {
    let uv = [point[0].clamp(0.0, 1.0), point[1].clamp(0.0, 1.0)];
    uv
}
