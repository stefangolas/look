//! Certified evaluation substrate for the B-rep generation kernel.
//!
//! This crate is the reference implementation specified by
//! `docs/GENERATION_KERNEL_BUILD_SPEC.md` P-6: it establishes the pattern that
//! every later kernel item copies. It implements
//!
//! - **BG-EVD-001** — the evidence algebra, which now lives in
//!   `truck_base::evidence` and is re-exported here (`outcome`): `Outcome<T>`,
//!   `Certified<T>`, `Refusal`, `Certificate` and the §4 accumulation rules.
//!   The algebra moved to `truck-base` (BG-S0-001) so that `truck-geotrait`'s
//!   `IncludeCurve` can return `Outcome<bool>` without a geotrait→evidence
//!   dependency cycle;
//! - **BG-ENC-001** — the enclosure interface (`enclosure`): `Interval`,
//!   `Box3`, `DirCone` and the `EnclosureCurve`/`EnclosureSurface` traits;
//! - **BG-ENC-002 for `Plane`** (`plane`) — the reference carrier impl;
//! - **BG-ENC-004** (`decorators`) — the compositional carriers, one submodule
//!   per decorator;
//! - **BG-ENC-003** (`bspline`, `nurbs`) — the spline carriers, by the
//!   convex-hull property;
//! - **BG-ANA-001** (`analytic`) — the exactly solvable surface pairs, one
//!   submodule per family, speaking the shared `AnalyticIntersection`;
//! - the shared sampling harness (`harness`) so BG-ENC-001's soundness test is
//!   written once rather than once per carrier.
//!
//! House rules H-1..H-7 (spec §0) apply throughout.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing
)]
// Clippy 1.97 cross-platform baseline hygiene (orchestrator, 2026-09-14;
// recorded in loop/STATE.md traps): the hosted-runner toolchain churn and
// the unix-branch surface (which cannot lint on a Windows host) manufactured
// these on clippy-green landings. Semantics-preserving; per-site fixes land
// with the packets that touch those sites.
#![allow(
    clippy::neg_cmp_op_on_partial_ord,
    clippy::clone_on_copy,
    clippy::too_many_arguments,
    clippy::large_enum_variant,
    clippy::redundant_field_names,
    clippy::assign_op_pattern,
    clippy::for_kv_map,
    clippy::manual_contains,
    clippy::manual_range_contains,
    clippy::needless_range_loop,
    clippy::new_without_default,
    clippy::ptr_arg,
    clippy::should_implement_trait,
    clippy::single_match,
    clippy::type_complexity,
    clippy::unnecessary_map_or,
    clippy::unnecessary_filter_map,
    clippy::field_reassign_with_default,
    clippy::manual_clamp,
    clippy::map_flatten,
    clippy::result_large_err,
    clippy::needless_borrow,
    clippy::needless_borrows_for_generic_args,
    clippy::unnecessary_lazy_evaluations
)]
/// BG-ENC-005: certified sin/cos for interval arguments, which
/// `inari` itself only provides behind its `gmp` feature.
pub mod elementary;
/// BG-ENC-001: the enclosure interface.
pub mod enclosure;
/// BG-FID-001: the stratified feature-size substrate (the formal system's
/// root). Scaffolded empty; the packet fills it.
pub mod fid;
/// Shared sampling-soundness harness (BG-TEST of BG-ENC-001).
pub mod harness;
/// BG-EVD-001: the outcome/evidence algebra, re-exported from `truck-base`.
pub use truck_base::evidence as outcome;
/// BG-ANA-001: exactly solvable surface pairs. Scaffolded empty; the shared
/// result type lands with the design commit.
pub mod analytic;
/// BG-ENC-003-BSPLINE: the spline carrier impl. Scaffolded empty; the packet
/// fills it.
pub mod bspline;
/// BG-ENC-002-CIRCLE: the carrier impl. Scaffolded empty; the packet fills it.
pub mod circle;
/// CC-004-CLEAR: the P5 ball-clearance predicate over the `ImplicitField`
/// carriers and the box-level distance substrate.
pub mod clear;
/// BG-ENC-002-CONE: the carrier impl. Scaffolded empty; the packet fills it.
pub mod cone;
/// BG-SOL-S3-CONTACT: the Contact Layer skeleton. Scaffolded empty; the
/// packet fills it.
pub mod contact;
/// BG-ENC-002-CYLINDER: the carrier impl. Scaffolded empty; the packet fills it.
pub mod cylinder;
/// BG-ENC-004: enclosure impls for the decorators. Scaffolded empty.
pub mod decorators;
/// BG-CE-002: the whole-span leader-vs-carrier deviation certificate.
pub mod deviation;
/// BG-ENC-002-LINE: the carrier impl. Scaffolded empty; the packet fills it.
pub mod line;
/// BG-NUM-002/003: the certified numerical substrate. Scaffolded empty.
pub mod num;
/// BG-ENC-003-NURBS: the spline carrier impl. Scaffolded empty; the packet
/// fills it. Blocked on BG-ENC-003-BSPLINE.
pub mod nurbs;
/// BG-ENC-002 reference: `EnclosureSurface for Plane`.
pub mod plane;
/// BG-ENC-002-SPHERE: the carrier impl. Scaffolded empty; the packet fills it.
pub mod sphere;
/// BG-ENC-002-TORUS: the carrier impl. Scaffolded empty; the packet fills it.
pub mod torus;

pub use contact::spline_pair::{
    dispatch_spline_spline_ssi, set_spline_spline_ssi_entry, spline_spline_ssi_entry,
    take_spline_spline_ssi_entry, SplineCertifiedBox, SplinePairComponent, SplinePairNode,
    SplinePairOutcome, SplinePairTerminal, SplineSplineSetError, SplineSplineSsiEntry,
};
pub use deviation::{certify_deviation, ParamMap};
pub use enclosure::{Box3, DirCone, EnclosureCurve, EnclosureSurface, Interval};
pub use truck_base::evidence::{Budget, Certificate, Certified, Outcome, Refusal};
pub use truck_geometry::spline_carrier::{Periodicity, SplineFaceCarrier, SplineFaceCarrierDefect};
