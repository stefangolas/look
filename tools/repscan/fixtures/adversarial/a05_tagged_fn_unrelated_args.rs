// A05: a tagged producer called with an argument of another producer returns
// ITS declared form, not the union of its inputs. Expected: no R2-a finding
// (both operands are stored images).
const MERGE_TOL: f64 = 1.0e-9; // H-3
/// @rep(entity=V, form=stored_image, role=authoritative)
pub fn stored_image(seed: f64) -> f64 { seed }
/// @rep(entity=V, form=traced_image, role=authoritative)
pub fn traced_image(i: usize) -> f64 { i as f64 }
pub fn probe(i: usize) -> bool {
    let t = traced_image(i);
    let a = stored_image(t);
    let b = stored_image(t + 1.0); // H-3
    (a - b).abs() <= MERGE_TOL
}
