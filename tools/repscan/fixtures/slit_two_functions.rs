// Known miss (REP-3): the monocoque slit's real shape. Two producers' images
// of one vertex are packed into a plain list, and a DIFFERENT function merges
// the list by a fixed tolerance. R2-a is intra-procedural, so inside
// `merge_list` the operands are untracked parameters and it stays quiet.
// The test asserts the miss; flip it when cross-function flow lands.

const MERGE_TOL: f64 = 1.0e-12; // H-3

/// @rep(entity=V, form=stored_image, role=authoritative)
pub fn stored_image(index: usize) -> [f64; 2] {
    [index as f64, 0.0]
}

/// @rep(entity=V, form=traced_image, role=derived, from=V.stored_image)
pub fn traced_image(index: usize) -> [f64; 2] {
    [index as f64 + 1.0e-12, 0.0] // H-3
}

pub fn merge_list(points: &[[f64; 2]]) -> usize {
    let mut count = 0usize;
    for (i, p) in points.iter().enumerate() {
        let mut merged = false;
        for q in &points[..i] {
            if (p[0] - q[0]).abs() <= MERGE_TOL && (p[1] - q[1]).abs() <= MERGE_TOL {
                merged = true;
            }
        }
        if !merged {
            count += 1;
        }
    }
    count
}

pub fn build(index: usize) -> usize {
    let points = vec![stored_image(index), traced_image(index)];
    merge_list(&points)
}
