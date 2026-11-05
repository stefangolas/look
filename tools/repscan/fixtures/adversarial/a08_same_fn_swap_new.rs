// A08 (swapped): the comparison is now snapped vs traced, same function in `probe`.
const MERGE_TOL: f64 = 1.0e-9; // H-3
/// @rep(entity=V, form=stored_image, role=authoritative)
pub fn stored_image(i: usize) -> f64 { i as f64 }
/// @rep(entity=V, form=traced_image, role=authoritative)
pub fn traced_image(i: usize) -> f64 { i as f64 }
/// @rep(entity=V, form=snapped_image, role=authoritative)
pub fn snapped_image(i: usize) -> f64 { i as f64 }
pub fn probe(i: usize) -> bool {
    (snapped_image(i) - traced_image(i)).abs() <= MERGE_TOL
}
