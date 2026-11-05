// A06: `unwrap_or(fallback)` may yield either the receiver or the fallback;
// both origins survive. Expected: R2-a reports stored/traced.
const MERGE_TOL: f64 = 1.0e-9; // H-3
/// @rep(entity=V, form=stored_image, role=authoritative)
pub fn stored_image(i: usize) -> Option<f64> { Some(i as f64) }
/// @rep(entity=V, form=traced_image, role=authoritative)
pub fn traced_image(i: usize) -> f64 { i as f64 }
pub fn probe(i: usize) -> bool {
    let x = stored_image(i).unwrap_or(traced_image(i));
    let y = stored_image(i + 1).unwrap_or(0.0); // H-3
    (x - y).abs() <= MERGE_TOL
}
