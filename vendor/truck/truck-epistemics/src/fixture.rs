//! The synthetic fixture kit schema (`bc_fixture.v1`).
//!
//! Fixtures are plain `serde_json` documents loaded by `cargo test`. They pin
//! the C1/C3 contract *types* (never a pipeline): each fixture asserts that it
//! parses, that its [`Policy`] validates, and that its expected ledger skeleton
//! round-trips exactly. Ground-truth floats are written at 17 significant
//! digits.

#![deny(clippy::unwrap_used)]

use crate::{LocatedRefusal, Policy, PropertyLedger, SeamPair};
use serde::{Deserialize, Serialize};

/// The fixture schema tag every fixture must carry.
pub const SCHEMA_V1: &str = "bc_fixture.v1";

/// One synthetic boolean fixture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BcFixture {
    /// The schema tag; must equal [`SCHEMA_V1`].
    pub schema: String,
    /// The fixture's name (its file stem).
    pub name: String,
    /// The policy the fixture is evaluated under.
    pub policy: Policy,
    /// The synthetic geometry/contact scenario.
    pub scenario: Scenario,
    /// The expected typed outcome.
    pub expected: Expected,
}

/// The synthetic scenario of a fixture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Scenario {
    /// Two cubic Bezier patches intersecting transversally.
    CrossingPair {
        /// The two patches.
        patches: Vec<BezierPatch>,
    },
    /// Two patches with a tangential contact within `tau_in`.
    TangentialPairWithinBudget {
        /// The two patches.
        patches: Vec<BezierPatch>,
        /// The contact gap `eta`.
        gap: f64,
    },
    /// Two patches with a tangential contact above `tau_in`.
    TangentialPairAboveBudget {
        /// The two patches.
        patches: Vec<BezierPatch>,
        /// The contact gap `eta`.
        gap: f64,
    },
    /// Two patches sharing a coincident support region (FS s13.1).
    CoincidentPair {
        /// The two patches.
        patches: Vec<BezierPatch>,
        /// The shared support's material state.
        shared_support: CoincidentSupport,
    },
    /// One closed-section surface whose trim loop traverses its seam edge.
    ClosedSectionSeam {
        /// How many times the loop traverses the seam edge (2 is admissible).
        traversals: u32,
        /// The named seam coedge pair.
        seam_pair: SeamPair,
    },
}

/// A bicubic Bezier patch as a flattened row-major control net.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BezierPatch {
    /// The `u` degree.
    pub degree_u: u32,
    /// The `v` degree.
    pub degree_v: u32,
    /// The control net, row-major, `(degree_u + 1) * (degree_v + 1)` points.
    pub control: Vec<[f64; 3]>,
}

/// The material state `(m_A^-, m_A^+, m_B^-, m_B^+)` of a coincident support
/// (FS s13.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoincidentSupport {
    /// The four material bits.
    pub material_state: [u8; 4],
}

/// The expected typed outcome of a fixture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Expected {
    /// The expected outcome arm.
    pub outcome: ExpectedOutcome,
    /// The expected P2 decision class, when one is named (e.g. `coincident`).
    pub decision_class: Option<String>,
    /// The expected refusal, when the outcome is refused.
    pub refusal: Option<LocatedRefusal>,
    /// The expected ledger skeleton.
    pub ledger: PropertyLedger,
}

/// The expected outcome arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpectedOutcome {
    /// The result is delivered once the pipeline exists.
    Delivered,
    /// The operation refuses.
    Refused,
    /// The coincident decision class is recorded.
    CoincidentRecorded,
}
