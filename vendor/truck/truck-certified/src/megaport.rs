#![deny(clippy::unwrap_used)]

//! The stage-port protocol between the admission funnel and the certified
//! megastructure (MEGAPORT-1-PORT-PROTOCOL).
//!
//! The funnel (`truck123d`: `bd_bridge` plus the truck123d atlas chain) and the
//! certified megastructure (`truck-certified`: `formal/`, `tangency/`,
//! `kernel/`, `construct/`, `domain/`, `cfp/`) grew side by side with no shared
//! contract. This module is the CONTRACT layer only — the wall-socket, not the
//! appliances. It declares the measured funnel stages as ports (traits) over
//! evidence-level boundary contracts; the landed funnel machinery is the
//! default implementation and the future megastructure arms (CTE tangency,
//! `ssi_trace`, `trimclip`) are the booked second implementations
//! (`docs/MEGASTRUCTURE_CONNECTION_SURVEY.md` §4 P1/P4/P5). No megastructure
//! implementation ships here. The four r3 ports (PairSsiPort, ProjectionPort,
//! MembershipWitnessPort, TrimClassPort) are joined by the fifth RI1 stage port
//! ([`FluxIntegrationPort`], LP-ADM-RI1D), which closes the port set.
//!
//! # Trait home (the R2 amendment)
//!
//! The survey's P1 wording named `truck-evidence` as the trait home. That was
//! not implementable: `truck123d` names `truck-evidence` only transitively
//! (through `truck-certified`), Rust cannot name a transitive dependency, and
//! the packet forbids a manifest amendment. The traits therefore live here, in
//! a new `truck-certified` module: `truck123d` already depends on
//! `truck-certified` (the recorded CG-BINDING edge), so the funnel can name the
//! ports with NO manifest change, and the future impls land in the same crate
//! as their traits. The evidence-trait convention applies to evidence-algebra
//! abstractions, not to funnel-stage abstractions.
//!
//! # Boundary direction (judgement 1)
//!
//! Every boundary type is an evidence-level abstraction defined in this module.
//! The ports are generic over abstract surface-pair / trace / point / box
//! contracts; they never name `truck123d`'s `Patch`/`VolumeRow` (this crate
//! cannot name them) and never name a `truck-certified` carrier type (the
//! funnel cannot depend on new certified surfaces without a manifest
//! amendment, which this packet does not make). No naked float crosses a port:
//! a port method takes boxes and certified points and returns outward-rounded
//! enclosures or typed refusals.
//!
//! # Static dispatch (judgement 6)
//!
//! Mode selection is process-stable ([`PortMode::from_env`], the material-mode
//! precedent) and dispatch is static: the caller resolves a mode and
//! monomorphizes to the concrete implementation. [`dispatch`] carries the two
//! static arms; no `dyn` sits in a hot path.
//!
//! # H-1
//!
//! The module carries `#![deny(clippy::unwrap_used)]` (the new-vendor-module
//! rule) and adds no module-level `allow`.

use core::fmt;

/// The process environment variable that selects the active port mode.
///
/// Unset, empty, or unrecognized values select [`PortMode::Default`] (the
/// landed funnel machinery), so the funnel behaves identically unless an agent
/// explicitly asks for the alternate arm.
pub const PORT_MODE_ENV: &str = "LOOK_MEGAPORT_MODE";

// ---------------------------------------------------------------------------
// Evidence-level boundary types.
// ---------------------------------------------------------------------------

/// An outward-rounded scalar enclosure `[lo, hi]`, `lo <= hi`.
///
/// The scalar half of the port boundary: a port method never receives or
/// returns a naked `f64` quantity, only the certified enclosure of one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Enclosure {
    lo: f64,
    hi: f64,
}

impl Enclosure {
    /// Builds an enclosure from two finite, ordered bounds; `None` otherwise.
    pub fn new(lo: f64, hi: f64) -> Option<Self> {
        if lo.is_finite() && hi.is_finite() && lo <= hi {
            Some(Enclosure { lo, hi })
        } else {
            None
        }
    }

    /// The exact (degenerate) enclosure of one finite value.
    pub fn exact(value: f64) -> Option<Self> {
        Self::new(value, value)
    }

    /// The degenerate zero enclosure `[0, 0]`.
    pub fn zero() -> Self {
        Enclosure { lo: 0.0, hi: 0.0 }
    }

    /// The lower bound.
    pub fn lo(self) -> f64 {
        self.lo
    }

    /// The upper bound.
    pub fn hi(self) -> f64 {
        self.hi
    }

    /// The enclosure width `hi - lo` (non-negative).
    pub fn width(self) -> f64 {
        self.hi - self.lo
    }

    /// Whether `value` lies inside the closed enclosure.
    pub fn contains(self, value: f64) -> bool {
        self.lo <= value && value <= self.hi
    }

    /// The certified union enclosure (component-wise min/max).
    pub fn hull(self, other: Self) -> Self {
        Enclosure {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
        }
    }
}

/// A certified point in `R^3`.
///
/// The point half of the port boundary: a proven (or sampled certified) point
/// travels as a typed value so a port can never confuse it with a parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point3([f64; 3]);

impl Point3 {
    /// Builds a certified point from three finite coordinates; `None` otherwise.
    pub fn new(coords: [f64; 3]) -> Option<Self> {
        if coords.iter().all(|axis| axis.is_finite()) {
            Some(Point3(coords))
        } else {
            None
        }
    }

    /// The coordinates, in `x, y, z` order.
    pub fn coords(self) -> [f64; 3] {
        self.0
    }

    /// One coordinate by axis (`0 = x`, `1 = y`, `2 = z`), or `None` off-axis.
    pub fn axis(self, index: usize) -> Option<f64> {
        self.0.get(index).copied()
    }
}

/// A certified parameter rectangle: one enclosure per parameter axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParamRect {
    u: Enclosure,
    v: Enclosure,
}

impl ParamRect {
    /// Builds a parameter rectangle from its two axis enclosures.
    pub fn new(u: Enclosure, v: Enclosure) -> Self {
        ParamRect { u, v }
    }

    /// The unit parameter square `[0, 1] x [0, 1]`.
    pub fn unit() -> Self {
        let unit = Enclosure { lo: 0.0, hi: 1.0 };
        ParamRect { u: unit, v: unit }
    }

    /// The `u` axis enclosure.
    pub fn u(self) -> Enclosure {
        self.u
    }

    /// The `v` axis enclosure.
    pub fn v(self) -> Enclosure {
        self.v
    }
}

/// The pair's common parameter box: the source operand's rectangle and the
/// other operand's rectangle (the box half of the port boundary).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PairParameterBox {
    p: ParamRect,
    q: ParamRect,
}

impl PairParameterBox {
    /// Builds a pair parameter box from the two operand rectangles.
    pub fn new(p: ParamRect, q: ParamRect) -> Self {
        PairParameterBox { p, q }
    }

    /// The pair's unit parameter box.
    pub fn unit() -> Self {
        PairParameterBox {
            p: ParamRect::unit(),
            q: ParamRect::unit(),
        }
    }

    /// The source operand's rectangle.
    pub fn p(self) -> ParamRect {
        self.p
    }

    /// The other operand's rectangle.
    pub fn q(self) -> ParamRect {
        self.q
    }
}

// ---------------------------------------------------------------------------
// Abstract stage contracts.
// ---------------------------------------------------------------------------

/// The abstract certified surface-pair contract.
///
/// A port patch is any surface that answers the three outward-rounded interval
/// evaluations the landed funnel machinery consumes. The contract carries no
/// point evaluation: every certificate a port builds is an interval enclosure.
pub trait CertifiedSurface {
    /// The outward-rounded coordinate enclosure of the surface over `u x v`.
    fn range(&self, u: Enclosure, v: Enclosure) -> [Enclosure; 3];
    /// The outward-rounded coordinate enclosure of `dP/du` over `u x v`.
    fn derivative_u(&self, u: Enclosure, v: Enclosure) -> [Enclosure; 3];
    /// The outward-rounded coordinate enclosure of `dP/dv` over `u x v`.
    fn derivative_v(&self, u: Enclosure, v: Enclosure) -> [Enclosure; 3];
}

/// The abstract certified trace contract.
///
/// A per-pair SSI verdict is a statement about two projected contact traces;
/// the port names only their stable identity, closure, and segment count.
pub trait CertifiedTrace {
    /// The trace's stable identity.
    fn identity(&self) -> u64;
    /// Whether the trace's last vertex joins the first.
    fn closed(&self) -> bool;
    /// The number of certified polyline segments.
    fn segment_count(&self) -> usize;
}

// ---------------------------------------------------------------------------
// The typed refusal vocabulary.
// ---------------------------------------------------------------------------

/// The evidence-level refusal vocabulary crossing a port.
///
/// Every variant maps losslessly to a landed funnel refusal code: [`code`](Self::code)
/// is the machine slug and [`from_code`](Self::from_code) is its inverse, so a
/// refusal that crosses a port can be re-typed on the far side without loss.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortRefusal {
    /// The pair's transversality floor could not be certified.
    TransversalityUncertified,
    /// No elimination component excludes zero over the working box.
    NoElimination,
    /// No candidate leaf certified a root; no approximate seed is consumed.
    SeedUnavailable,
    /// The landed projection refused the reduced system.
    ProjectionRefused,
    /// The containment witness could not be certified at the point.
    UncertifiedContainment,
    /// The arc-vs-trim classification could not be certified.
    TrimUncertified,
    /// The submitted input violates a documented port precondition.
    MalformedInput,
    /// The arrangement could not certify the pair's crossing set.
    ArrangementUncertified,
    /// The certified stitcher refused the fragment set.
    StitchRefused,
    /// Coincident support is unsupported (spec §17).
    CoincidentSupportUncertified,
    /// A multi-way junction could not be certified.
    JunctionUncertified,
    /// RI1 §17: upstream does not certify `W > 0`.
    WeightNotPositive,
    /// RI1 §17: the A2 resolved trace-tube topology certificate is unavailable.
    BoundaryTubeTopologyMissing,
    /// RI1 §17: the requested width is below the certified trace-tube floor.
    BoundaryTubeFloorExceedsBudget,
    /// RI1 §17: a nominal trace is not a polynomial or rational arc.
    TraceNotAlgebraic,
    /// RI1 §17: a rational arc denominator is not certified positive.
    RationalArcDenominatorUncertified,
    /// RI1 §17: a rational-arc derivative jet stayed unbounded.
    DerivativeJetUncertified,
    /// RI1 §17: the reciprocal order ceiling was reached.
    SeriesOrderExceeded,
    /// RI1 §17: a subdivision depth ceiling was reached.
    SubdivisionDepthExceeded,
    /// RI1 §17: the precision ceiling was reached.
    PrecisionLimitExceeded,
    /// RI1 §17: the work budget was exhausted.
    WorkBudgetExceeded,
}

impl PortRefusal {
    /// The landed four-port funnel vocabulary, in declaration order (the
    /// MEGAPORT-1 r3 set). The RI1 §17 flux codes follow in [`FLUX_ALL`].
    pub const ALL: [PortRefusal; 11] = [
        PortRefusal::TransversalityUncertified,
        PortRefusal::NoElimination,
        PortRefusal::SeedUnavailable,
        PortRefusal::ProjectionRefused,
        PortRefusal::UncertifiedContainment,
        PortRefusal::TrimUncertified,
        PortRefusal::MalformedInput,
        PortRefusal::ArrangementUncertified,
        PortRefusal::StitchRefused,
        PortRefusal::CoincidentSupportUncertified,
        PortRefusal::JunctionUncertified,
    ];

    /// The RI1 §17 flux-integration refusal codes, in declaration order.
    pub const FLUX_ALL: [PortRefusal; 10] = [
        PortRefusal::WeightNotPositive,
        PortRefusal::BoundaryTubeTopologyMissing,
        PortRefusal::BoundaryTubeFloorExceedsBudget,
        PortRefusal::TraceNotAlgebraic,
        PortRefusal::RationalArcDenominatorUncertified,
        PortRefusal::DerivativeJetUncertified,
        PortRefusal::SeriesOrderExceeded,
        PortRefusal::SubdivisionDepthExceeded,
        PortRefusal::PrecisionLimitExceeded,
        PortRefusal::WorkBudgetExceeded,
    ];

    /// The stable machine slug (the funnel's recorded refusal code).
    pub fn code(self) -> &'static str {
        match self {
            PortRefusal::TransversalityUncertified => "transversality_uncertified",
            PortRefusal::NoElimination => "no_elimination",
            PortRefusal::SeedUnavailable => "seed_unavailable",
            PortRefusal::ProjectionRefused => "projection_refused",
            PortRefusal::UncertifiedContainment => "uncertified_containment",
            PortRefusal::TrimUncertified => "trim_uncertified",
            PortRefusal::MalformedInput => "malformed_input",
            PortRefusal::ArrangementUncertified => "arrangement_uncertified",
            PortRefusal::StitchRefused => "stitch_refused",
            PortRefusal::CoincidentSupportUncertified => "coincident_support_uncertified",
            PortRefusal::JunctionUncertified => "junction_uncertified",
            PortRefusal::WeightNotPositive => "weight_not_positive",
            PortRefusal::BoundaryTubeTopologyMissing => "boundary_tube_topology_missing",
            PortRefusal::BoundaryTubeFloorExceedsBudget => "boundary_tube_floor_exceeds_budget",
            PortRefusal::TraceNotAlgebraic => "trace_not_algebraic",
            PortRefusal::RationalArcDenominatorUncertified => {
                "rational_arc_denominator_uncertified"
            }
            PortRefusal::DerivativeJetUncertified => "derivative_jet_uncertified",
            PortRefusal::SeriesOrderExceeded => "series_order_exceeded",
            PortRefusal::SubdivisionDepthExceeded => "subdivision_depth_exceeded",
            PortRefusal::PrecisionLimitExceeded => "precision_limit_exceeded",
            PortRefusal::WorkBudgetExceeded => "work_budget_exceeded",
        }
    }

    /// The inverse of [`code`](Self::code): the variant carrying `code`, if any.
    ///
    /// Searches the landed four-port vocabulary ([`ALL`](Self::ALL)) and the
    /// RI1 §17 flux codes ([`FLUX_ALL`](Self::FLUX_ALL)).
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .chain(Self::FLUX_ALL)
            .find(|refusal| refusal.code() == code)
    }
}

// ---------------------------------------------------------------------------
// The five stage ports.
// ---------------------------------------------------------------------------

/// The certified verdict of one candidate pair's SSI, with fragment evidence.
///
/// The port-shaped projection of the landed `PairSsiVerdict`: a certified
/// exclusion, a certified transversal fragment (its crossing count and content
/// fingerprint), or the typed refusal naming the unsupported regime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairSsiEvidence {
    /// The pair is certified disjoint: no certified crossing exists.
    Disjoint,
    /// The pair meets transversally; the certified fragment is summarized by
    /// its crossing count and deterministic content fingerprint.
    Transversal {
        /// The number of certified crossings.
        crossings: usize,
        /// The fragment's deterministic content fingerprint.
        fingerprint: u64,
    },
    /// The pair is an unsupported regime; the typed refusal names it.
    Refused(PortRefusal),
}

/// Port (a): the per-pair certified SSI verdict and fragment evidence.
///
/// The 2A/2B census stage. The future CTE-tangency arm is its booked second
/// implementation (MEGAPORT-2-TANGENCY-ARM); the landed funnel's
/// `candidate_pair_verdict` is the default.
pub trait PairSsiPort {
    /// The left projected trace type.
    type Left: CertifiedTrace;
    /// The right projected trace type.
    type Right: CertifiedTrace;

    /// The certified SSI verdict of one candidate trace pair.
    fn candidate_pair_verdict(&self, left: &Self::Left, right: &Self::Right) -> PairSsiEvidence;
}

/// The certified per-pair projection evidence.
///
/// The port-shaped projection of the landed per-leaf reduction: the first
/// certified seed, the elimination component, and the marched trace and
/// fragment counts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProjectionEvidence {
    /// The pair reduced, certified a seed, and marched.
    Projected {
        /// The first certified seed `(u, v, s)` in canonical leaf order.
        seed: Point3,
        /// The elimination component `e` of the first certified leaf.
        elimination: usize,
        /// The marched contact-trace count.
        traces: usize,
        /// The stitched fragment count.
        fragments: usize,
    },
    /// The pair refused at a typed stage.
    Refused(PortRefusal),
}

/// Port (b): pair contact reduction, chart coverage, marched traces, fragments.
///
/// The 2H/2I stage. The future `ssi_trace` arm is its booked second
/// implementation (MEGAPORT-3-SSI-TRACE); the landed funnel's
/// `project_candidate_pair` is the default.
pub trait ProjectionPort {
    /// The patch type the port projects.
    type Patch: CertifiedSurface;
    /// The marching configuration (opaque to the port).
    type Config: Copy;
    /// The seam table (opaque to the port).
    type Seams;

    /// Reduces and projects one candidate patch pair over its leaf boxes.
    ///
    /// The typed refusal is the port-shaped [`PortRefusal`]; the caller's
    /// remedy (a smaller leaf, a different mode) is unchanged.
    fn project_pair(
        &self,
        a: &Self::Patch,
        b: &Self::Patch,
        pair_id: u64,
        pair_box: PairParameterBox,
        leaves: &[PairParameterBox],
        config: Self::Config,
        seams: &Self::Seams,
    ) -> Result<ProjectionEvidence, PortRefusal>;
}

/// One certified containment witness at a certified point.
///
/// The port-shaped projection of the landed membership verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembershipWitness {
    /// The point is certified inside the boundary set.
    Inside,
    /// The point is certified outside the boundary set.
    Outside,
    /// The point's membership could not be certified (the MONO-5 blocker's
    /// evidence-level spelling).
    Indeterminate,
    /// The consult itself refused typed.
    Refused(PortRefusal),
}

/// Port (c): one certified containment witness at a certified point.
///
/// The 2E/MONO-5 stage. The future `kernel::trimclip`-class machinery is its
/// booked second implementation (MONO-5-CERTIFIED-CONTAINMENT); the landed
/// funnel's point classification is the default.
pub trait MembershipWitnessPort {
    /// The boundary set the point is tested against (opaque to the port).
    type Boundary;

    /// The certified containment witness of `point` against `boundary`.
    fn witness_at(&self, point: Point3, boundary: &Self::Boundary) -> MembershipWitness;
}

/// The certified classification of one arc against a closed trim loop.
///
/// The port-shaped projection of the landed consult-stage classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimClass {
    /// The arc lies inside the trim loop.
    Inside,
    /// The arc lies outside the trim loop.
    Outside,
    /// The arc meets the trim loop (a certified crossing).
    OnBoundary,
    /// The classification could not be certified.
    Refused(PortRefusal),
}

/// Port (d): certified point/arc vs trim-loop classification.
///
/// The consult stage. The future `kernel::trimclip` arm is its booked second
/// implementation; the landed funnel's trim consult is the default.
pub trait TrimClassPort {
    /// The arc type being classified (opaque to the port).
    type Arc;
    /// The closed trim loop type (opaque to the port).
    type TrimLoop;

    /// Classifies `arc` against `trim`.
    fn classify(&self, arc: &Self::Arc, trim: &Self::TrimLoop) -> TrimClass;
}

/// The certified flux of one resolved face.
///
/// The port-shaped projection of RI1's `CertifiedFlux`: the outward-rounded
/// enclosure `[φ⁻, φ⁺]` whose width meets the requested budget.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CertifiedFlux {
    enclosure: Enclosure,
}

impl CertifiedFlux {
    /// Builds the certified flux enclosure.
    pub fn new(enclosure: Enclosure) -> Self {
        CertifiedFlux { enclosure }
    }

    /// The certified enclosure.
    pub fn enclosure(self) -> Enclosure {
        self.enclosure
    }
}

/// RI1's `ResolvedFluxUncertified(Φ_best, reason)`: the narrowest complete
/// certified enclosure reached before refusal, plus the typed reason.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedFluxUncertified {
    enclosure: Enclosure,
    reason: PortRefusal,
}

impl ResolvedFluxUncertified {
    /// Builds the refusal with its best certified enclosure and typed reason.
    pub fn new(enclosure: Enclosure, reason: PortRefusal) -> Self {
        ResolvedFluxUncertified { enclosure, reason }
    }

    /// The best certified enclosure reached (`Φ_best`).
    pub fn enclosure(self) -> Enclosure {
        self.enclosure
    }

    /// The typed refusal reason.
    pub fn reason(self) -> PortRefusal {
        self.reason
    }
}

/// Port (e): certified flux integration over one resolved rational face.
///
/// The RI1 stage. The face is the certified resolved rational face, `weights`
/// its weight certificate, `tubes` the certified trace-tube set, and `eta` the
/// requested width budget. The method returns RI1's `CertifiedFlux` or
/// `ResolvedFluxUncertified(Φ_best, reason)`, with the reason drawn from the
/// RI1 §17 codes registered in [`PortRefusal::from_code`]. The port types
/// reuse [`Enclosure`] and [`ParamRect`]; no new interval primitive is
/// introduced. The geometry runs in the funnel (truck123d) with this port as
/// the mirror (the MEGAPORT-1 r3 precedent); the trait names no funnel carrier
/// type and no certified carrier type.
pub trait FluxIntegrationPort {
    /// The certified resolved face (opaque to the port).
    type Face;
    /// The weight certificate (opaque to the port).
    type Weights;
    /// The certified trace-tube set (opaque to the port).
    type Tubes;

    /// Integrates the oriented flux over the resolved face within `eta`.
    fn integrate_face(
        &self,
        face: &Self::Face,
        weights: &Self::Weights,
        tubes: &Self::Tubes,
        eta: Enclosure,
    ) -> Result<CertifiedFlux, ResolvedFluxUncertified>;
}

// ---------------------------------------------------------------------------
// Mode selection and static dispatch.
// ---------------------------------------------------------------------------

/// The process-level port mode (the material-mode precedent).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PortMode {
    /// The landed funnel machinery (the default).
    #[default]
    Default,
    /// The booked alternate arm (a test-only second impl in this packet).
    Alternate,
}

impl PortMode {
    /// Parses a mode slug; unrecognized values are `None`.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "default" | "inline" => Some(PortMode::Default),
            "alternate" | "test" => Some(PortMode::Alternate),
            _ => None,
        }
    }

    /// The stable machine slug.
    pub fn slug(self) -> &'static str {
        match self {
            PortMode::Default => "default",
            PortMode::Alternate => "alternate",
        }
    }

    /// The process-selected mode.
    ///
    /// Reads [`PORT_MODE_ENV`]. Unset, empty, or unrecognized values select
    /// [`PortMode::Default`], so the funnel is unchanged unless an agent
    /// explicitly requests the alternate arm.
    pub fn from_env() -> Self {
        match std::env::var(PORT_MODE_ENV) {
            Ok(raw) => Self::parse(&raw).unwrap_or(PortMode::Default),
            Err(_) => PortMode::Default,
        }
    }
}

/// Static dispatch over the two port modes.
///
/// Both arms are monomorphized closures over the concrete implementation; no
/// `dyn` is introduced. The caller resolves [`PortMode::from_env`] once and
/// passes the two arms, keeping mode selection process-stable.
pub fn dispatch<R>(
    mode: PortMode,
    default: impl FnOnce() -> R,
    alternate: impl FnOnce() -> R,
) -> R {
    match mode {
        PortMode::Default => default(),
        PortMode::Alternate => alternate(),
    }
}

impl fmt::Display for PortMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.slug())
    }
}

impl fmt::Display for PortRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
