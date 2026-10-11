//! BO-020 — the boolean-buildout contract shim: the frozen seam types.
//!
//! This module is a **declared island producer**: it freezes the shared
//! vocabulary BO-030/040/050/060 build against, so those stages never build
//! against each other's in-flight code. It has no production caller yet by
//! design; the connecting links are `L-stitch` (BO-030 consumes
//! [`StitchedSolid`]), `L-split-wire` (BO-050 consumes the adjacency
//! semantics), `L-decision-trace` (BO-060 D1 implements the producer),
//! `L-emit-result` (BO-060 D2 consumes [`ResultGeometry`]) and `L-probe-result`
//! (BO-060 D3 implements `result_facts`).
//!
//! Every constructor here is REFUSING: a seam value only exists once the
//! envelope it claims has been checked. None of them computes geometry; they
//! are the typed door the later packets pass through.
//!
//! The canonical `Point3` lives in `truck_base::cgmath64` (the `canonical`
//! module imports it privately, so the packet's `truck_geometry::canonical::
//! Point3` spelling does not resolve; `truck_base::cgmath64::Point3` is the
//! actual path — see RESULT notes).
//!
//! House rules H-1..H-8 apply.

#![deny(clippy::unwrap_used)]

use truck_base::cgmath64::Point3;
use truck_base::evidence::{EnvelopeCase, Refusal};
use truck_geometry::canonical::{Curve, Surface};
use truck_topology::Solid;
use truck_topology::shell::ShellCondition;

/// The canonical solid carrier this shim's seam types speak: the same type the
/// shapeops splitter/classifier operate on.
pub type CanonicalSolid = Solid<Point3, Curve, Surface>;

/// The identity of one consumed boundary edge.
///
/// An isomorphic tuple mirror of `crate::bd_bridge::BoundaryEdgeId`
/// (`(loft, axis, station, section_span)`). `bd_bridge` is owned by BO-010 this
/// wave, so this is an independent tuple of the same shape rather than a
/// re-export; the two must stay shape-compatible.
pub type BoundaryEdgeId = (usize, u8, usize, usize);

/// The provenance a stitch step attaches to the solid it produced.
#[derive(Clone, Debug, Default)]
pub struct StitchProvenance {
    /// The boundary edges the stitch consumed, in consumption order.
    pub consumed_edges: Vec<BoundaryEdgeId>,
    /// The per-decision orientation choices `(edge_index, flip)`.
    pub orientation_decisions: Vec<(usize, bool)>,
}

/// A stitched solid: a closed canonical solid plus the provenance of how its
/// seam was consumed.
#[derive(Clone, Debug)]
pub struct StitchedSolid {
    /// The stitched closed solid.
    pub solid: CanonicalSolid,
    /// The stitch provenance.
    pub provenance: StitchProvenance,
}

impl StitchedSolid {
    /// The refusing seam constructor.
    ///
    /// Mirrors `Solid::try_new`'s own gate: every boundary shell must certify
    /// [`ShellCondition::Closed`]. An open shell refuses typed
    /// `UnsupportedEnvelope(NonCanonicalCarrier)` (the frozen `Refusal`
    /// vocabulary carries no detail slot; the failing shell's index is the
    /// diagnostic the call site records — see RESULT notes).
    pub fn try_new(solid: CanonicalSolid, provenance: StitchProvenance) -> Result<Self, Refusal> {
        for shell in solid.boundaries() {
            if shell.shell_condition() != ShellCondition::Closed {
                return Err(Refusal::UnsupportedEnvelope(
                    EnvelopeCase::NonCanonicalCarrier,
                ));
            }
        }
        Ok(Self { solid, provenance })
    }
}

/// The emitted result geometry of a boolean: its solid plus the triangle soup
/// the renderer/mesh consumers take.
#[derive(Clone, Debug)]
pub struct ResultGeometry {
    /// The assembled solid.
    pub solid: CanonicalSolid,
    /// The triangle soup, each triangle as nine `f64`s `[ax, ay, az, bx, by,
    /// bz, cx, cy, cz]`.
    pub triangles: Vec<[f64; 9]>,
}

impl ResultGeometry {
    /// The refusing seam constructor: empty triangles or empty boundaries
    /// refuse `Refusal::Empty`.
    pub fn try_new(solid: CanonicalSolid, triangles: Vec<[f64; 9]>) -> Result<Self, Refusal> {
        if solid.boundaries().is_empty() {
            return Err(Refusal::Empty);
        }
        if triangles.is_empty() {
            return Err(Refusal::Empty);
        }
        Ok(Self { solid, triangles })
    }
}

/// The plain facts about an emitted result. No constructor gate: this is data
/// the probe layer fills, with `volume_p4` deliberately optional (volume is
/// never a gate).
#[derive(Clone, Debug, PartialEq)]
pub struct ResultFacts {
    /// The number of faces in the result.
    pub faces: usize,
    /// Whether the result certifies valid.
    pub valid: bool,
    /// The P4 volume, when computed (reported, never gating).
    pub volume_p4: Option<f64>,
    /// The axis-aligned bounding box, `[min, max]`.
    pub bbox: [[f64; 3]; 2],
}
