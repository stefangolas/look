//! Shared data-row types for `bd_bridge` (legacy certified-funnel bindings
//! retired in Wave Q1; live geometry runs through `crate::realize`).

use serde::{Deserialize, Serialize};

use crate::bd_bridge::{ProfileEdge, Triangle};
use crate::marshal::Marshaled;

/// A malformed input row (a caller defect, distinct from a kernel refusal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MalformedRow;

/// Failure modes for legacy binding helpers.
#[derive(Debug, Clone, PartialEq)]
pub enum BindingError {
    Refusal(Box<Marshaled>),
    Malformed(MalformedRow),
}

/// One tensor-Bernstein surface patch row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VolumeRow {
    /// Homogeneous numerator control-point grid `[v][u]` (`w * p`).
    pub numerator: Vec<Vec<[f64; 3]>>,
    /// Rational weight grid `[v][u]`.
    pub weights: Vec<Vec<f64>>,
    /// Patch orientation sign (`+1.0` outward, `-1.0` reversed).
    pub orientation: f64,
}

/// One edge selector on a fillet row.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeSelectorRow {
    /// First endpoint identifying the target edge in local coordinates.
    pub a: [f64; 3],
    /// Second endpoint identifying the target edge in local coordinates.
    pub b: [f64; 3],
}

/// Base solid shape of a legacy fillet row.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FilletBaseRow {
    Box {
        length: f64,
        width: f64,
        height: f64,
    },
}

/// Legacy fillet request row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilletRow {
    pub base: FilletBaseRow,
    pub radius: f64,
    pub edges: Vec<EdgeSelectorRow>,
}

/// Legacy fillet outcome.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FilletOutcome {
    pub radius: f64,
    pub edges: usize,
    pub max_profile_width: f64,
}

/// Legacy fillet refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilletRefusal {
    InvalidInput,
    UnresolvableEdge,
    Blend(&'static str),
}

/// Legacy trimmed-extrude facts.
#[derive(Debug, Clone, PartialEq)]
pub struct TrimExtrudeFacts {
    pub volume: f64,
    pub bbox: [[f64; 3]; 2],
    pub mesh: Vec<Triangle>,
}

/// Legacy certified fillet facts (retired — live fillets run through Step 3 `BlendRewrite`).
pub fn fillet_facts(_row: &FilletRow) -> Result<FilletOutcome, FilletRefusal> {
    Err(FilletRefusal::Blend("legacy_certified_fillet_retired"))
}

/// Legacy certified trimmed-extrude (retired — live extrudes run through `realize::leaf::prism`).
pub fn trim_extrude_solid(
    _profile: &[ProfileEdge],
    _amount: f64,
    _both: bool,
    _trim_curve: &[[f64; 3]],
    _trim_net: &[Vec<f64>],
    _tolerance: f64,
) -> Result<TrimExtrudeFacts, BindingError> {
    Err(BindingError::Malformed(MalformedRow))
}
