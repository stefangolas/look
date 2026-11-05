// Historical edge_face_roots incident: deduplication compared tau only and so
// discarded distinct (edge, face) incidences that shared a parameter.

#[derive(Clone)]
pub struct EdgeFaceRoot {
    pub edge: u32,
    pub face: u32,
    pub tau: f64,
}

pub fn dedup_edge_roots(roots: &mut Vec<EdgeFaceRoot>) {
    roots.dedup_by(|a, b| a.tau == b.tau);
}
