//! CT-000-ATLAS-CONTRACT-SHIM — the frozen Contact Atlas contracts
//! (`docs/CONTACT_ATLAS_BUILD_SPEC.md`; theory `docs/CONTACT_ATLAS_SPEC.md`).
//!
//! This module is the program spine: every later Contact Atlas packet builds
//! against THESE types. It is additive and inert — it changes no solver
//! behavior, and the certified boolean funnel is untouched.
//!
//! The contracts frozen here:
//!
//! 1. the residual object model ([`Residual`], [`TraceSpanResidual`],
//!    [`FallbackCellResidual`]) with the Theorem 25 refinement soundness
//!    contract;
//! 2. the co-support oracle contract ([`CoSupportOracle`], [`CoSupportAnswer`]);
//! 3. the construction identity / cache key ([`ConstructionIdentity`],
//!    Theorem 8C);
//! 4. the outward-rounded interval helpers (pre-made judgement 3).
//!
//! No `dyn` dispatch appears in the bookkeeping paths: the residual kinds are
//! data-carrying enum variants, matched exhaustively. Determinism (spec §25)
//! outranks extensibility.

use serde::{Deserialize, Serialize};

use crate::atlas::refusal::AtlasRefusal;

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers (pre-made judgement 3).
//
// Every interval is `[lo, hi]` with `lo <= hi`. The constructors assert the
// ordering in debug builds; the arithmetic helpers round outward so the result
// encloses the exact value. No fast-math anywhere.
// ---------------------------------------------------------------------------

/// The next representable `f64` above `x` (`x` itself for `+inf` / NaN).
pub fn next_up(x: f64) -> f64 {
    x.next_up()
}

/// The next representable `f64` below `x` (`x` itself for `-inf` / NaN).
pub fn next_down(x: f64) -> f64 {
    x.next_down()
}

/// Builds the interval `[lo, hi]`. Asserts `lo <= hi` in debug builds.
pub fn interval(lo: f64, hi: f64) -> [f64; 2] {
    debug_assert!(lo <= hi, "interval endpoints out of order");
    [lo, hi]
}

/// The outward-rounded hull of two intervals.
pub fn interval_hull(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0].min(b[0]).next_down(), a[1].max(b[1]).next_up()]
}

/// The outward-rounded sum of two intervals.
pub fn interval_add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [(a[0] + b[0]).next_down(), (a[1] + b[1]).next_up()]
}

/// The outward-rounded scaling of an interval by `s` (sign-aware).
pub fn interval_scale(a: [f64; 2], s: f64) -> [f64; 2] {
    let (lo, hi) = if s >= 0.0 {
        (a[0] * s, a[1] * s)
    } else {
        (a[1] * s, a[0] * s)
    };
    [lo.next_down(), hi.next_up()]
}

/// The width `hi - lo` of an interval.
pub fn interval_width(a: [f64; 2]) -> f64 {
    a[1] - a[0]
}

// ---------------------------------------------------------------------------
// Contract 1 — the residual object model.
// ---------------------------------------------------------------------------

/// The deterministic refinement fan-out of one residual.
pub const REFINE_FANOUT: usize = 2;

/// A fallback cell: a closed axis-aligned box in the construction frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FallbackCell {
    /// The lower corner.
    pub lo: [f64; 3],
    /// The upper corner.
    pub hi: [f64; 3],
}

impl FallbackCell {
    /// Builds a cell, asserting `lo <= hi` per axis in debug builds.
    pub fn new(lo: [f64; 3], hi: [f64; 3]) -> Self {
        debug_assert!(
            lo.iter().zip(hi.iter()).all(|(low, high)| low <= high),
            "fallback cell corners out of order"
        );
        FallbackCell { lo, hi }
    }

    /// The index of the cell's longest axis (ties resolve to the lowest index).
    pub fn longest_axis(&self) -> usize {
        let mut axis = 0usize;
        let mut best = f64::NEG_INFINITY;
        for index in 0..3 {
            let width = self.hi[index] - self.lo[index];
            if width > best {
                best = width;
                axis = index;
            }
        }
        axis
    }
}

/// A trace-span residual: an interval of a trace's parameter domain.
///
/// `phi` is the residual's outward-rounded support interval; `refine` bisects
/// it into finitely many children whose supports cover the parent (Theorem 25
/// soundness: no contribution is lost).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceSpanResidual {
    /// The refined support interval `[lo, hi]`, `lo <= hi`.
    pub phi: [f64; 2],
    /// Deterministic identity of this residual.
    pub canonical_id: u64,
    /// The trace this span belongs to.
    pub trace: u64,
}

impl TraceSpanResidual {
    /// Builds a trace-span residual over `[lo, hi]`.
    pub fn new(lo: f64, hi: f64, canonical_id: u64, trace: u64) -> Self {
        TraceSpanResidual {
            phi: interval(lo, hi),
            canonical_id,
            trace,
        }
    }

    /// Bisects the span into its two children.
    pub fn refine(&self) -> Vec<Residual> {
        let Some((lower, upper)) = split_interval(self.phi) else {
            return Vec::new();
        };
        vec![
            Residual::TraceSpan(TraceSpanResidual {
                phi: lower,
                canonical_id: child_id(self.canonical_id, 0),
                trace: self.trace,
            }),
            Residual::TraceSpan(TraceSpanResidual {
                phi: upper,
                canonical_id: child_id(self.canonical_id, 1),
                trace: self.trace,
            }),
        ]
    }
}

/// A fallback-cell residual: an axis-aligned cell and the support interval of
/// its longest axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FallbackCellResidual {
    /// The refined support interval `[lo, hi]`, `lo <= hi`.
    pub phi: [f64; 2],
    /// Deterministic identity of this residual.
    pub canonical_id: u64,
    /// The cell being refined.
    pub cell: FallbackCell,
}

impl FallbackCellResidual {
    /// Builds a fallback-cell residual over `[lo, hi]` with the given cell.
    pub fn new(lo: f64, hi: f64, canonical_id: u64, cell: FallbackCell) -> Self {
        FallbackCellResidual {
            phi: interval(lo, hi),
            canonical_id,
            cell,
        }
    }

    /// Splits the cell along its longest axis into two children.
    pub fn refine(&self) -> Vec<Residual> {
        let axis = self.cell.longest_axis();
        let lo = self.cell.lo[axis];
        let hi = self.cell.hi[axis];
        let Some((lower, upper)) = split_interval([lo, hi]) else {
            return Vec::new();
        };
        let mid = lo + (hi - lo) * 0.5;
        let mut lower_cell = self.cell;
        lower_cell.hi[axis] = mid;
        let mut upper_cell = self.cell;
        upper_cell.lo[axis] = mid;
        vec![
            Residual::FallbackCell(FallbackCellResidual {
                phi: lower,
                canonical_id: child_id(self.canonical_id, 0),
                cell: lower_cell,
            }),
            Residual::FallbackCell(FallbackCellResidual {
                phi: upper,
                canonical_id: child_id(self.canonical_id, 1),
                cell: upper_cell,
            }),
        ]
    }
}

/// The residual object model: a data-carrying enum, never a trait object, so
/// the bookkeeping stays deterministic and serializable (pre-made judgement 2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Residual {
    /// A trace-span residual.
    TraceSpan(TraceSpanResidual),
    /// A fallback-cell residual.
    FallbackCell(FallbackCellResidual),
}

impl Residual {
    /// The residual's outward-rounded support interval.
    pub fn phi(&self) -> [f64; 2] {
        match self {
            Residual::TraceSpan(residual) => residual.phi,
            Residual::FallbackCell(residual) => residual.phi,
        }
    }

    /// The residual's deterministic identity.
    pub fn canonical_id(&self) -> u64 {
        match self {
            Residual::TraceSpan(residual) => residual.canonical_id,
            Residual::FallbackCell(residual) => residual.canonical_id,
        }
    }

    /// Refines this residual into finitely many children, each enclosing the
    /// same semantic contribution as its part of the parent (Theorem 25). A
    /// leaf (zero-width or non-finite support) refines into no children.
    pub fn refine(&self) -> Vec<Residual> {
        match self {
            Residual::TraceSpan(residual) => residual.refine(),
            Residual::FallbackCell(residual) => residual.refine(),
        }
    }
}

/// Splits an interval into two outward-overlapping children, or `None` for a
/// leaf. The midpoint is rounded outward on each side so the children cover
/// the parent with no gap.
fn split_interval(phi: [f64; 2]) -> Option<([f64; 2], [f64; 2])> {
    let lo = phi[0];
    let hi = phi[1];
    if !lo.is_finite() || !hi.is_finite() || !(lo < hi) {
        return None;
    }
    let mid = lo + (hi - lo) * 0.5;
    if !(lo < mid && mid < hi) {
        return None;
    }
    Some(([lo, mid.next_up()], [mid.next_down(), hi]))
}

/// The deterministic identity of the `index`-th child of `parent`.
fn child_id(parent: u64, index: u64) -> u64 {
    let mut z = parent.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = z.wrapping_add(index.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

// ---------------------------------------------------------------------------
// Contract 3 — the co-support oracle contract.
//
// Exactly one answer per candidate pair. The IMPLEMENTATION is Wave 3; only
// the contract type exists here. `UnknownPositiveAreaOverlap` maps to the
// refusal `CoincidentSupportUncertified`.
// ---------------------------------------------------------------------------

/// A candidate pair of atlas objects, addressed by canonical identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CandidatePair {
    /// The canonical id of the left object.
    pub left: u64,
    /// The canonical id of the right object.
    pub right: u64,
}

/// The shared decomposition of a coincident-support pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedDecomposition {
    /// The canonical ids of the shared support cells.
    pub cells: Vec<u64>,
}

/// The orientation of one shared support cell relative to its mate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    /// The two sides face the same way.
    Same,
    /// The two sides face opposite ways.
    Opposite,
}

/// The single answer a co-support oracle returns for a candidate pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CoSupportAnswer {
    /// The pair has no positive-area coincident support.
    NoPositiveAreaOverlap,
    /// The pair has certified shared support: the shared decomposition and the
    /// per-cell orientations.
    Resolved {
        /// The shared decomposition.
        decomposition: SharedDecomposition,
        /// The orientation of each shared cell.
        orientations: Vec<Orientation>,
    },
    /// The oracle could not certify either way (maps to
    /// [`AtlasRefusal::CoincidentSupportUncertified`]).
    UnknownPositiveAreaOverlap,
}

impl CoSupportAnswer {
    /// The typed refusal this answer maps to, if any.
    pub fn refusal(&self) -> Option<AtlasRefusal> {
        match self {
            CoSupportAnswer::UnknownPositiveAreaOverlap => {
                Some(AtlasRefusal::CoincidentSupportUncertified)
            }
            CoSupportAnswer::NoPositiveAreaOverlap | CoSupportAnswer::Resolved { .. } => None,
        }
    }
}

/// The co-support oracle contract: exactly one [`CoSupportAnswer`] per
/// candidate pair. Wave 3 supplies the implementation.
pub trait CoSupportOracle {
    /// Answers the co-support question for one candidate pair.
    fn answer(&self, pair: CandidatePair) -> CoSupportAnswer;
}

// ---------------------------------------------------------------------------
// Contract 4 — ConstructionIdentity (Theorem 8C).
//
// The canonical serialization of a PRE-PLACEMENT construction subtree plus its
// certificate-precision tag, content-hash addressed. Rigid placements are held
// outside the identity, so they MUST NOT change it.
// ---------------------------------------------------------------------------

/// The certificate-precision tag: the precision at which the subtree's
/// certificates were computed. Part of the cache key (Theorem 8C).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PrecisionTag(pub u32);

/// A pre-placement construction subtree: an operation, its integer parameters,
/// and its children. It carries no world placement by construction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstructionSubtree {
    /// The operation tag.
    pub op: String,
    /// The operation's canonical integer parameters.
    pub params: Vec<i64>,
    /// The child subtrees, in construction order.
    pub children: Vec<ConstructionSubtree>,
}

impl ConstructionSubtree {
    /// A leaf subtree.
    pub fn leaf(op: impl Into<String>, params: Vec<i64>) -> Self {
        ConstructionSubtree {
            op: op.into(),
            params,
            children: Vec::new(),
        }
    }

    /// An internal subtree.
    pub fn group(op: impl Into<String>, children: Vec<ConstructionSubtree>) -> Self {
        ConstructionSubtree {
            op: op.into(),
            params: Vec::new(),
            children,
        }
    }

    /// The canonical, placement-free serialization of this subtree.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.encode(&mut out);
        out
    }

    fn encode(&self, out: &mut Vec<u8>) {
        let op = self.op.as_bytes();
        out.extend_from_slice(&(op.len() as u64).to_le_bytes());
        out.extend_from_slice(op);
        out.extend_from_slice(&(self.params.len() as u64).to_le_bytes());
        for param in &self.params {
            out.extend_from_slice(&param.to_le_bytes());
        }
        out.extend_from_slice(&(self.children.len() as u64).to_le_bytes());
        for child in &self.children {
            child.encode(out);
        }
    }
}

/// The content-hash-addressed identity of a pre-placement construction
/// subtree plus its certificate-precision tag: the CT-203 cache key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstructionIdentity {
    /// The canonical, placement-free subtree serialization.
    pub canonical: Vec<u8>,
    /// The certificate-precision tag.
    pub precision: PrecisionTag,
    /// The content hash of `canonical` mixed with `precision`.
    pub content_hash: u64,
}

impl ConstructionIdentity {
    /// Computes the identity of a pre-placement subtree at a precision.
    pub fn of(subtree: &ConstructionSubtree, precision: PrecisionTag) -> Self {
        let canonical = subtree.canonical_bytes();
        let mut keyed = canonical.clone();
        keyed.extend_from_slice(&precision.0.to_le_bytes());
        ConstructionIdentity {
            canonical,
            precision,
            content_hash: fnv1a64(&keyed),
        }
    }

    /// The cache key of this identity.
    pub fn cache_key(&self) -> u64 {
        self.content_hash
    }
}

/// A rigid placement (translation plus unit quaternion). Held outside
/// [`ConstructionIdentity`]; applying one MUST NOT change the identity.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RigidPlacement {
    /// The translation component.
    pub translation: [f64; 3],
    /// The rotation quaternion `[x, y, z, w]`.
    pub rotation: [f64; 4],
}

impl RigidPlacement {
    /// The identity placement.
    pub fn identity() -> Self {
        RigidPlacement {
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
        }
    }
}

/// A construction identity together with the rigid placement applied to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlacedConstruction {
    /// The placement-free identity (Theorem 8C: unchanged by placement).
    pub identity: ConstructionIdentity,
    /// The rigid placement.
    pub placement: RigidPlacement,
}

impl PlacedConstruction {
    /// Pairs an identity with a rigid placement, leaving the identity intact.
    pub fn new(identity: ConstructionIdentity, placement: RigidPlacement) -> Self {
        PlacedConstruction {
            identity,
            placement,
        }
    }
}

/// FNV-1a 64-bit content hash. Deterministic and dependency-free; the identity
/// contract names the hash, not its algorithm.
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}
