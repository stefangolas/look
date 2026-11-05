// A03b: after the branch, x may be the stored OR the traced image. Comparing
// it with another traced image is a cross-producer comparison on the path
// where the branch was not taken. Expected: R2-a reports stored/traced.
const MERGE_TOL: f64 = 1.0e-9; // H-3
/// @rep(entity=V, form=stored_image, role=authoritative)
pub fn stored_image(i: usize) -> f64 { i as f64 }
/// @rep(entity=V, form=traced_image, role=authoritative)
pub fn traced_image(i: usize) -> f64 { i as f64 }
pub fn probe(i: usize, flag: bool) -> bool {
    let mut x = stored_image(i);
    if flag {
        x = traced_image(i);
    }
    let y = traced_image(i + 1);
    (x - y).abs() <= MERGE_TOL
}
