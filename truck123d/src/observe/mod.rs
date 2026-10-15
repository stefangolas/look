#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R7/R8 observation (`realize.yaml`): the measured `Facts` of a realized
//! solid, its tessellated `Mesh`, and the distinct tree-level estimate `Bound`.
//!
//! RZ-12 pre-declares the module so Wave 2 (RZ-25) writes only its own files.

pub mod bound;
pub mod facts;
pub mod mesh;
