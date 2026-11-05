// Control (REP-3): the function holds values of two forms of one entity, but
// the tolerance comparison only compares two values of the SAME form. REP-2's
// whole-function check flagged this; the operand-level check must not.

const MERGE_TOL: f64 = 1.0e-9; // H-3

/// @rep(entity=V, form=stored_image, role=authoritative)
pub fn stored_image(index: usize) -> [f64; 2] {
    [index as f64, 0.0]
}

/// @rep(entity=V, form=traced_image, role=authoritative)
pub fn traced_image(index: usize) -> [f64; 2] {
    [index as f64, 1.0]
}

pub fn same_stored(i: usize, j: usize) -> bool {
    let unrelated = traced_image(i);
    let a = stored_image(i);
    let b = stored_image(j);
    let gap = (a[0] - b[0]).abs();
    let _ = unrelated;
    gap <= MERGE_TOL
}
