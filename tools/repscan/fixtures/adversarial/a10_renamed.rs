// A10: a03 with every local renamed; findings must be identical.
const MERGE_TOL: f64 = 1.0e-9; // H-3
/// @rep(entity=V, form=stored_image, role=authoritative)
pub fn stored_image(i: usize) -> f64 { i as f64 }
/// @rep(entity=V, form=traced_image, role=authoritative)
pub fn traced_image(i: usize) -> f64 { i as f64 }
pub fn probe(k: usize, cond: bool) -> bool {
    let mut first = stored_image(k);
    if cond {
        first = traced_image(k);
    }
    let second = stored_image(k + 1);
    (first - second).abs() <= MERGE_TOL
}
