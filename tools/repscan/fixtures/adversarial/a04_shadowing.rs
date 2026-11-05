// A04: an inner-block shadow must not overwrite the outer binding.
// Expected: no R2-a finding (the outer x and y are both stored images).
const MERGE_TOL: f64 = 1.0e-9; // H-3
/// @rep(entity=V, form=stored_image, role=authoritative)
pub fn stored_image(i: usize) -> f64 { i as f64 }
/// @rep(entity=V, form=traced_image, role=authoritative)
pub fn traced_image(i: usize) -> f64 { i as f64 }
pub fn probe(i: usize) -> bool {
    let x = stored_image(i);
    {
        let x = traced_image(i);
        let _ = x;
    }
    let y = stored_image(i + 1);
    (x - y).abs() <= MERGE_TOL
}
