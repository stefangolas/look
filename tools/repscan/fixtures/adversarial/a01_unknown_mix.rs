// A01: a known producer combined with an unknown call must stay UNRESOLVED,
// not look fully resolved. Expected: R2-a reports nothing, unresolved += 1.
const MERGE_TOL: f64 = 1.0e-9; // H-3
/// @rep(entity=V, form=stored_image, role=authoritative)
pub fn stored_image(i: usize) -> f64 { i as f64 }
pub fn mystery(i: usize) -> f64 { i as f64 * 2.0 } // H-3
pub fn probe(i: usize, j: usize) -> bool {
    let a = stored_image(i);
    let b = mystery(j);
    (a - b).abs() <= MERGE_TOL
}
