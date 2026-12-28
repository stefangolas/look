//! Crate for operation shapes. Provides boolean operations to Solid, and shape healing for importing shapes from other CAD systems.
//!
//! # Current Status
//!
//! ## Boolean Operation
//!
//! The n-ary boolean over authored leaf solids lives in [`boolean`]: contact
//! tracing (R2), face splitting (R3), classification (R4/R5), and assembly
//! into a persistent result table (R6).
//!
//! ## Fillet
//!
//! Fillets can be applied to a single edge whose end vertices are each adjacent to exactly three faces.
//! Continuous edges are currently unsupported.

#![cfg_attr(not(debug_assertions), deny(warnings))]
#![deny(clippy::all, rust_2018_idioms)]
#![warn(
    missing_docs,
    missing_debug_implementations,
    trivial_casts,
    trivial_numeric_casts,
    unsafe_code,
    unstable_features,
    unused_import_braces,
    unused_qualifications
)]
mod healing;
pub use healing::{RobustSplitClosedEdgesAndFaces, SplitClosedEdgesAndFaces};
#[cfg(test)]
mod transversal;

/// BG-SOL-RW1-MATERIAL: the §13.1 material-state fragment-selection
/// primitive.
pub mod boolean;

#[path = "boolean/face_arrangement.rs"]
pub mod face_arrangement;

/// BIE-007-GATES: the χ valuation + mod-2 homology validity gate over the
/// output complex (diagnose → χ/homology → verdict).
pub mod gates;
