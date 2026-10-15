// RZ-01: the membership funnel, moved whole out of `bd_bridge.rs` as the
// independent oracle (CSG realization build spec section 8.1). `bd_bridge`
// re-exports this module, so every `bd_bridge::membership::...` path resolves
// unchanged.

#[allow(dead_code)]
pub mod membership;
