// A07: arithmetic that is not a difference, then a tolerance check, is not an
// identity/proximity claim. Expected: no BLOCKING R2-a finding.
const MERGE_TOL: f64 = 1.0e-9; // H-3
/// @rep(entity=V, form=stored_image, role=authoritative)
pub fn stored_image(i: usize) -> f64 { i as f64 }
/// @rep(entity=V, form=traced_image, role=authoritative)
pub fn traced_image(i: usize) -> f64 { i as f64 }
pub fn probe(i: usize) -> bool {
    let combined = stored_image(i) + traced_image(i);
    combined.abs() <= MERGE_TOL
}
