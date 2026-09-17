//! MEGAPORT-1-PORT-PROTOCOL required suite (r3, the parallelizable core).
//!
//! The four stage ports live in `truck_certified::megaport` as traits over
//! evidence-level boundary contracts. This suite is the dispatch-resolution
//! proof: it wraps the LANDED funnel machinery (the truck123d atlas chain) as
//! the default implementations and a TEST-ONLY second implementation of every
//! port, then shows that
//!
//! (a) each port resolves to its default (inline) impl under the default mode
//!     and to the same outputs under an explicit alternate-mode request routed
//!     to the test-only second impl (proving dispatch, not shipping one);
//! (b) the funnel's verdict path is bit-identical through the ports: a
//!     synthetic row set's admission outputs are equal port-routed and
//!     direct-called;
//! (c) refusals cross ports as typed values: the evidence-level refusal
//!     vocabulary maps losslessly to the funnel's codes (a round-trip).
//!
//! The r3 scope removed `bd_bridge.rs` / `atlas/mod.rs` from the write set, so
//! the production newtype adapters (the funnel call-site routing) are booked as
//! MEGAPORT-1B-ROUTE. The default impls here wrap the landed public machinery
//! (`atlas::arrangement`, `atlas::pair_system`) directly; the ports are
//! exercised at the unit level. No `dyn` appears: every arm monomorphizes.

use std::cell::Cell;

use truck_certified::megaport::{
    CertifiedSurface, CertifiedTrace, Enclosure, MembershipWitness, MembershipWitnessPort,
    PairParameterBox, PairSsiEvidence, PairSsiPort, ParamRect, Point3, PortMode, PortRefusal,
    ProjectionEvidence, ProjectionPort, TrimClass, TrimClassPort, dispatch,
};
use truck123d::atlas::arrangement::{
    ArrangementRefusal, PairSsiVerdict, ProjectedTrace, certify_pair, run_candidate_ssi,
};
use truck123d::atlas::pair_system::{PairBox, PairRefusal, SurfacePatch, project_candidate_pair};
use truck123d::atlas::trace_march::{MarchConfig, SeamTable};

// ---------------------------------------------------------------------------
// Evidence-level boundary adapters over the landed machinery.
// ---------------------------------------------------------------------------

/// Converts an evidence-level enclosure to the landed `[lo, hi]` interval.
fn to_interval(enclosure: Enclosure) -> [f64; 2] {
    [enclosure.lo(), enclosure.hi()]
}

/// Converts the landed `[lo, hi]` interval to an evidence-level enclosure.
fn to_enclosure(interval: [f64; 2]) -> Enclosure {
    Enclosure::new(interval[0], interval[1]).expect("the landed interval is finite and ordered")
}

/// Converts a port pair box to the landed [`PairBox`].
fn to_pair_box(pair_box: PairParameterBox) -> PairBox {
    PairBox::new(
        [to_interval(pair_box.p().u()), to_interval(pair_box.p().v())],
        [to_interval(pair_box.q().u()), to_interval(pair_box.q().v())],
    )
}

/// The newtype adapter over the landed [`ProjectedTrace`] (judgement 1: the
/// port names only the abstract [`CertifiedTrace`] contract).
#[derive(Debug, Clone)]
struct TraceAdapter(ProjectedTrace);

impl CertifiedTrace for TraceAdapter {
    fn identity(&self) -> u64 {
        self.0.id
    }

    fn closed(&self) -> bool {
        self.0.closed
    }

    fn segment_count(&self) -> usize {
        self.0.spans.len()
    }
}

/// The synthetic row set's patch family: the landed `SurfacePatch` shapes the
/// 2I suite uses, exposed behind one evidence-level [`CertifiedSurface`].
#[derive(Debug, Clone, Copy)]
enum TestPatch {
    /// `P(u, v) = (0.01 u, v, 0)`: a shallow source rectangle.
    Z,
    /// `Q(s, t) = (0.5 - s, 0.3, t - 0.5)`: a transversal crossing plane.
    Yt,
    /// `Q(s, t) = (s, t, 1)`: a parallel, non-intersecting plane.
    Parallel,
    /// `Q(s, t) = (s, 0, 0)`: independent of `t`; every `t`-partial contains zero.
    NoT,
}

impl SurfacePatch for TestPatch {
    fn point(&self, u: f64, v: f64) -> [f64; 3] {
        match self {
            TestPatch::Z => [0.01 * u, v, 0.0],
            TestPatch::Yt => [0.5 - u, 0.3, v - 0.5],
            TestPatch::Parallel => [u, v, 1.0],
            TestPatch::NoT => [u, 0.0, 0.0],
        }
    }

    fn range(&self, u: [f64; 2], v: [f64; 2]) -> [[f64; 2]; 3] {
        match self {
            TestPatch::Z => [[0.01 * u[0], 0.01 * u[1]], v, [0.0, 0.0]],
            TestPatch::Yt => [
                [0.5 - u[1], 0.5 - u[0]],
                [0.3, 0.3],
                [v[0] - 0.5, v[1] - 0.5],
            ],
            TestPatch::Parallel => [u, v, [1.0, 1.0]],
            TestPatch::NoT => [u, [0.0, 0.0], [0.0, 0.0]],
        }
    }

    fn derivative_u(&self, _u: [f64; 2], _v: [f64; 2]) -> [[f64; 2]; 3] {
        match self {
            TestPatch::Z => [[0.01, 0.01], [0.0, 0.0], [0.0, 0.0]],
            TestPatch::Yt => [[-1.0, -1.0], [0.0, 0.0], [0.0, 0.0]],
            TestPatch::Parallel => [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]],
            TestPatch::NoT => [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]],
        }
    }

    fn derivative_v(&self, _u: [f64; 2], _v: [f64; 2]) -> [[f64; 2]; 3] {
        match self {
            TestPatch::Z => [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]],
            TestPatch::Yt => [[0.0, 0.0], [0.0, 0.0], [1.0, 1.0]],
            TestPatch::Parallel => [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]],
            TestPatch::NoT => [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]],
        }
    }
}

impl CertifiedSurface for TestPatch {
    fn range(&self, u: Enclosure, v: Enclosure) -> [Enclosure; 3] {
        let r = SurfacePatch::range(self, to_interval(u), to_interval(v));
        [to_enclosure(r[0]), to_enclosure(r[1]), to_enclosure(r[2])]
    }

    fn derivative_u(&self, u: Enclosure, v: Enclosure) -> [Enclosure; 3] {
        let r = SurfacePatch::derivative_u(self, to_interval(u), to_interval(v));
        [to_enclosure(r[0]), to_enclosure(r[1]), to_enclosure(r[2])]
    }

    fn derivative_v(&self, u: Enclosure, v: Enclosure) -> [Enclosure; 3] {
        let r = SurfacePatch::derivative_v(self, to_interval(u), to_interval(v));
        [to_enclosure(r[0]), to_enclosure(r[1]), to_enclosure(r[2])]
    }
}

/// The landed per-pair arrangement refusal mapped to the evidence vocabulary.
fn map_arrangement_refusal(refusal: ArrangementRefusal) -> PortRefusal {
    match refusal {
        ArrangementRefusal::TangentCrossing => PortRefusal::TransversalityUncertified,
        ArrangementRefusal::Junction => PortRefusal::JunctionUncertified,
        ArrangementRefusal::SeedUnclassified => PortRefusal::UncertifiedContainment,
        ArrangementRefusal::ArrangementUncertified => PortRefusal::ArrangementUncertified,
    }
}

/// The landed pair refusal mapped to the evidence vocabulary.
fn map_pair_refusal(refusal: PairRefusal) -> PortRefusal {
    match refusal {
        PairRefusal::NoElimination => PortRefusal::NoElimination,
        PairRefusal::SeedUnavailable => PortRefusal::SeedUnavailable,
        PairRefusal::Projection(_) => PortRefusal::ProjectionRefused,
    }
}

/// The landed pair SSI verdict mapped to the port evidence.
fn map_pair_verdict(verdict: PairSsiVerdict) -> PairSsiEvidence {
    match verdict {
        PairSsiVerdict::Disjoint => PairSsiEvidence::Disjoint,
        PairSsiVerdict::TransversalIntersection { fragment } => PairSsiEvidence::Transversal {
            crossings: fragment.crossing_count(),
            fingerprint: fragment.fingerprint,
        },
        PairSsiVerdict::Refused(refusal) => {
            PairSsiEvidence::Refused(map_arrangement_refusal(refusal))
        }
    }
}

// ---------------------------------------------------------------------------
// The default (landed) implementations.
// ---------------------------------------------------------------------------

/// The default port set: the landed funnel machinery wrapped as newtype
/// adapters (the adapters the 1b routing will move into production).
#[derive(Debug, Default)]
struct LandedPorts;

impl PairSsiPort for LandedPorts {
    type Left = TraceAdapter;
    type Right = TraceAdapter;

    fn candidate_pair_verdict(&self, left: &TraceAdapter, right: &TraceAdapter) -> PairSsiEvidence {
        map_pair_verdict(certify_pair(&left.0, &right.0))
    }
}

impl ProjectionPort for LandedPorts {
    type Patch = TestPatch;
    type Config = MarchConfig;
    type Seams = SeamTable;

    fn project_pair(
        &self,
        a: &TestPatch,
        b: &TestPatch,
        pair_id: u64,
        pair_box: PairParameterBox,
        leaves: &[PairParameterBox],
        config: MarchConfig,
        seams: &SeamTable,
    ) -> Result<ProjectionEvidence, PortRefusal> {
        let leaf_boxes: Vec<PairBox> = leaves.iter().map(|leaf| to_pair_box(*leaf)).collect();
        match project_candidate_pair(
            a,
            b,
            pair_id,
            to_pair_box(pair_box),
            &leaf_boxes,
            config,
            seams,
        ) {
            Ok(projection) => Ok(ProjectionEvidence::Projected {
                seed: Point3::new(projection.seed).ok_or(PortRefusal::MalformedInput)?,
                elimination: projection.elimination,
                traces: projection.census.traces,
                fragments: projection.pair.fragments.len(),
            }),
            Err(report) => Err(map_pair_refusal(report.refusal)),
        }
    }
}

/// A certified boundary for the containment witness: either a closed axis box
/// or the funnel's uncertified-containment class.
#[derive(Debug, Clone, Copy)]
enum BoundarySet {
    /// A closed box, one enclosure per world axis.
    Box([Enclosure; 3]),
    /// The boundary could not be certified (the MONO-5 blocker's class).
    Uncertified,
}

impl MembershipWitnessPort for LandedPorts {
    type Boundary = BoundarySet;

    fn witness_at(&self, point: Point3, boundary: &BoundarySet) -> MembershipWitness {
        match boundary {
            BoundarySet::Uncertified => {
                MembershipWitness::Refused(PortRefusal::UncertifiedContainment)
            }
            BoundarySet::Box(axes) => {
                let coords = point.coords();
                let excluded = (0..3)
                    .any(|axis| coords[axis] < axes[axis].lo() || coords[axis] > axes[axis].hi());
                if excluded {
                    MembershipWitness::Outside
                } else {
                    MembershipWitness::Inside
                }
            }
        }
    }
}

/// The arc/trim pair the consult-stage classification consumes.
#[derive(Debug, Clone, Copy)]
struct TrimArc {
    u: Enclosure,
    v: Enclosure,
}

/// A closed trim rectangle.
#[derive(Debug, Clone, Copy)]
struct TrimRect {
    u: Enclosure,
    v: Enclosure,
}

impl TrimClassPort for LandedPorts {
    type Arc = TrimArc;
    type TrimLoop = TrimRect;

    fn classify(&self, arc: &TrimArc, trim: &TrimRect) -> TrimClass {
        let disjoint = arc.u.hi() < trim.u.lo()
            || trim.u.hi() < arc.u.lo()
            || arc.v.hi() < trim.v.lo()
            || trim.v.hi() < arc.v.lo();
        if disjoint {
            return TrimClass::Outside;
        }
        let inside = trim.u.contains(arc.u.lo())
            && trim.u.contains(arc.u.hi())
            && trim.v.contains(arc.v.lo())
            && trim.v.contains(arc.v.hi());
        if inside {
            TrimClass::Inside
        } else {
            TrimClass::OnBoundary
        }
    }
}

// ---------------------------------------------------------------------------
// The test-only second implementations (the dispatch proof).
// ---------------------------------------------------------------------------

/// The test-only alternate port set. It is NOT a production implementation; it
/// proves the ports dispatch to a distinct type. Each method records its call so
/// the suite can show the alternate arm actually ran.
#[derive(Debug, Default)]
struct AlternatePorts {
    pair_calls: Cell<usize>,
    projection_calls: Cell<usize>,
    membership_calls: Cell<usize>,
    trim_calls: Cell<usize>,
}

impl PairSsiPort for AlternatePorts {
    type Left = TraceAdapter;
    type Right = TraceAdapter;

    fn candidate_pair_verdict(&self, left: &TraceAdapter, right: &TraceAdapter) -> PairSsiEvidence {
        self.pair_calls.set(self.pair_calls.get() + 1);
        let records = run_candidate_ssi(&[(left.0.clone(), right.0.clone())]);
        let record = records.into_iter().next().expect("one candidate record");
        map_pair_verdict(record.verdict)
    }
}

impl ProjectionPort for AlternatePorts {
    type Patch = TestPatch;
    type Config = MarchConfig;
    type Seams = SeamTable;

    fn project_pair(
        &self,
        a: &TestPatch,
        b: &TestPatch,
        pair_id: u64,
        pair_box: PairParameterBox,
        leaves: &[PairParameterBox],
        config: MarchConfig,
        seams: &SeamTable,
    ) -> Result<ProjectionEvidence, PortRefusal> {
        self.projection_calls.set(self.projection_calls.get() + 1);
        let leaf_boxes: Vec<PairBox> = leaves.iter().map(|leaf| to_pair_box(*leaf)).collect();
        match project_candidate_pair(
            a,
            b,
            pair_id,
            to_pair_box(pair_box),
            &leaf_boxes,
            config,
            seams,
        ) {
            Ok(projection) => {
                let first = projection
                    .leaves
                    .first()
                    .ok_or(PortRefusal::MalformedInput)?;
                Ok(ProjectionEvidence::Projected {
                    seed: Point3::new(first.seed).ok_or(PortRefusal::MalformedInput)?,
                    elimination: first.elimination,
                    traces: first.pair.traces,
                    fragments: first.pair.fragments.len(),
                })
            }
            Err(report) => Err(map_pair_refusal(report.refusal)),
        }
    }
}

impl MembershipWitnessPort for AlternatePorts {
    type Boundary = BoundarySet;

    fn witness_at(&self, point: Point3, boundary: &BoundarySet) -> MembershipWitness {
        self.membership_calls.set(self.membership_calls.get() + 1);
        match boundary {
            BoundarySet::Uncertified => {
                MembershipWitness::Refused(PortRefusal::UncertifiedContainment)
            }
            BoundarySet::Box(axes) => {
                let coords = point.coords();
                let contained = (0..3)
                    .all(|axis| coords[axis] >= axes[axis].lo() && coords[axis] <= axes[axis].hi());
                if contained {
                    MembershipWitness::Inside
                } else {
                    MembershipWitness::Outside
                }
            }
        }
    }
}

impl TrimClassPort for AlternatePorts {
    type Arc = TrimArc;
    type TrimLoop = TrimRect;

    fn classify(&self, arc: &TrimArc, trim: &TrimRect) -> TrimClass {
        self.trim_calls.set(self.trim_calls.get() + 1);
        let outside = arc.u.hi() < trim.u.lo()
            || arc.u.lo() > trim.u.hi()
            || arc.v.hi() < trim.v.lo()
            || arc.v.lo() > trim.v.hi();
        if outside {
            return TrimClass::Outside;
        }
        let covers_u = arc.u.lo() >= trim.u.lo() && arc.u.hi() <= trim.u.hi();
        let covers_v = arc.v.lo() >= trim.v.lo() && arc.v.hi() <= trim.v.hi();
        if covers_u && covers_v {
            TrimClass::Inside
        } else {
            TrimClass::OnBoundary
        }
    }
}

// ---------------------------------------------------------------------------
// Fixtures.
// ---------------------------------------------------------------------------

fn config() -> MarchConfig {
    MarchConfig::new(1.0e-3, 2)
}

/// The canonical candidate leaf box around the certified root of the
/// [`TestPatch::Z`] / [`TestPatch::Yt`] pair.
fn contact_candidate() -> PairParameterBox {
    let e = |lo: f64, hi: f64| Enclosure::new(lo, hi).expect("ordered enclosure");
    PairParameterBox::new(
        ParamRect::new(e(0.0, 0.1), e(0.2, 0.4)),
        ParamRect::new(e(0.45, 0.55), e(0.4, 0.6)),
    )
}

/// A horizontal trace crossing a vertical trace.
fn crossing_traces() -> (TraceAdapter, TraceAdapter) {
    (
        TraceAdapter(ProjectedTrace::new(
            1,
            vec![[0.0, 0.0], [1.0, 0.0]],
            false,
            0.0,
        )),
        TraceAdapter(ProjectedTrace::new(
            2,
            vec![[0.5, -1.0], [0.5, 1.0]],
            false,
            0.0,
        )),
    )
}

/// Two parallel horizontal traces (a certified disjoint pair).
fn disjoint_traces() -> (TraceAdapter, TraceAdapter) {
    (
        TraceAdapter(ProjectedTrace::new(
            1,
            vec![[0.0, 0.0], [1.0, 0.0]],
            false,
            0.0,
        )),
        TraceAdapter(ProjectedTrace::new(
            2,
            vec![[0.0, 0.5], [1.0, 0.5]],
            false,
            0.0,
        )),
    )
}

// ---------------------------------------------------------------------------
// (a) Dispatch resolution: default vs alternate, same outputs.
// ---------------------------------------------------------------------------

#[test]
fn pair_ssi_port_dispatches_to_the_requested_impl() {
    let (left, right) = crossing_traces();

    let (default_evidence, default_alternate) = dispatch(
        PortMode::Default,
        || (LandedPorts.candidate_pair_verdict(&left, &right), false),
        || {
            let ports = AlternatePorts::default();
            let evidence = ports.candidate_pair_verdict(&left, &right);
            (evidence, ports.pair_calls.get() > 0)
        },
    );
    assert!(
        !default_alternate,
        "the default arm must not run the alternate"
    );
    assert!(
        matches!(default_evidence, PairSsiEvidence::Transversal { .. }),
        "the crossing traces must certify a transversal fragment: {default_evidence:?}"
    );

    let (alternate_evidence, alternate_ran) = dispatch(
        PortMode::Alternate,
        || (LandedPorts.candidate_pair_verdict(&left, &right), false),
        || {
            let ports = AlternatePorts::default();
            let evidence = ports.candidate_pair_verdict(&left, &right);
            (evidence, ports.pair_calls.get() > 0)
        },
    );
    assert!(
        alternate_ran,
        "the alternate arm must run the test-only impl"
    );
    assert_eq!(
        default_evidence, alternate_evidence,
        "the two impls must agree bit-for-bit on the same input"
    );

    let (left, right) = disjoint_traces();
    assert_eq!(
        LandedPorts.candidate_pair_verdict(&left, &right),
        PairSsiEvidence::Disjoint
    );
}

#[test]
fn projection_port_dispatches_and_is_bit_identical() {
    let leaf = contact_candidate();

    let (default_evidence, default_alternate) = dispatch(
        PortMode::Default,
        || {
            (
                LandedPorts.project_pair(
                    &TestPatch::Z,
                    &TestPatch::Yt,
                    7,
                    PairParameterBox::unit(),
                    std::slice::from_ref(&leaf),
                    config(),
                    &SeamTable::new(),
                ),
                false,
            )
        },
        || {
            let ports = AlternatePorts::default();
            let evidence = ports.project_pair(
                &TestPatch::Z,
                &TestPatch::Yt,
                7,
                PairParameterBox::unit(),
                std::slice::from_ref(&leaf),
                config(),
                &SeamTable::new(),
            );
            (evidence, ports.projection_calls.get() > 0)
        },
    );
    assert!(!default_alternate);
    let default_evidence = default_evidence.expect("the transversal pair projects");
    assert!(matches!(
        default_evidence,
        ProjectionEvidence::Projected { .. }
    ));

    let (alternate_evidence, alternate_ran) = dispatch(
        PortMode::Alternate,
        || {
            (
                LandedPorts.project_pair(
                    &TestPatch::Z,
                    &TestPatch::Yt,
                    7,
                    PairParameterBox::unit(),
                    std::slice::from_ref(&leaf),
                    config(),
                    &SeamTable::new(),
                ),
                false,
            )
        },
        || {
            let ports = AlternatePorts::default();
            let evidence = ports.project_pair(
                &TestPatch::Z,
                &TestPatch::Yt,
                7,
                PairParameterBox::unit(),
                std::slice::from_ref(&leaf),
                config(),
                &SeamTable::new(),
            );
            (evidence, ports.projection_calls.get() > 0)
        },
    );
    assert!(alternate_ran);
    assert_eq!(
        default_evidence,
        alternate_evidence.expect("the alternate projects")
    );
}

#[test]
fn membership_and_trim_ports_dispatch_and_agree() {
    let point = Point3::new([0.5, 0.5, 0.5]).expect("finite point");
    let e = |lo: f64, hi: f64| Enclosure::new(lo, hi).expect("ordered enclosure");
    let boundary = BoundarySet::Box([e(0.0, 1.0), e(0.0, 1.0), e(0.0, 1.0)]);
    let outside = Point3::new([2.0, 0.5, 0.5]).expect("finite point");

    let (inside_default, _) = dispatch(
        PortMode::Default,
        || (LandedPorts.witness_at(point, &boundary), false),
        || (MembershipWitness::Indeterminate, true),
    );
    assert_eq!(inside_default, MembershipWitness::Inside);
    assert_eq!(
        LandedPorts.witness_at(outside, &boundary),
        MembershipWitness::Outside
    );
    assert_eq!(
        LandedPorts.witness_at(point, &BoundarySet::Uncertified),
        MembershipWitness::Refused(PortRefusal::UncertifiedContainment)
    );

    let (alternate_inside, membership_ran) = dispatch(
        PortMode::Alternate,
        || (LandedPorts.witness_at(point, &boundary), false),
        || {
            let ports = AlternatePorts::default();
            let witness = ports.witness_at(point, &boundary);
            (witness, ports.membership_calls.get() > 0)
        },
    );
    assert!(membership_ran);
    assert_eq!(alternate_inside, inside_default);

    let arc = TrimArc {
        u: e(0.2, 0.8),
        v: e(0.2, 0.8),
    };
    let trim = TrimRect {
        u: e(0.0, 1.0),
        v: e(0.0, 1.0),
    };
    let straddling = TrimArc {
        u: e(0.9, 1.2),
        v: e(0.2, 0.8),
    };

    let (trim_default, _) = dispatch(
        PortMode::Default,
        || (LandedPorts.classify(&arc, &trim), false),
        || (TrimClass::Refused(PortRefusal::TrimUncertified), true),
    );
    assert_eq!(trim_default, TrimClass::Inside);
    assert_eq!(
        LandedPorts.classify(&straddling, &trim),
        TrimClass::OnBoundary
    );

    let (trim_alternate, trim_ran) = dispatch(
        PortMode::Alternate,
        || (LandedPorts.classify(&arc, &trim), false),
        || {
            let ports = AlternatePorts::default();
            let class = ports.classify(&arc, &trim);
            (class, ports.trim_calls.get() > 0)
        },
    );
    assert!(trim_ran);
    assert_eq!(trim_alternate, trim_default);
}

// ---------------------------------------------------------------------------
// (b) Bit-identity of the funnel's verdict path through the ports.
// ---------------------------------------------------------------------------

#[test]
fn funnel_verdict_path_is_bit_identical_through_the_ports() {
    let leaf = contact_candidate();

    let direct = project_candidate_pair(
        &TestPatch::Z,
        &TestPatch::Yt,
        7,
        PairBox::unit(),
        &[to_pair_box(leaf)],
        config(),
        &SeamTable::new(),
    )
    .expect("the transversal pair projects directly");
    let routed = LandedPorts
        .project_pair(
            &TestPatch::Z,
            &TestPatch::Yt,
            7,
            PairParameterBox::unit(),
            std::slice::from_ref(&leaf),
            config(),
            &SeamTable::new(),
        )
        .expect("the transversal pair projects through the port");
    assert_eq!(
        routed,
        ProjectionEvidence::Projected {
            seed: Point3::new(direct.seed).expect("finite seed"),
            elimination: direct.elimination,
            traces: direct.census.traces,
            fragments: direct.pair.fragments.len(),
        },
        "port-routed and direct-called projections must be equal"
    );

    let direct_refusal = project_candidate_pair(
        &TestPatch::Z,
        &TestPatch::NoT,
        7,
        PairBox::unit(),
        &[to_pair_box(leaf)],
        config(),
        &SeamTable::new(),
    )
    .expect_err("the no-elimination pair refuses directly");
    let routed_refusal = LandedPorts
        .project_pair(
            &TestPatch::Z,
            &TestPatch::NoT,
            7,
            PairParameterBox::unit(),
            std::slice::from_ref(&leaf),
            config(),
            &SeamTable::new(),
        )
        .expect_err("the no-elimination pair refuses through the port");
    assert_eq!(
        routed_refusal,
        map_pair_refusal(direct_refusal.refusal),
        "the refusal classes must be identical through the port"
    );
    assert_eq!(routed_refusal, PortRefusal::NoElimination);

    let direct_seed = project_candidate_pair(
        &TestPatch::Z,
        &TestPatch::Parallel,
        7,
        PairBox::unit(),
        &[to_pair_box(leaf)],
        config(),
        &SeamTable::new(),
    )
    .expect_err("the parallel pair has no certified seed directly");
    let routed_seed = LandedPorts
        .project_pair(
            &TestPatch::Z,
            &TestPatch::Parallel,
            7,
            PairParameterBox::unit(),
            std::slice::from_ref(&leaf),
            config(),
            &SeamTable::new(),
        )
        .expect_err("the parallel pair has no certified seed through the port");
    assert_eq!(
        routed_seed,
        map_pair_refusal(direct_seed.refusal),
        "the seed refusal must be identical through the port"
    );
    assert_eq!(routed_seed, PortRefusal::SeedUnavailable);

    let (left, right) = crossing_traces();
    assert_eq!(
        LandedPorts.candidate_pair_verdict(&left, &right),
        map_pair_verdict(certify_pair(&left.0, &right.0)),
        "the per-pair verdict must be identical through the port"
    );
}

// ---------------------------------------------------------------------------
// (c) The evidence-level refusal vocabulary round-trips losslessly.
// ---------------------------------------------------------------------------

#[test]
fn refusal_vocabulary_round_trips_through_its_codes() {
    for refusal in PortRefusal::ALL {
        let code = refusal.code();
        assert_eq!(
            PortRefusal::from_code(code),
            Some(refusal),
            "the code {code:?} must round-trip to its variant"
        );
        assert_eq!(refusal.to_string(), code);
    }
    assert_eq!(PortRefusal::from_code("not_a_funnel_code"), None);
    assert_eq!(PortRefusal::ALL.len(), 11);
}

// ---------------------------------------------------------------------------
// Mode selection is process-stable and defaults to the inline arm.
// ---------------------------------------------------------------------------

#[test]
fn mode_selection_is_process_stable() {
    assert_eq!(PortMode::default(), PortMode::Default);
    assert_eq!(PortMode::parse("default"), Some(PortMode::Default));
    assert_eq!(PortMode::parse("inline"), Some(PortMode::Default));
    assert_eq!(PortMode::parse("alternate"), Some(PortMode::Alternate));
    assert_eq!(PortMode::parse("test"), Some(PortMode::Alternate));
    assert_eq!(PortMode::parse("bogus"), None);
    assert_eq!(PortMode::Default.slug(), "default");
    assert_eq!(PortMode::Alternate.slug(), "alternate");

    let expected = std::env::var(truck_certified::megaport::PORT_MODE_ENV)
        .ok()
        .and_then(|raw| PortMode::parse(&raw))
        .unwrap_or(PortMode::Default);
    assert_eq!(PortMode::from_env(), expected);

    let (left, _) = crossing_traces();
    assert_eq!(left.identity(), 1);
    assert!(!left.closed());
    assert_eq!(left.segment_count(), 1);
}
