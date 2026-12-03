//! BC-SHIM-1 — the boolean-construction epistemics contract shim.
//!
//! This crate freezes, before any consumer types against them:
//!
//! - **C1** the evidence-layer types ([`Policy`], [`PropertyLedger`],
//!   [`Outcome`], [`Delivered`], [`LocatedRefusal`], [`RefusalKind`]),
//!   per `docs/BOOLEAN_CONSTRUCTION_BUILD_SPEC.md` s5 and s2A;
//! - **C2** the entry point signature ([`BooleanWithPolicy`]);
//! - **C3** the [`TrimmedFace`] representation (the wave-2 shared type);
//! - a synthetic fixture kit under `fixtures/` (`bc_fixture.v1`); and
//! - **BC-SHIM-1C** the S3/S4/S5/S6 and T3.1 infrastructure: [`RootKey`],
//!   [`CarrierRef`], [`DecisionKey`], [`EvidenceLedger`], [`CoverageFrontier`]
//!   and [`ParamTrace`] (see the [`identity`], [`coverage`] and
//!   [`param_trace`] modules).
//!
//! It ships **no solver bodies**, only frozen types, refusing constructors and
//! fixtures with machine-checked ground truths. `truck_base::evidence` is
//! FROZEN (house rule): all new boolean vocabulary lives here.
//!
//! Dependency floor: this crate is the bottom of the graph. It depends only on
//! `serde`/`serde_json` and must never name a geometry type; geometry enters
//! later packets behind the [`TrimmedFace`] generics.

#![deny(clippy::unwrap_used)]
// The frozen C1/C2 shapes carry owned diagnostics (a cause/resolution String and
// the refusal vocabulary) and a ledger. Boxing the error or the `Delivered`
// payload would change the contract frozen in build spec s5, so the size lints
// are allowed rather than fixed.
#![allow(clippy::large_enum_variant, clippy::result_large_err)]

use serde::{Deserialize, Serialize};

pub mod coverage;
pub mod fixture;
pub mod identity;
pub mod param_trace;
pub mod realize;

pub use coverage::{
    CertificateRef, CoverageError, CoverageFrontier, CoveringPartition, ModelRef, Region,
    RegionState,
};
pub use fixture::{
    BcFixture, BezierPatch, CoincidentSupport, Expected, ExpectedOutcome, SCHEMA_V1, Scenario,
};
pub use identity::{
    CarrierRef, CarrierRefInvalid, DecisionEvidence, DecisionKey, DecisionKind, EvidenceLedger,
    ParamWindow, RootKey, WINDOW_PROVENANCE_PREFIX,
};
pub use param_trace::{
    ClosureEvidence, CoverageReference, EventId, InlineSpan, JointNode, LiftedChartTransition,
    NodeEnclosure, PairKey, ParamTrace, SpanOrSpanReference, UnresolvedObligation,
};

// ---------------------------------------------------------------------------
// Part A — the C1 types (build spec s5; every field name below is BINDING)
// ---------------------------------------------------------------------------

/// The grade of one P2 (decided-interaction-topology) decision.
///
/// `Certified` carries its margin implicitly in the ledger entry; `Snapped`
/// carries the charged eta (must be `> 0.0` and finite — see
/// [`P2Grade::snapped`]); `FloatDecided` carries nothing, because its honesty
/// *is* the record (build spec s2A.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum P2Grade {
    /// Decided with a certified margin `m > 0` (exclusion, Krawczyk, interval
    /// sign). The margin itself rides in the ledger entry.
    Certified,
    /// Certified within `eta <= tau_in` of an exact degeneracy and decided
    /// symbolically there (TAN-SNAP-001, FS s9.2.3); `eta` is charged to
    /// `tau_in`.
    Snapped {
        /// The charged snap gap. Strictly positive and finite.
        eta: f64,
    },
    /// Decided in floating point, uncertified. Recorded in the ledger as such.
    FloatDecided,
}

impl P2Grade {
    /// The refusing constructor for a `Snapped` grade: `eta` must be finite and
    /// strictly positive (`eta <= 0.0` or non-finite refuses). A snap charges a
    /// strictly positive gap to `tau_in`; a zero or negative charge is a bug.
    pub fn snapped(eta: f64) -> Result<Self, P2GradeInvalid> {
        if eta.is_finite() && eta > 0.0 {
            Ok(P2Grade::Snapped { eta })
        } else {
            Err(P2GradeInvalid { eta })
        }
    }
}

/// A `Snapped` grade was built with a non-positive or non-finite `eta`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct P2GradeInvalid {
    /// The rejected eta.
    pub eta: f64,
}

/// Whether a property is required (gates the outcome) or merely reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Requirement {
    /// The property gates the outcome; failure refuses.
    Required,
    /// The property is reported but never gates.
    Reported,
}

/// The per-property requirement set of a [`Policy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerProperty {
    /// P1 — valid solid (FS s1.1 invariants).
    pub p1: Requirement,
    /// P2 — decided interaction topology.
    pub p2: Requirement,
    /// P3 — backward fidelity.
    pub p3: Requirement,
    /// P4 — measurements (reported, never gating).
    pub p4: Requirement,
    /// P5 — tessellation within render tolerance.
    pub p5: Requirement,
}

/// The required P2 grade (D7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum P2GradeRequirement {
    /// Every P2 decision must be `Certified`.
    CertifiedMinimum,
    /// `Snapped` (and, provisionally per D7, `FloatDecided`) decisions may ship.
    SnappedAllowed,
}

/// The three budgets and the property policy that govern one boolean operation
/// (build spec s2A.3, D4; D5; D7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Policy {
    /// `tau_in`: the backward input-perturbation budget every decision, snap
    /// and repair charges (s2A.3).
    pub tau_in: f64,
    /// `tau_rep`: the representation budget (s2A.3).
    pub tau_rep: f64,
    /// `tau_col`: the clustering/collapse budget (s2A.3).
    pub tau_col: f64,
    /// Which of P1..P5 are required versus reported (D5).
    pub required: PerProperty,
    /// The required P2 grade (D7).
    pub required_p2_grade: P2GradeRequirement,
}

impl Policy {
    /// The refusing constructor: every budget must be strictly positive and
    /// finite, otherwise `PolicyBudgetInvalid` refuses.
    pub fn new(
        tau_in: f64,
        tau_rep: f64,
        tau_col: f64,
        required: PerProperty,
        required_p2_grade: P2GradeRequirement,
    ) -> Result<Self, PolicyBudgetInvalid> {
        validate_budget("tau_in", tau_in)?;
        validate_budget("tau_rep", tau_rep)?;
        validate_budget("tau_col", tau_col)?;
        Ok(Self {
            tau_in,
            tau_rep,
            tau_col,
            required,
            required_p2_grade,
        })
    }

    /// Re-validates an already-constructed policy (e.g. one read from a
    /// fixture, which deserialization does not guard).
    pub fn validate(&self) -> Result<(), PolicyBudgetInvalid> {
        validate_budget("tau_in", self.tau_in)?;
        validate_budget("tau_rep", self.tau_rep)?;
        validate_budget("tau_col", self.tau_col)?;
        Ok(())
    }

    #[doc = "D4/D5/D7 as taken 2026-10-09; D7 is PROVISIONAL (FloatDecided permitted, owner revisits at I2) - see build spec s3"]
    pub fn default_construction() -> Self {
        SCOPED_POLICY.with(|cell| {
            cell.borrow().clone().unwrap_or(Self {
                tau_in: 0.1,
                tau_rep: 0.1,
                tau_col: 0.1,
                required: PerProperty {
                    p1: Requirement::Required,
                    p2: Requirement::Required,
                    p3: Requirement::Required,
                    p4: Requirement::Reported,
                    p5: Requirement::Required,
                },
                required_p2_grade: P2GradeRequirement::SnappedAllowed,
            })
        })
    }

    /// Returns a construction policy whose input, representation, and collapse
    /// budgets are capped at `budget` (must be finite and positive).
    pub fn with_budget(budget: f64) -> Result<Self, PolicyBudgetInvalid> {
        validate_budget("tau_in", budget)?;
        let base = Self::default_construction();
        Ok(Self {
            tau_in: base.tau_in.min(budget),
            tau_rep: base.tau_rep.min(budget),
            tau_col: base.tau_col.min(budget),
            ..base
        })
    }
}

thread_local! {
    static SCOPED_POLICY: std::cell::RefCell<Option<Policy>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` with `policy` installed as the thread-local construction policy
/// returned by [`Policy::default_construction`], restoring the previous policy
/// on return (or panic).
pub fn with_construction_policy<R>(policy: Policy, f: impl FnOnce() -> R) -> R {
    struct Guard(Option<Policy>);
    impl Drop for Guard {
        fn drop(&mut self) {
            SCOPED_POLICY.with(|cell| {
                *cell.borrow_mut() = self.0.take();
            });
        }
    }
    let prev = SCOPED_POLICY.with(|cell| cell.borrow_mut().replace(policy));
    let _guard = Guard(prev);
    f()
}

fn validate_budget(field: &'static str, value: f64) -> Result<(), PolicyBudgetInvalid> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(PolicyBudgetInvalid { field, value })
    }
}

/// A policy budget was `<= 0.0` or non-finite at construction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PolicyBudgetInvalid {
    /// Which budget (`"tau_in"` | `"tau_rep"` | `"tau_col"`).
    pub field: &'static str,
    /// The rejected value.
    pub value: f64,
}

/// The five properties P1..P5, the catalogue of build spec s2A.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyId {
    /// P1 — valid solid.
    P1,
    /// P2 — decided interaction topology.
    P2,
    /// P3 — backward fidelity.
    P3,
    /// P4 — measurements (reported, never gating).
    P4,
    /// P5 — tessellation.
    P5,
}

impl PropertyId {
    /// P1..P5 in catalogue order; the key order of
    /// [`PropertyLedger::properties`].
    pub const ALL: [PropertyId; 5] = [
        PropertyId::P1,
        PropertyId::P2,
        PropertyId::P3,
        PropertyId::P4,
        PropertyId::P5,
    ];

    /// The zero-based index of this property in [`PropertyId::ALL`].
    pub const fn index(self) -> usize {
        match self {
            PropertyId::P1 => 0,
            PropertyId::P2 => 1,
            PropertyId::P3 => 2,
            PropertyId::P4 => 3,
            PropertyId::P5 => 4,
        }
    }
}

/// Which operand a location names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperandSide {
    /// Operand `A`.
    A,
    /// Operand `B`.
    B,
    /// The assembled output.
    Output,
}

/// A parameter box `(u,v)` or a world-space box, carrying raw `f64` extents.
///
/// The crate cannot name geometry types (dependency floor), so locations carry
/// the numeric extents directly. This is the owned judgement recorded in the
/// RESULT: typed `f64` extents over tagged strings. Every field is machine
/// usable by BC-050/BC-060 without parse/format, and round-trips exactly.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LocationBox {
    /// A `(u,v)` parameter box on a carrier.
    Param {
        /// The `u` interval `[min, max]`.
        u: (f64, f64),
        /// The `v` interval `[min, max]`.
        v: (f64, f64),
    },
    /// An axis-aligned world box.
    World {
        /// The closed lower corner.
        min: (f64, f64, f64),
        /// The closed upper corner.
        max: (f64, f64, f64),
    },
}

/// Where a P2 decision was made: operand side, face/patch ids and a box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DecisionLocation {
    /// Which operand the decision concerns.
    pub side: OperandSide,
    /// The face id on that operand.
    pub face: u32,
    /// The patch id on that face.
    pub patch: u32,
    /// The decision box.
    pub at: LocationBox,
}

/// Where a refusal was located: operand, face ids, patch pair and box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RefusalLocation {
    /// Which operand the refusal concerns.
    pub side: OperandSide,
    /// The face id, when the refusal localizes to one.
    pub face: Option<u32>,
    /// The offending patch pair `(A, B)`, when the refusal localizes to one.
    pub patch_pair: Option<(u32, u32)>,
    /// The refusal box.
    pub at: LocationBox,
}

/// One P2 decision, as recorded in [`PropertyLedger::decisions`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionRecord {
    /// Where the decision was made.
    pub location: DecisionLocation,
    /// The decision's grade.
    pub grade: P2Grade,
    /// The certified margin for a `Certified` grade; `None` for `Snapped`
    /// (whose eta rides in the grade) and `FloatDecided`.
    pub margin: Option<f64>,
}

/// Per-property status in a [`PropertyLedger`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyStatus {
    /// Certified against its budget.
    Certified,
    /// Reported only (never gating).
    Reported,
    /// Refused.
    Refused,
    /// Not evaluated under this policy.
    NotChecked,
}

/// One property's ledger entry: status plus magnitude against its budget.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PropertyRecord {
    /// Which property this row is for.
    pub property: PropertyId,
    /// Its status.
    pub status: PropertyStatus,
    /// The achieved magnitude, when one is defined.
    pub magnitude: Option<f64>,
    /// The budget it was judged against, when one is defined.
    pub budget: Option<f64>,
}

/// One chain step's ledger entry (build spec s2A.7): the step margin and the
/// `tau_in` it consumed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChainStepRecord {
    /// The step's ordinal in composition order (order matters, s2A.7).
    pub step: u32,
    /// The stability margin `m_i` of the step.
    pub margin: f64,
    /// The `tau_in` the step consumed.
    pub tau_in_consumed: f64,
}

/// Per spec s5: per-property status+magnitude; per-P2-decision
/// grade+location+margin-or-eta; total `tau_in` charged; per-chain-step margins.
///
/// The FS s0.1 certificate tuple (`tau_in` consumed, `tau_rep` achieved,
/// isotopy discharged) rides in these ledger fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropertyLedger {
    /// Per-property rows, keyed P1..P5 in [`PropertyId::ALL`] order.
    pub properties: [PropertyRecord; 5],
    /// The P2 decisions.
    pub decisions: Vec<DecisionRecord>,
    /// Total `tau_in` charged by this operation.
    pub tau_in_charged: f64,
    /// Per-chain-step margins and `tau_in` consumption.
    pub chain_steps: Vec<ChainStepRecord>,
    /// The `tau_rep` actually achieved, when defined.
    pub tau_rep_achieved: Option<f64>,
    /// Whether the per-stratum one-sheet condition (FS s6.2 (iv)) was
    /// discharged.
    pub isotopy_discharged: bool,
}

/// A delivered value together with its evidence ledger.
#[derive(Debug, Clone, PartialEq)]
pub struct Delivered<T> {
    /// The delivered value.
    pub value: T,
    /// The evidence ledger for `value`.
    pub ledger: PropertyLedger,
}

/// The three-valued outcome of a policy-governed boolean operation.
///
/// This is a NEW enum; it does not replace [`truck_base`]'s `Outcome`. Old
/// APIs wrap it (BC-040); no existing site changes.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome<T> {
    /// The result is certified outright.
    Certified(T),
    /// The result is delivered with a fully populated ledger.
    Delivered(Delivered<T>),
}

/// A refusal that names its property and location, and cannot be constructed
/// without a cause and a resolution (build spec s5: "a refusal that cannot fill
/// every field is a bug").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocatedRefusal {
    /// Which property (P1..P5) the refusal concerns.
    pub property: PropertyId,
    /// The refusal's specific kind (the s2A.8 vocabulary).
    ///
    /// This field is the home of [`RefusalKind`]: the packet freezes the kind
    /// vocabulary separately from `LocatedRefusal`, and a refusal without its
    /// kind cannot be classified. It is additive to the packet's named fields.
    pub kind: RefusalKind,
    /// Where the refusal is located.
    pub where_: RefusalLocation,
    /// The uncertainty, in output units.
    pub magnitude: Option<f64>,
    /// The budget it was judged against.
    pub required: Option<f64>,
    /// The internal stage that refused — diagnostic, never the headline.
    pub cause: String,
    /// What would settle it.
    pub resolution: String,
}

impl LocatedRefusal {
    /// The refusing constructor: `cause` and `resolution` must both be
    /// non-empty (build spec s5).
    pub fn new(
        property: PropertyId,
        kind: RefusalKind,
        where_: RefusalLocation,
        magnitude: Option<f64>,
        required: Option<f64>,
        cause: impl Into<String>,
        resolution: impl Into<String>,
    ) -> Result<Self, LocatedRefusalInvalid> {
        let cause = cause.into();
        let resolution = resolution.into();
        if cause.is_empty() {
            return Err(LocatedRefusalInvalid { field: "cause" });
        }
        if resolution.is_empty() {
            return Err(LocatedRefusalInvalid {
                field: "resolution",
            });
        }
        Ok(Self {
            property,
            kind,
            where_,
            magnitude,
            required,
            cause,
            resolution,
        })
    }

    /// Document-level pin (build spec s2A.8): `DeviationUncertified` is a P5
    /// tessellation label ONLY. On the boolean path it NEVER gates volume —
    /// volume is P4, reported, never gating. A `P4` + `DeviationUncertified`
    /// pair is exactly what the pipeline must refuse to produce (the retired
    /// volume label).
    pub fn is_retired_volume_label(&self) -> bool {
        matches!(
            (self.property, &self.kind),
            (PropertyId::P4, RefusalKind::DeviationUncertified)
        )
    }
}

/// A located refusal was built with an empty `cause` or `resolution`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocatedRefusalInvalid {
    /// The offending field (`"cause"` | `"resolution"`).
    pub field: &'static str,
}

/// Why a decision could not be numerically resolved (carried by
/// [`RefusalKind::NumericallyUnresolved`]); the location rides in
/// [`LocatedRefusal::where_`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NumericalWitness {
    /// The internal stage that gave up.
    pub stage: String,
    /// The witness detail (e.g. `RootNotIsolated`, `KrawczykIndeterminate`).
    pub witness: String,
}

/// The refusal vocabulary of build spec s2A.8: re-adopted arms plus the
/// FS-named new arms. New vocabulary lives here because
/// `truck_base::evidence` is frozen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalKind {
    /// Input invalid or unrepairable within `tau_in` (FS s19). Exists in
    /// `truck_base::evidence`; re-exported meaning.
    InputOutsideBackwardBudget,
    /// A chain step left its stability cell (s2A.7).
    CompositionMarginExhausted,
    /// A required forward bound was exceeded (opt-in policies only).
    ForwardToleranceExceeded,
    /// Snap gap `eta > tau_in` (s2A.8; FS-named, new).
    SnapExceedsBackwardBudget {
        /// The offending snap gap.
        eta: f64,
    },
    /// The joint snap gate failed (s2A.8; FS-named, new).
    SnapClusterInadmissible,
    /// Decision unresolved after classify-then-solve; must carry its location
    /// via [`LocatedRefusal`].
    NumericallyUnresolved {
        /// Why it could not be resolved.
        witness: NumericalWitness,
    },
    /// A classification cycle disagreement; localizes the offending arc.
    Contradictory {
        /// The contradiction witness.
        witness: String,
    },
    /// The reach lower bound could not be certified large enough (FS s6.1);
    /// it does NOT mean the feature is small.
    ReachLowerBoundTooSmall,
    /// The isotopy degree was certified `> 1` (FS s6.2).
    MultiSheetInTube,
    /// The fibre root count was not certified within budget (FS s6.2).
    SheetCountUnresolved,
    /// The P3 representation budget was exhausted (s2A.6).
    FidelityBudgetExhausted,
    /// P1 validity: names the failed FS s1.1 invariant.
    InvalidSolid {
        /// The failed invariant.
        invariant: String,
    },
    /// P5 tessellation deviation ONLY. On the boolean path this label NEVER
    /// gates volume — volume is P4, reported, never gating (build spec s2A.8:
    /// retired as a volume label).
    DeviationUncertified,
}

// ---------------------------------------------------------------------------
// Part B — the C2 entry signature (frozen; trait only, no bodies)
// ---------------------------------------------------------------------------

/// The C2 entry point: `boolean_with_policy(a, op, b, policy)`.
///
/// The C2 contract, documented on the trait (build spec s5):
///
/// - old boolean APIs wrap this entry; **no existing site changes**;
/// - the result is [`Outcome`] — either a certified value or a value delivered
///   with a [`PropertyLedger`] — or a [`LocatedRefusal`] that names its
///   property, location and resolution;
/// - decisions are made jointly for one `x` within `tau_in` (s2A.5), so the
///   implementation must not decide pairwise.
///
/// Consumers (BC-040) implement it. This crate ships the trait only.
pub trait BooleanWithPolicy<Op, T> {
    /// Applies `op` to `a` and `b` under `policy`.
    fn boolean_with_policy(
        &self,
        a: &T,
        op: Op,
        b: &T,
        policy: &Policy,
    ) -> Result<Outcome<T>, LocatedRefusal>;
}

// ---------------------------------------------------------------------------
// Part C — the TrimmedFace representation (the wave-2 shared type)
// ---------------------------------------------------------------------------

/// A stable vertex identity (raw id; the crate names no geometry).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VertexId(pub u32);

/// A stable edge identity (raw id; the crate names no geometry).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EdgeId(pub u32);

/// One coedge-level trim edge: its pcurve, its world curve and its twin
/// (FS s1: the pcurve is attached to the coedge, not the edge).
#[derive(Debug, Clone, PartialEq)]
pub struct TrimEdge<C> {
    /// The parametric curve on the face carrier.
    pub pcurve: C,
    /// The world-space curve.
    pub world: C,
    /// The twin coedge on the opposite face, when paired.
    pub twin: Option<EdgeId>,
}

/// One closed cycle of [`TrimEdge`]s (a wire).
#[derive(Debug, Clone, PartialEq)]
pub struct TrimLoop<C> {
    /// The loop's coedges in traversal order.
    pub edges: Vec<TrimEdge<C>>,
    /// The loop's vertex cycle; length is `edges.len() + 1` and a closed loop
    /// has `vertices.first() == vertices.last()`.
    pub vertices: Vec<VertexId>,
}

/// A seam edge appears TWICE on one face (FS s8 periodicity contract); a
/// `SeamPair` names the two coedge indices (flattened over
/// [`TrimmedFace::boundary`] in loop then edge order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeamPair {
    /// Index of the first coedge.
    pub first: usize,
    /// Index of the second coedge.
    pub second: usize,
}

/// The certified same-parameter bound over one whole span (FS s1.1 invariant 4).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpanCert {
    /// The certified same-parameter tolerance.
    pub tau_same_parameter: f64,
    /// The number of certified cells.
    pub cells: u32,
}

/// A trimmed face: an exact (generic) carrier, its boundary loops, its seams
/// and the P3 fidelity fields (FS s6/s8; build spec s5 item 3).
#[derive(Debug, Clone, PartialEq)]
pub struct TrimmedFace<C, S> {
    /// The exact carrier handle (generic; the crate stays dependency-free).
    pub carrier: S,
    /// The boundary loops.
    pub boundary: Vec<TrimLoop<C>>,
    /// The seam pairs.
    pub seam_edges: Vec<SeamPair>,
    /// The control-polygon tube bound (REP-CRV-001), when certified.
    pub tube_bound: Option<f64>,
    /// The same-parameter certificate over the whole span (invariant 4).
    pub same_parameter_cert: Option<SpanCert>,
    /// Whether the FS s6.2 (iv-b) one-sheet condition was discharged.
    pub one_sheet_discharged: bool,
    /// Whether arrangement labels were preserved (FS s6.3).
    pub arrangement_labels_preserved: Option<bool>,
}

impl<C, S> TrimmedFace<C, S> {
    /// The full refusing constructor. Refuses when:
    ///
    /// 1. the boundary has no loops;
    /// 2. a loop is not closed (first vertex id != last vertex id);
    /// 3. `one_sheet_discharged == false` while a `tube_bound` is set (fidelity
    ///    ordering, FS s6);
    /// 4. a seam edge's loops do not traverse it twice.
    ///
    /// Every refusal is property P3 and returns [`LocatedRefusal`].
    pub fn try_new(
        carrier: S,
        boundary: Vec<TrimLoop<C>>,
        seam_edges: Vec<SeamPair>,
        tube_bound: Option<f64>,
        same_parameter_cert: Option<SpanCert>,
        one_sheet_discharged: bool,
        arrangement_labels_preserved: Option<bool>,
    ) -> Result<Self, LocatedRefusal> {
        check_boundary(&boundary)?;
        check_seam_traversal(&boundary, &seam_edges)?;
        check_fidelity_ordering(one_sheet_discharged, &tube_bound)?;
        Ok(Self {
            carrier,
            boundary,
            seam_edges,
            tube_bound,
            same_parameter_cert,
            one_sheet_discharged,
            arrangement_labels_preserved,
        })
    }

    /// Refusing constructor for condition 1+2: loops present and closed.
    pub fn try_new_loops_present_and_closed(
        carrier: S,
        boundary: Vec<TrimLoop<C>>,
        seam_edges: Vec<SeamPair>,
        tube_bound: Option<f64>,
        same_parameter_cert: Option<SpanCert>,
        one_sheet_discharged: bool,
        arrangement_labels_preserved: Option<bool>,
    ) -> Result<Self, LocatedRefusal> {
        check_boundary(&boundary)?;
        Ok(Self {
            carrier,
            boundary,
            seam_edges,
            tube_bound,
            same_parameter_cert,
            one_sheet_discharged,
            arrangement_labels_preserved,
        })
    }

    /// Refusing constructor for condition 3: fidelity ordering.
    pub fn try_new_fidelity_ordering(
        carrier: S,
        boundary: Vec<TrimLoop<C>>,
        seam_edges: Vec<SeamPair>,
        tube_bound: Option<f64>,
        same_parameter_cert: Option<SpanCert>,
        one_sheet_discharged: bool,
        arrangement_labels_preserved: Option<bool>,
    ) -> Result<Self, LocatedRefusal> {
        check_fidelity_ordering(one_sheet_discharged, &tube_bound)?;
        Ok(Self {
            carrier,
            boundary,
            seam_edges,
            tube_bound,
            same_parameter_cert,
            one_sheet_discharged,
            arrangement_labels_preserved,
        })
    }

    /// Refusing constructor for condition 4: seam double traversal.
    pub fn try_new_seam_traversal(
        carrier: S,
        boundary: Vec<TrimLoop<C>>,
        seam_edges: Vec<SeamPair>,
        tube_bound: Option<f64>,
        same_parameter_cert: Option<SpanCert>,
        one_sheet_discharged: bool,
        arrangement_labels_preserved: Option<bool>,
    ) -> Result<Self, LocatedRefusal> {
        check_seam_traversal(&boundary, &seam_edges)?;
        Ok(Self {
            carrier,
            boundary,
            seam_edges,
            tube_bound,
            same_parameter_cert,
            one_sheet_discharged,
            arrangement_labels_preserved,
        })
    }
}

fn check_boundary<C>(boundary: &[TrimLoop<C>]) -> Result<(), LocatedRefusal> {
    if boundary.is_empty() {
        return Err(p3_refusal(
            RefusalKind::SheetCountUnresolved,
            "trimmed face has no boundary loops",
            "supply at least one closed trim loop (FS s1: a face has one outer wire)",
        ));
    }
    for loop_ in boundary {
        if loop_.edges.is_empty() {
            return Err(p3_refusal(
                RefusalKind::SheetCountUnresolved,
                "trim loop has no edges",
                "supply a non-empty coedge cycle",
            ));
        }
        if loop_.vertices.len() != loop_.edges.len() + 1 {
            return Err(p3_refusal(
                RefusalKind::SheetCountUnresolved,
                "trim loop vertex cycle length does not match its edge count",
                "supply one more vertex than edges (the closing repeat)",
            ));
        }
        let starts = loop_.vertices.first();
        let ends = loop_.vertices.last();
        if starts != ends {
            return Err(p3_refusal(
                RefusalKind::SheetCountUnresolved,
                "trim loop is not closed (first vertex id != last vertex id)",
                "close the loop so the first and last vertex ids match (FS s1)",
            ));
        }
    }
    Ok(())
}

fn check_seam_traversal<C>(
    boundary: &[TrimLoop<C>],
    seam_edges: &[SeamPair],
) -> Result<(), LocatedRefusal> {
    let total: usize = boundary.iter().map(|loop_| loop_.edges.len()).sum();
    for pair in seam_edges {
        if pair.first == pair.second || pair.first >= total || pair.second >= total {
            return Err(p3_refusal(
                RefusalKind::MultiSheetInTube,
                "seam edge is not traversed twice by the face loops",
                "record both coedges of the seam edge on the face (FS s8)",
            ));
        }
    }
    Ok(())
}

fn check_fidelity_ordering(
    one_sheet_discharged: bool,
    tube_bound: &Option<f64>,
) -> Result<(), LocatedRefusal> {
    if !one_sheet_discharged && tube_bound.is_some() {
        return Err(p3_refusal(
            RefusalKind::FidelityBudgetExhausted,
            "one-sheet condition not discharged while a representation tube bound is set",
            "discharge the one-sheet condition before bounding the tube (FS s6.2 (iv-b))",
        ));
    }
    Ok(())
}

fn p3_refusal(kind: RefusalKind, cause: &str, resolution: &str) -> LocatedRefusal {
    LocatedRefusal {
        property: PropertyId::P3,
        kind,
        where_: RefusalLocation {
            side: OperandSide::Output,
            face: None,
            patch_pair: None,
            at: LocationBox::Param {
                u: (0.0, 0.0),
                v: (0.0, 0.0),
            },
        },
        magnitude: None,
        required: None,
        cause: cause.to_string(),
        resolution: resolution.to_string(),
    }
}
