// A02: a base whose entity is known (E) must not pick up a field tag that
// belongs to another entity (V) just because the field name is unique.
// Expected: no R2-a finding (unresolved instead).
const MERGE_TOL: f64 = 1.0e-9; // H-3
pub struct Holder {
    /// @rep(entity=V, form=vertex_field, role=authoritative)
    pub uvx: f64,
}
/// @rep(entity=E, form=edge_param, role=authoritative)
pub fn edge_holder() -> Holder { Holder { uvx: 0.0 } } // H-3
/// @rep(entity=V, form=vertex_uv, role=authoritative)
pub fn vertex_value() -> f64 { 1.0 } // H-3
pub fn probe() -> bool {
    let h = edge_holder();
    let v = vertex_value();
    (h.uvx - v).abs() <= MERGE_TOL
}
