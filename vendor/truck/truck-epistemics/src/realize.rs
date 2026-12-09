#![deny(clippy::unwrap_used)]

//! The CSG-realization evidence module (`docs/CSG_REALIZATION_BUILD_SPEC.md` §6):
//! the [`Stage`] list, the three-way [`Backing`], the chaining [`Cause`] carrier,
//! the private-field [`Refusal`] whose only constructor is [`stage_run`] (E-R4),
//! the §17 [`RefusalKind`] vocabulary and [`property_of`].
//!
//! `truck-epistemics` is the bottom of the crate graph and may name no geometry,
//! so the §6 seam types whose producers live above it are declared here as the
//! minimal serde-only shapes the combinator needs. No dependency is added and
//! `truck_base::evidence` stays frozen. [`Cause`] carries a trait object
//! (`Cause::Inner`, E-R2): a local cause serializes concretely, a wrapped one as
//! its `Debug` rendering.

use std::fmt;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::PropertyId;

/// One stage of the CSG realization pipeline: the closed enum R0..R9, in map
/// order; its serialized name is the `realize.yaml` link id (G1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stage {
    #[serde(rename = "R0-normalize")]
    R0,
    #[serde(rename = "R1-leaf")]
    R1,
    #[serde(rename = "R2-contact")]
    R2,
    #[serde(rename = "R3-split")]
    R3,
    #[serde(rename = "R4-classify")]
    R4,
    #[serde(rename = "R5-select")]
    R5,
    #[serde(rename = "R6-assemble")]
    R6,
    #[serde(rename = "R7-observe")]
    R7,
    #[serde(rename = "R8-tessellate")]
    R8,
    #[serde(rename = "R9-marshal")]
    R9,
}

impl Stage {
    /// The `realize.yaml` link id this stage names.
    pub const fn id(self) -> &'static str {
        match self {
            Stage::R0 => "R0-normalize",
            Stage::R1 => "R1-leaf",
            Stage::R2 => "R2-contact",
            Stage::R3 => "R3-split",
            Stage::R4 => "R4-classify",
            Stage::R5 => "R5-select",
            Stage::R6 => "R6-assemble",
            Stage::R7 => "R7-observe",
            Stage::R8 => "R8-tessellate",
            Stage::R9 => "R9-marshal",
        }
    }
}

/// The property P1..P5 a stage's refusals concern (§5, §6). The property-less
/// map stages (R0, R9) report under P2 so the field is total; P4 never gates.
pub const fn property_of(stage: Stage) -> PropertyId {
    match stage {
        Stage::R0 => PropertyId::P2,
        Stage::R1 => PropertyId::P1,
        Stage::R2 | Stage::R3 | Stage::R4 | Stage::R5 => PropertyId::P2,
        Stage::R6 => PropertyId::P1,
        Stage::R7 => PropertyId::P4,
        Stage::R8 => PropertyId::P5,
        Stage::R9 => PropertyId::P2,
    }
}

/// The proposition a refusal concerns (A7): distinguishes whether a failure
/// establishes something about a candidate boundary (`P1`), solid admissibility
/// (`P2`), or solid construction (`P3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Proposition {
    /// P1 — this candidate boundary is closed, manifold, and oriented.
    BoundaryManifold,
    /// P2 — the requested solid / interaction topology is admissible.
    SolidAdmissible,
    /// P3 — the kernel constructed the requested solid.
    SolidConstructed,
}

impl Proposition {
    /// The property P1..P3 this proposition concerns.
    pub const fn property(self) -> PropertyId {
        match self {
            Proposition::BoundaryManifold => PropertyId::P1,
            Proposition::SolidAdmissible => PropertyId::P2,
            Proposition::SolidConstructed => PropertyId::P3,
        }
    }

    /// Default proposition for a stage, kind, and backing when the cause did
    /// not explicitly name one.
    pub fn for_stage(stage: Stage, kind: &RefusalKind, backing: Backing) -> Self {
        if backing == Backing::NotBuilt || matches!(kind, RefusalKind::NotBuilt { .. }) {
            return Proposition::SolidConstructed;
        }
        match stage {
            Stage::R1 => match kind {
                RefusalKind::LeafComplexInvalid
                | RefusalKind::LeafPatchIrregular
                | RefusalKind::AssemblyNonManifold => Proposition::BoundaryManifold,
                _ => Proposition::SolidConstructed,
            },
            Stage::R0 | Stage::R2 | Stage::R3 | Stage::R4 | Stage::R5 => {
                Proposition::SolidAdmissible
            }
            Stage::R6 => match kind {
                RefusalKind::ClassificationParity
                | RefusalKind::SeedUncertified
                | RefusalKind::IncompleteStartSet
                | RefusalKind::TangentialCurve
                | RefusalKind::HighOrderJet
                | RefusalKind::Conditioning
                | RefusalKind::DeckExhausted
                | RefusalKind::R5EnclosureFailed
                | RefusalKind::TrimClipFailed
                | RefusalKind::NearOverlap
                | RefusalKind::SliverOrNearOverlap
                | RefusalKind::CornerUnsolved
                | RefusalKind::ClaimRefuted => Proposition::SolidAdmissible,
                _ => Proposition::BoundaryManifold,
            },
            Stage::R7 | Stage::R8 | Stage::R9 => Proposition::SolidConstructed,
        }
    }
}

/// The justification strength of a refusal (E-R1): the three backings are never
/// unified. `Disproven` carries a witness; `Inconclusive` a failed certificate
/// (retry/escalation may succeed); `NotBuilt` says nothing about the object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backing {
    /// The property provably fails; a witness is attached.
    Disproven,
    /// A certificate failed; budget, reframe or escalation may succeed.
    Inconclusive,
    /// No theorem or code covers this input class; no claim about the object.
    NotBuilt,
}

/// The closed §17 refusal taxonomy (31 kinds): the 25 existing §17 kinds plus
/// the six §6.3 amendments (RZ-10b). Any failure that fits no kind here is a
/// spec gap and must amend §17 or use [`RefusalKind::NotBuilt`] with the link
/// named (E-R3); never relabel into an approximately-matching kind.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalKind {
    /// Disproven.
    SpineNotC1,
    /// Disproven.
    FrameSingular,
    /// Disproven.
    ProfileCollapse,
    /// Disproven.
    ProfileCorrespondenceMismatch,
    /// Disproven.
    NonFinite,
    /// Disproven.
    WindingAuditFailed,
    /// Disproven.
    NonDyadicSharedRequest,
    /// Disproven.
    CarrierSingularity,
    /// Disproven.
    ChartExhausted,
    /// Disproven.
    TranscendentalCarrier,
    /// Disproven — may be re-backed Inconclusive for the §7.1 straddle.
    WeightDegenerate,
    /// Inconclusive.
    DeckExhausted,
    /// Inconclusive.
    Conditioning,
    /// Inconclusive.
    TangentialCurve,
    /// Inconclusive.
    HighOrderJet,
    /// Inconclusive.
    IncompleteStartSet,
    /// Inconclusive.
    R5EnclosureFailed,
    /// Inconclusive.
    TrimClipFailed,
    /// Disproven (of `ExactSheet`).
    NearOverlap,
    /// Disproven.
    OffsetDegenerate,
    /// Disproven.
    OffsetSwallowtail,
    /// Inconclusive.
    CornerUnsolved,
    /// Inconclusive.
    SliverOrNearOverlap,
    /// Disproven.
    ClaimRefuted,
    /// Inconclusive.
    Budget,
    /// §6.3 kind 1 — **NotBuilt**, raised by any stub: the input class has no
    /// implementation and `link` names the `realize.yaml` stage that would own
    /// it. Says **nothing** about the object (E-R1/E-R3), so its backing is
    /// `NotBuilt` and it is final for the input (E-R8).
    NotBuilt {
        /// The `realize.yaml` link id of the unbuilt stage.
        link: String,
    },
    /// §6.3 kind 2 — **Disproven**, raised by R1 (property P1): a leaf's cell
    /// complex fails T0(a), the closed-manifold condition (e.g. an edge not
    /// shared by exactly two faces). A witness is attached.
    LeafComplexInvalid,
    /// §6.3 kind 3 — **Inconclusive**, raised by R1 (property P1): T0(c)
    /// surface regularity could not be certified on the face interior.
    LeafPatchIrregular,
    /// §6.3 kind 4 — **Inconclusive**, raised by R4 (property P2): a parity
    /// invariant over the classification graph failed, proving a contact trace
    /// is missing — an UPSTREAM incompleteness surfaced honestly, not a
    /// property of the geometry.
    ClassificationParity,
    /// §6.3 kind 5 — **Inconclusive**, raised by R4 (property P2): no certified
    /// seed point exists for a connected component of the classification graph.
    SeedUncertified,
    /// §6.3 kind 6 — **Inconclusive**, raised by R6 (property P1): the kernel's
    /// fragments do not assemble into a closed, manifold, oriented boundary.
    /// That is a failure of the construction, not a proof about the result.
    AssemblyNonManifold,
}

/// A content-addressed identity of a normalized subtree (§3). The producer
/// (RZ-11) computes the digest; the crate owns only the shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NodeId([u8; 32]);

impl NodeId {
    /// Wraps the 32-byte content digest.
    pub const fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The raw digest.
    pub const fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// An authored face id on a leaf (raw; the crate names no geometry).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AuthoredFaceId(pub u32);

/// One leaf carried by a refusal: its node and, when known, the authored face.
pub type LeafRef = (NodeId, Option<AuthoredFaceId>);

/// Why a refusal happened: the residual or owning link, the enclosing box, the
/// failed predicate and the rendered cause chain (§6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Evidence {
    /// The residual or owning map link named by the failure.
    pub residual: Option<String>,
    /// The world/parameter box the failure ran over, when one exists.
    pub ibox: Option<[f64; 6]>,
    /// The failed predicate / invariant name.
    pub predicate: Option<String>,
    /// The rendered cause chain, innermost first.
    pub causes: Vec<String>,
}

/// The partial result a mid-build refusal carried, when one exists.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartialResult {
    /// The stage at which partial work stopped.
    pub stage: Stage,
    /// A human-readable note about the partial state.
    pub note: String,
}

/// A stage checker's verdict (kernel `ClaimVerdict`): the postcondition is
/// certified true, certified false, or undecided.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ClaimVerdict<T, E, R> {
    /// The postcondition is certified true.
    Proven(T),
    /// The postcondition is certified false; carries the violating witness.
    Disproven(E),
    /// The postcondition is undecided; carries the reason.
    Inconclusive(R),
}

/// The witness a failed checker postcondition produced.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Violation {
    /// The §17 kind the violation is reported under.
    pub kind: RefusalKind,
    /// What the postcondition observed.
    pub detail: String,
}

/// Why a checker postcondition could not be decided.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reason {
    /// The §17 kind the undecided postcondition is reported under.
    pub kind: RefusalKind,
    /// What stayed undecided.
    pub detail: String,
}

/// A stage-local cause. Stages return this; only [`stage_run`] turns one into a
/// [`Refusal`] (E-R4). A lower stage's cause is wrapped as [`Cause::Inner`] with
/// its `Debug` rendering so causes chain and are never erased (E-R2).
pub enum Cause {
    /// A stage-local failure: everything a [`Refusal`] needs but `stage`/`node`.
    Local {
        /// The justification strength of this failure.
        backing: Backing,
        /// The §17 kind this failure is reported under.
        kind: RefusalKind,
        /// The leaves this failure concerns.
        leaves: Vec<LeafRef>,
        /// The evidence grounding the failure.
        evidence: Evidence,
        /// The partial result, when the stage stopped mid-build.
        partial: Option<PartialResult>,
    },
    /// A lower stage's cause, wrapped rather than replaced (E-R2).
    Inner(Box<dyn CauseInfo>),
}

/// What a stage-local cause exposes so the combinator can build a [`Refusal`]
/// and so nested causes render as a chain (E-R2).
pub trait CauseInfo: fmt::Debug {
    /// The backing strength of the wrapped cause.
    fn backing(&self) -> Backing;
    /// The §17 kind of the wrapped cause.
    fn kind(&self) -> RefusalKind;
    /// The leaves the wrapped cause concerns.
    fn leaves(&self) -> Vec<LeafRef>;
    /// The evidence grounding the wrapped cause.
    fn evidence(&self) -> Evidence;
    /// The partial result, when the wrapped cause stopped mid-build.
    fn partial(&self) -> Option<PartialResult>;
    /// The explicit proposition this cause concerns, when overridden from the
    /// stage's default.
    fn subject(&self) -> Option<Proposition> {
        None
    }
}

impl Cause {
    /// Attaches an explicit [`Proposition`] subject onto this cause so
    /// [`stage_run`] attributes the resulting [`Refusal`] to that proposition
    /// rather than the stage's default.
    pub fn with_subject(self, subject: Proposition) -> Self {
        Cause::Inner(Box::new(SubjectCause {
            subject,
            inner: self,
        }))
    }

    /// The explicit proposition attached to this cause, if any.
    pub fn explicit_subject(&self) -> Option<Proposition> {
        CauseInfo::subject(self)
    }
}

struct SubjectCause {
    subject: Proposition,
    inner: Cause,
}

impl fmt::Debug for SubjectCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.inner)
    }
}

impl CauseInfo for SubjectCause {
    fn backing(&self) -> Backing {
        self.inner.backing()
    }
    fn kind(&self) -> RefusalKind {
        self.inner.kind()
    }
    fn leaves(&self) -> Vec<LeafRef> {
        self.inner.leaves()
    }
    fn evidence(&self) -> Evidence {
        self.inner.evidence()
    }
    fn partial(&self) -> Option<PartialResult> {
        self.inner.partial()
    }
    fn subject(&self) -> Option<Proposition> {
        Some(self.subject)
    }
}

impl CauseInfo for Cause {
    fn backing(&self) -> Backing {
        match self {
            Cause::Local { backing, .. } => *backing,
            Cause::Inner(inner) => inner.backing(),
        }
    }
    fn kind(&self) -> RefusalKind {
        match self {
            Cause::Local { kind, .. } => kind.clone(),
            Cause::Inner(inner) => inner.kind(),
        }
    }
    fn leaves(&self) -> Vec<LeafRef> {
        match self {
            Cause::Local { leaves, .. } => leaves.clone(),
            Cause::Inner(inner) => inner.leaves(),
        }
    }
    fn evidence(&self) -> Evidence {
        match self {
            Cause::Local { evidence, .. } => evidence.clone(),
            Cause::Inner(inner) => inner.evidence(),
        }
    }
    fn partial(&self) -> Option<PartialResult> {
        match self {
            Cause::Local { partial, .. } => partial.clone(),
            Cause::Inner(inner) => inner.partial(),
        }
    }
    fn subject(&self) -> Option<Proposition> {
        match self {
            Cause::Local { .. } => None,
            Cause::Inner(inner) => inner.subject(),
        }
    }
}

impl fmt::Debug for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cause::Local {
                backing,
                kind,
                evidence,
                ..
            } => {
                write!(f, "{kind:?} ({backing:?})")?;
                for cause in &evidence.causes {
                    write!(f, " <- {cause}")?;
                }
                Ok(())
            }
            Cause::Inner(inner) => write!(f, "{inner:?}"),
        }
    }
}

/// An opaque cause produced by deserializing a wrapped cause's rendering: it
/// renders identically but carries no structured fields.
struct OpaqueCause(String);

impl fmt::Debug for OpaqueCause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl CauseInfo for OpaqueCause {
    fn backing(&self) -> Backing {
        Backing::Inconclusive
    }
    fn kind(&self) -> RefusalKind {
        RefusalKind::Budget
    }
    fn leaves(&self) -> Vec<LeafRef> {
        Vec::new()
    }
    fn evidence(&self) -> Evidence {
        Evidence {
            causes: vec![self.0.clone()],
            ..Evidence::default()
        }
    }
    fn partial(&self) -> Option<PartialResult> {
        None
    }
}

#[derive(Serialize, Deserialize)]
enum CauseRepr {
    Local {
        backing: Backing,
        kind: RefusalKind,
        leaves: Vec<LeafRef>,
        evidence: Evidence,
        partial: Option<PartialResult>,
    },
    Inner(String),
}

impl Serialize for Cause {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Cause::Local {
                backing,
                kind,
                leaves,
                evidence,
                partial,
            } => CauseRepr::Local {
                backing: *backing,
                kind: kind.clone(),
                leaves: leaves.clone(),
                evidence: evidence.clone(),
                partial: partial.clone(),
            }
            .serialize(serializer),
            Cause::Inner(inner) => CauseRepr::Inner(format!("{inner:?}")).serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Cause {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match CauseRepr::deserialize(deserializer)? {
            CauseRepr::Local {
                backing,
                kind,
                leaves,
                evidence,
                partial,
            } => Cause::Local {
                backing,
                kind,
                leaves,
                evidence,
                partial,
            },
            CauseRepr::Inner(debug) => Cause::Inner(Box::new(OpaqueCause(debug))),
        })
    }
}

/// A sound statement about evidence (§6): where it was raised, on what, why,
/// with what strength and what witness. Fields are private; the only public
/// constructor is [`stage_run`] (E-R4 / G5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Refusal {
    stage: Stage,
    node: NodeId,
    leaves: Vec<LeafRef>,
    backing: Backing,
    kind: RefusalKind,
    property: PropertyId,
    subject: Proposition,
    evidence: Evidence,
    partial: Option<PartialResult>,
}

impl Refusal {
    pub(in crate::realize) fn from_cause(stage: Stage, node: NodeId, cause: &Cause) -> Self {
        let mut evidence = cause.evidence();
        evidence.causes.insert(0, format!("{cause:?}"));
        let backing = cause.backing();
        let kind = cause.kind();
        let subject = cause
            .subject()
            .unwrap_or_else(|| Proposition::for_stage(stage, &kind, backing));
        Self {
            stage,
            node,
            leaves: cause.leaves(),
            backing,
            kind,
            property: property_of(stage),
            subject,
            evidence,
            partial: cause.partial(),
        }
    }

    pub(in crate::realize) fn from_parts(
        stage: Stage,
        node: NodeId,
        backing: Backing,
        kind: RefusalKind,
        detail: String,
    ) -> Self {
        let subject = Proposition::for_stage(stage, &kind, backing);
        Self {
            stage,
            node,
            leaves: Vec::new(),
            backing,
            kind,
            property: property_of(stage),
            subject,
            evidence: Evidence {
                causes: vec![detail],
                ..Evidence::default()
            },
            partial: None,
        }
    }

    /// The stage that refused.
    pub fn stage(&self) -> Stage {
        self.stage
    }
    /// The node the refusal was raised on.
    pub fn node(&self) -> &NodeId {
        &self.node
    }
    /// The leaves the refusal concerns.
    pub fn leaves(&self) -> &[LeafRef] {
        &self.leaves
    }
    /// The justification strength (E-R1).
    pub fn backing(&self) -> Backing {
        self.backing
    }
    /// The §17 kind.
    pub fn kind(&self) -> RefusalKind {
        self.kind.clone()
    }
    /// The property this refusal concerns (`property_of(stage)`).
    pub fn property(&self) -> PropertyId {
        self.property
    }
    /// The proposition this refusal concerns (`BoundaryManifold`,
    /// `SolidAdmissible`, or `SolidConstructed`).
    pub fn subject(&self) -> Proposition {
        self.subject
    }
    /// Alias for [`Self::subject`].
    pub fn proposition(&self) -> Proposition {
        self.subject
    }
    /// Overrides the proposition subject attributed to this refusal (for
    /// example, attributing an R6 failure caused by upstream inconclusive steps
    /// to [`Proposition::SolidAdmissible`]).
    pub fn with_subject(mut self, subject: Proposition) -> Self {
        self.subject = subject;
        self
    }
    /// The grounding evidence, including the rendered cause chain.
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
    /// The partial result, when the build stopped mid-way.
    pub fn partial(&self) -> Option<&PartialResult> {
        self.partial.as_ref()
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} refused: {:?} ({:?}) [{:?}]",
            self.stage.id(),
            self.kind,
            self.backing,
            self.subject
        )?;
        for cause in &self.evidence.causes {
            write!(f, " <- {cause}")?;
        }
        Ok(())
    }
}

/// The outcome of one observed stage run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageOutcome {
    /// The stage produced its output and its checker agreed.
    Ok,
    /// The stage's own body refused with this kind.
    Refused(RefusalKind),
    /// The independent checker disproved the postcondition.
    CheckerDisproven(RefusalKind),
    /// The independent checker could not decide.
    CheckerInconclusive(RefusalKind),
}

/// One entry of the per-process stage observation trace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageTraceEntry {
    /// The stage that ran.
    pub stage: Stage,
    /// Its outcome.
    pub outcome: StageOutcome,
    /// Wall time of the stage run, in milliseconds.
    pub wall_ms: f64,
}

type StageTrace = Mutex<Vec<StageTraceEntry>>;

fn stage_trace_log() -> &'static StageTrace {
    static TRACE: OnceLock<StageTrace> = OnceLock::new();
    TRACE.get_or_init(|| Mutex::new(Vec::new()))
}

/// The ordered stage trace recorded by this process since the last reset.
pub fn stage_trace() -> Vec<StageTraceEntry> {
    stage_trace_log()
        .lock()
        .map(|trace| trace.clone())
        .unwrap_or_default()
}

/// Clears the process-wide stage trace (called at the top-level realize door).
pub fn reset_stage_trace() {
    if let Ok(mut trace) = stage_trace_log().lock() {
        trace.clear();
    }
}

fn record_stage(stage: Stage, outcome: StageOutcome, started: Instant) {
    if let Ok(mut trace) = stage_trace_log().lock() {
        trace.push(StageTraceEntry {
            stage,
            outcome,
            wall_ms: started.elapsed().as_secs_f64() * 1000.0,
        });
    }
}

/// Runs a stage and always produces the one [`Refusal`] type (E-R4).
///
/// `f` runs first; its `Err(Cause)` becomes a `Refusal` with `stage` and `node`
/// filled here and the rest from the cause. On success the independent checker
/// runs — always under `cfg(test)`, otherwise only when `LOOK_TRACE` is set
/// (V3) — and a `Disproven`/`Inconclusive` verdict becomes a `Refusal` too.
pub fn stage_run<I, O>(
    stage: Stage,
    node: &NodeId,
    input: &I,
    f: impl FnOnce(&I) -> Result<O, Cause>,
    check: impl FnOnce(&O, &I) -> ClaimVerdict<(), Violation, Reason>,
) -> Result<O, Refusal> {
    let started = Instant::now();
    // LOOK_STAGE_TRACE (diagnostic only): stage entry, so a run killed by a
    // timeout still names the stage it was in.
    if std::env::var_os("LOOK_STAGE_TRACE").is_some() && !matches!(stage, Stage::R1) {
        eprintln!("STAGE enter {}", stage.id());
    }
    let output = match f(input) {
        Ok(output) => output,
        Err(cause) => {
            let refusal = Refusal::from_cause(stage, *node, &cause);
            record_stage(stage, StageOutcome::Refused(refusal.kind()), started);
            return Err(refusal);
        }
    };
    if !checker_enabled() {
        record_stage(stage, StageOutcome::Ok, started);
        return Ok(output);
    }
    match check(&output, input) {
        ClaimVerdict::Proven(()) => {
            record_stage(stage, StageOutcome::Ok, started);
            Ok(output)
        }
        ClaimVerdict::Disproven(violation) => {
            let kind = violation.kind.clone();
            let refusal = Refusal::from_parts(
                stage,
                *node,
                Backing::Disproven,
                violation.kind,
                violation.detail,
            );
            record_stage(stage, StageOutcome::CheckerDisproven(kind), started);
            Err(refusal)
        }
        ClaimVerdict::Inconclusive(reason) => {
            let kind = reason.kind.clone();
            let refusal = Refusal::from_parts(
                stage,
                *node,
                Backing::Inconclusive,
                reason.kind,
                reason.detail,
            );
            record_stage(stage, StageOutcome::CheckerInconclusive(kind), started);
            Err(refusal)
        }
    }
}

/// Whether the stage checker runs: always in tests, otherwise only under
/// `LOOK_TRACE` (V3). `cfg!(test)` is a value, not an item fork (G7).
#[inline]
fn checker_enabled() -> bool {
    cfg!(test) || std::env::var_os("LOOK_TRACE").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node() -> NodeId {
        NodeId::new([7u8; 32])
    }

    const STAGES: [Stage; 10] = [
        Stage::R0,
        Stage::R1,
        Stage::R2,
        Stage::R3,
        Stage::R4,
        Stage::R5,
        Stage::R6,
        Stage::R7,
        Stage::R8,
        Stage::R9,
    ];

    fn kinds() -> Vec<RefusalKind> {
        vec![
            RefusalKind::SpineNotC1,
            RefusalKind::FrameSingular,
            RefusalKind::ProfileCollapse,
            RefusalKind::ProfileCorrespondenceMismatch,
            RefusalKind::NonFinite,
            RefusalKind::WindingAuditFailed,
            RefusalKind::NonDyadicSharedRequest,
            RefusalKind::CarrierSingularity,
            RefusalKind::ChartExhausted,
            RefusalKind::TranscendentalCarrier,
            RefusalKind::WeightDegenerate,
            RefusalKind::DeckExhausted,
            RefusalKind::Conditioning,
            RefusalKind::TangentialCurve,
            RefusalKind::HighOrderJet,
            RefusalKind::IncompleteStartSet,
            RefusalKind::R5EnclosureFailed,
            RefusalKind::TrimClipFailed,
            RefusalKind::NearOverlap,
            RefusalKind::OffsetDegenerate,
            RefusalKind::OffsetSwallowtail,
            RefusalKind::CornerUnsolved,
            RefusalKind::SliverOrNearOverlap,
            RefusalKind::ClaimRefuted,
            RefusalKind::Budget,
            RefusalKind::NotBuilt {
                link: "R1-leaf".to_string(),
            },
            RefusalKind::LeafComplexInvalid,
            RefusalKind::LeafPatchIrregular,
            RefusalKind::ClassificationParity,
            RefusalKind::SeedUncertified,
            RefusalKind::AssemblyNonManifold,
        ]
    }

    fn local(backing: Backing, kind: RefusalKind) -> Cause {
        Cause::Local {
            backing,
            kind,
            leaves: vec![(node(), Some(AuthoredFaceId(3)))],
            evidence: Evidence {
                residual: Some("residual.r1".to_string()),
                ibox: Some([0.0, 1.0, 0.0, 1.0, 0.0, 1.0]),
                predicate: None,
                causes: Vec::new(),
            },
            partial: None,
        }
    }

    #[test]
    fn stage_serde_round_trips_and_names_the_link_ids() {
        for stage in STAGES {
            let text = serde_json::to_string(&stage).expect("stage serializes");
            assert_eq!(text, format!("\"{}\"", stage.id()));
            assert_eq!(
                serde_json::from_str::<Stage>(&text).expect("re-parses"),
                stage
            );
        }
    }

    #[test]
    fn backing_serde_round_trips() {
        for backing in [Backing::Disproven, Backing::Inconclusive, Backing::NotBuilt] {
            let text = serde_json::to_string(&backing).expect("backing serializes");
            assert_eq!(
                serde_json::from_str::<Backing>(&text).expect("re-parses"),
                backing
            );
        }
    }

    #[test]
    fn refusal_kind_serde_round_trips_per_variant() {
        for kind in kinds() {
            let text = serde_json::to_string(&kind).expect("kind serializes");
            assert_eq!(
                serde_json::from_str::<RefusalKind>(&text).expect("re-parses"),
                kind
            );
        }
    }

    #[test]
    fn the_6_3_kinds_serialize_to_their_snake_case_names() {
        let named = [
            (RefusalKind::LeafComplexInvalid, "\"leaf_complex_invalid\""),
            (RefusalKind::LeafPatchIrregular, "\"leaf_patch_irregular\""),
            (
                RefusalKind::ClassificationParity,
                "\"classification_parity\"",
            ),
            (RefusalKind::SeedUncertified, "\"seed_uncertified\""),
            (
                RefusalKind::AssemblyNonManifold,
                "\"assembly_non_manifold\"",
            ),
        ];
        for (kind, expected) in named {
            assert_eq!(serde_json::to_string(&kind).expect("serializes"), expected);
        }
        assert_eq!(
            serde_json::to_string(&RefusalKind::NotBuilt {
                link: "R1-leaf".to_string(),
            })
            .expect("serializes"),
            "{\"not_built\":{\"link\":\"R1-leaf\"}}"
        );
    }

    #[test]
    fn the_6_3_kinds_carry_their_stated_backing_and_raising_stage() {
        let cases = [
            (
                RefusalKind::LeafComplexInvalid,
                Stage::R1,
                Backing::Disproven,
            ),
            (
                RefusalKind::LeafPatchIrregular,
                Stage::R1,
                Backing::Inconclusive,
            ),
            (
                RefusalKind::ClassificationParity,
                Stage::R4,
                Backing::Inconclusive,
            ),
            (
                RefusalKind::SeedUncertified,
                Stage::R4,
                Backing::Inconclusive,
            ),
            (
                RefusalKind::AssemblyNonManifold,
                Stage::R6,
                Backing::Disproven,
            ),
        ];
        for (kind, stage, backing) in cases {
            let refusal = stage_run(
                stage,
                &node(),
                &(),
                |_| Err::<(), _>(local(backing, kind.clone())),
                |_, _| ClaimVerdict::Proven(()),
            )
            .expect_err("a §6.3 refusal is raised");
            assert_eq!(refusal.kind(), kind);
            assert_eq!(refusal.backing(), backing);
            assert_eq!(refusal.stage(), stage);
            assert_eq!(refusal.property(), property_of(stage));
        }
    }

    #[test]
    fn the_not_built_kind_says_nothing_about_the_object() {
        let link = "R6-assemble".to_string();
        let refusal = stage_run(
            Stage::R6,
            &node(),
            &(),
            |_| {
                Err::<(), _>(local(
                    Backing::NotBuilt,
                    RefusalKind::NotBuilt { link: link.clone() },
                ))
            },
            |_, _| ClaimVerdict::Proven(()),
        )
        .expect_err("an unbuilt stage refuses");
        assert_eq!(refusal.backing(), Backing::NotBuilt);
        assert_eq!(refusal.kind(), RefusalKind::NotBuilt { link });
    }

    #[test]
    fn refusal_kind_matches_exhaustively_without_a_wildcard() {
        fn reported(kind: &RefusalKind) {
            match kind {
                RefusalKind::SpineNotC1
                | RefusalKind::FrameSingular
                | RefusalKind::ProfileCollapse
                | RefusalKind::ProfileCorrespondenceMismatch
                | RefusalKind::NonFinite
                | RefusalKind::WindingAuditFailed
                | RefusalKind::NonDyadicSharedRequest
                | RefusalKind::CarrierSingularity
                | RefusalKind::ChartExhausted
                | RefusalKind::TranscendentalCarrier
                | RefusalKind::WeightDegenerate
                | RefusalKind::DeckExhausted
                | RefusalKind::Conditioning
                | RefusalKind::TangentialCurve
                | RefusalKind::HighOrderJet
                | RefusalKind::IncompleteStartSet
                | RefusalKind::R5EnclosureFailed
                | RefusalKind::TrimClipFailed
                | RefusalKind::NearOverlap
                | RefusalKind::OffsetDegenerate
                | RefusalKind::OffsetSwallowtail
                | RefusalKind::CornerUnsolved
                | RefusalKind::SliverOrNearOverlap
                | RefusalKind::ClaimRefuted
                | RefusalKind::Budget
                | RefusalKind::NotBuilt { .. }
                | RefusalKind::LeafComplexInvalid
                | RefusalKind::LeafPatchIrregular
                | RefusalKind::ClassificationParity
                | RefusalKind::SeedUncertified
                | RefusalKind::AssemblyNonManifold => {}
            }
        }
        for kind in kinds() {
            reported(&kind);
        }
    }

    #[test]
    fn property_of_maps_every_stage() {
        assert_eq!(property_of(Stage::R1), PropertyId::P1);
        assert_eq!(property_of(Stage::R2), PropertyId::P2);
        assert_eq!(property_of(Stage::R3), PropertyId::P2);
        assert_eq!(property_of(Stage::R4), PropertyId::P2);
        assert_eq!(property_of(Stage::R5), PropertyId::P2);
        assert_eq!(property_of(Stage::R6), PropertyId::P1);
        assert_eq!(property_of(Stage::R7), PropertyId::P4);
        assert_eq!(property_of(Stage::R8), PropertyId::P5);
    }

    #[test]
    fn clean_stage_is_ok() {
        let result = stage_run(
            Stage::R1,
            &node(),
            &3u32,
            |_| Ok(6u32),
            |_, _| ClaimVerdict::Proven(()),
        );
        assert_eq!(result.expect("clean stage succeeds"), 6);
    }

    #[test]
    fn stage_run_builds_the_only_refusal_and_fills_stage_and_node() {
        let refusal = stage_run(
            Stage::R6,
            &node(),
            &(),
            |_| Err::<(), _>(local(Backing::Disproven, RefusalKind::SpineNotC1)),
            |_, _| ClaimVerdict::Proven(()),
        )
        .expect_err("a failing stage refuses");
        assert_eq!(refusal.stage(), Stage::R6);
        assert_eq!(*refusal.node(), node());
        assert_eq!(refusal.backing(), Backing::Disproven);
        assert_eq!(refusal.kind(), RefusalKind::SpineNotC1);
        assert_eq!(refusal.property(), PropertyId::P1);
        assert_eq!(refusal.leaves(), &[(node(), Some(AuthoredFaceId(3)))]);
        assert!(refusal.partial().is_none());
        assert_eq!(refusal.evidence().residual.as_deref(), Some("residual.r1"));
    }

    #[test]
    fn stage_run_wires_the_cause_chain() {
        let outer = Cause::Inner(Box::new(local(
            Backing::Disproven,
            RefusalKind::CarrierSingularity,
        )));
        let refusal = stage_run(
            Stage::R2,
            &node(),
            &(),
            |_| Err::<(), _>(outer),
            |_, _| ClaimVerdict::Proven(()),
        )
        .expect_err("a wrapped cause refuses");
        assert_eq!(refusal.kind(), RefusalKind::CarrierSingularity);
        assert_eq!(refusal.backing(), Backing::Disproven);
        assert!(
            refusal
                .evidence()
                .causes
                .iter()
                .any(|c| c.contains("CarrierSingularity"))
        );
        assert!(refusal.to_string().contains("CarrierSingularity"));
    }

    #[test]
    fn checker_disproven_and_inconclusive_refuse() {
        let disproven = stage_run(
            Stage::R4,
            &node(),
            &(),
            |_| Ok::<_, Cause>(()),
            |_, _| {
                ClaimVerdict::Disproven(Violation {
                    kind: RefusalKind::ClaimRefuted,
                    detail: "parity nonzero".to_string(),
                })
            },
        )
        .expect_err("a disproven checker refuses");
        assert_eq!(disproven.backing(), Backing::Disproven);
        assert_eq!(disproven.kind(), RefusalKind::ClaimRefuted);

        let inconclusive = stage_run(
            Stage::R5,
            &node(),
            &(),
            |_| Ok::<_, Cause>(()),
            |_, _| {
                ClaimVerdict::Inconclusive(Reason {
                    kind: RefusalKind::Conditioning,
                    detail: "margin too small".to_string(),
                })
            },
        )
        .expect_err("an inconclusive checker refuses");
        assert_eq!(inconclusive.backing(), Backing::Inconclusive);
        assert_eq!(inconclusive.kind(), RefusalKind::Conditioning);
    }

    #[test]
    fn cause_debug_renders_the_chain() {
        let wrapped = Cause::Inner(Box::new(local(Backing::Inconclusive, RefusalKind::Budget)));
        let rendered = format!("{wrapped:?}");
        assert!(rendered.contains("Budget"));
        assert!(rendered.contains("Inconclusive"));
    }

    #[test]
    fn cause_serde_round_trips_as_a_stable_rendering() {
        let cause = Cause::Inner(Box::new(local(
            Backing::NotBuilt,
            RefusalKind::ClaimRefuted,
        )));
        let text = serde_json::to_string(&cause).expect("cause serializes");
        let again: Cause = serde_json::from_str(&text).expect("cause re-parses");
        assert_eq!(serde_json::to_string(&again).expect("re-serializes"), text);
        assert_eq!(format!("{again:?}"), format!("{cause:?}"));
    }

    #[test]
    fn refusal_serde_round_trips() {
        let refusal = stage_run(
            Stage::R3,
            &node(),
            &(),
            |_| Err::<(), _>(local(Backing::Disproven, RefusalKind::NearOverlap)),
            |_, _| ClaimVerdict::Proven(()),
        )
        .expect_err("refuses");
        let text = serde_json::to_string(&refusal).expect("refusal serializes");
        assert_eq!(
            serde_json::from_str::<Refusal>(&text).expect("re-parses"),
            refusal
        );
    }

    #[test]
    fn proposition_serde_round_trips_and_distinguishes_r6_subjects() {
        for prop in [
            Proposition::BoundaryManifold,
            Proposition::SolidAdmissible,
            Proposition::SolidConstructed,
        ] {
            let text = serde_json::to_string(&prop).expect("proposition serializes");
            assert_eq!(
                serde_json::from_str::<Proposition>(&text).expect("re-parses"),
                prop
            );
        }
        assert_eq!(Proposition::BoundaryManifold.property(), PropertyId::P1);
        assert_eq!(Proposition::SolidAdmissible.property(), PropertyId::P2);
        assert_eq!(Proposition::SolidConstructed.property(), PropertyId::P3);

        let r6_manifold = stage_run(
            Stage::R6,
            &node(),
            &(),
            |_| {
                Err::<(), _>(local(
                    Backing::Inconclusive,
                    RefusalKind::AssemblyNonManifold,
                ))
            },
            |_, _| ClaimVerdict::Proven(()),
        )
        .expect_err("r6 manifold refusal");
        assert_eq!(r6_manifold.subject(), Proposition::BoundaryManifold);

        let r6_upstream_p2 = stage_run(
            Stage::R6,
            &node(),
            &(),
            |_| {
                Err::<(), _>(
                    local(Backing::Inconclusive, RefusalKind::AssemblyNonManifold)
                        .with_subject(Proposition::SolidAdmissible),
                )
            },
            |_, _| ClaimVerdict::Proven(()),
        )
        .expect_err("r6 upstream p2 refusal");
        assert_eq!(r6_upstream_p2.subject(), Proposition::SolidAdmissible);

        let r6_not_built = stage_run(
            Stage::R6,
            &node(),
            &(),
            |_| {
                Err::<(), _>(local(
                    Backing::NotBuilt,
                    RefusalKind::NotBuilt {
                        link: "R6-assemble".to_string(),
                    },
                ))
            },
            |_, _| ClaimVerdict::Proven(()),
        )
        .expect_err("r6 not_built refusal");
        assert_eq!(r6_not_built.subject(), Proposition::SolidConstructed);
    }
}
