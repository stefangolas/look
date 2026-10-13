//! BO-071 harness: the dead-code reachability probe.
//!
//! Compiles the full module tree exactly like the bc076_wiring harness and
//! references ONLY the production roots (the pyd's pyo3 surface plus the
//! direct entries the census/stitcher drive). Everything rustc's dead_code
//! lint reports as never-used from these roots is transitively unreachable
//! from production — the false-start census, computed by the compiler
//! instead of by grep.
//!
//! Run:  cargo test -p truck123d --locked --test deadcode_probe --no-run 2>&1
//! Harvest: "never used" warnings, file:line + symbol.
//! This test intentionally does nothing at runtime; its value is the
//! compile-time lint. Do not add #[allow(dead_code)] here.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    unused_imports,
    unused_variables,
    unused_mut,
    unused_parens
)]

#[path = "../src/atlas/mod.rs"]
mod atlas;
#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/exceptions.rs"]
mod exceptions;
#[path = "../src/facade.rs"]
mod facade;
#[path = "../src/gil.rs"]
mod gil;
#[path = "../src/glb_emit.rs"]
mod glb_emit;
#[path = "../src/marshal.rs"]
mod marshal;
#[path = "../src/python.rs"]
mod python;

// The real lib.rs's root re-exports that bd_bridge's `crate::` paths expect.
pub use exceptions::{Refused, TruckError, Unresolved};

/// The production surface: every entry the shipped pyd or the census/stitcher
/// tooling can reach. If a symbol is reachable from production, it must be
/// reachable from one of these references; rustc's reachability does the rest.
#[test]
fn production_roots_are_live() {
    // The pyo3 surface (the pyd's registered entries).
    let _ = bd_bridge::bd_facts;
    let _ = bd_bridge::bd_stl;
    let _ = bd_bridge::bd_glb;
    let _ = bd_bridge::py_set_flux_arm_enabled;
    let _ = bd_bridge::py_flux_arm_census;
    // The standalone diagnostic surface (the certified funnel, on request).
    let _ = bd_bridge::certify_sandwich_probe;
    let _ = bd_bridge::certify_rational_flux_probe;
}
