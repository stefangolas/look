#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R2-R6: the n-ary Boolean realization core (`loop/assembly/realize.yaml`).
//!
//! RZ-12 pre-declares the seam types and the honest `NotBuilt` stage stubs so
//! Wave 2 lanes (RZ-30, RZ-40) write only their own files. Every stage body is
//! an `Err(Cause)` naming its map link (ORCHESTRATOR section 9.4): no `todo!()`,
//! no panic. The stages are chained by [`realize_nary`], the composed entry the
//! map names as the R2-R6 caller.
//!
//! RZ-29 WIDENS THE SEAM: the R2-R6 types no longer carry a lone `u64` witness.
//! Each type now carries the geometry its contract names, crossing the crate
//! seam BY VALUE (no borrow of a producer's interior):
//!
//! * [`LeafSolid`] (R1's output) carries the identity digest *and* the
//!   [`LeafBoundary`] R1 authored - the vertices and face loops R2's broadphase
//!   and R3's split consume.
//! * [`Contacts`] (R2's output) carries the broadphase-overlapping face pairs,
//!   each with its certified [`RegularChart`] trace set or its typed
//!   [`PairOutcome`] unresolved/refused exhaustiveness tier. The
//!   [`RegularChart`] certificate fields are exactly the adjudicated
//!   regular-chart object (`loop/results/THEORY-ADJUDICATION-1.md` P2.1, P4.1):
//!   transverse projection, Jacobian interval, existence-uniqueness witness,
//!   boundary incidences.
//! * [`Realized`] (R6's output) carries the assembled solid boundary and the
//!   face provenance rows, still producer-only.
//!
//! Every constructor is producer-only: the stage that owns the type is its only
//! minter (R1 for `LeafSolid`, R2 for `Contacts`, R6 for `Realized`). The value
//! constructors are `#[doc(hidden)]` because R1 and the R2/R6 stages do not
//! share a crate; the incidence audit inside [`LeafBoundary`] is the guard that
//! a caller cannot forge a closed, consistently oriented leaf from raw geometry
//! (see RZ-29's RESULT for the recorded cross-crate privacy finding).

use std::collections::HashMap;

use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};

use super::boolfn::BoolFn;
use super::contact::nary_contact;
use super::nassemble::nary_assemble;
use super::nclassify::nary_classify;
use super::nsplit::nary_split;
use super::select::nary_select;
// INTEGRATION AMENDMENT (orchestrator, 2026-10-15, recorded in STATE): the
// R5 seam types are RZ-23's real definitions in the select module; the
// RZ-12 skeleton witnesses were duplicates and are deleted. Re-exported
// here so the stage files' use-super-nary type paths resolve unchanged.
pub use super::select::{Fragments, Selected, Signatures};

/// The honest `NotBuilt` cause of an unbuilt stage (RZ-12 skeleton). The map
/// link that owns the input class rides `evidence.residual`; the backing is
/// `NotBuilt` - no claim about the object (E-R1/E-R3). The section 6.3
/// `NotBuilt{link}` kind lands with RZ-10b, so the local `RefusalKind::Budget`
/// slot carries a value here while the real class fact is `Backing::NotBuilt`.
pub(crate) fn not_built(link: &'static str) -> Cause {
    Cause::Local {
        backing: Backing::NotBuilt,
        kind: RefusalKind::Budget,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(link.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

// ---------------------------------------------------------------------------
// R1's output: the built leaf, carrying its certified boundary geometry.
// ---------------------------------------------------------------------------

/// The carrier class of one authored boundary edge, as data R2/R3 can read
/// without naming R1's interior types. Identity is the edge object; this class
/// is only its carrier kind (kept as data; RZ-40 classifies the rational/conic
/// fallbacks later).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarrierClass {
    /// A straight segment (`Line`).
    Line,
    /// A circle/arc of a revolve (a meridian or a ring).
    Circle,
    /// A conic section carried by recorded rational data.
    Conic,
    /// An interpolating-spline profile edge (rational-fallback carrier data).
    Spline,
}

/// One certified boundary face of a leaf: its outward-ordered vertex loop and
/// the carrier class of each loop edge (edge `i` runs from `loop_[i]` to
/// `loop_[i + 1]`). Two faces that share an authored edge share its vertices;
/// identity is by vertex index (D7), never a coordinate tolerance.
#[derive(Clone, Debug, PartialEq)]
pub struct LeafFace {
    loop_: Vec<usize>,
    carriers: Vec<CarrierClass>,
}

impl LeafFace {
    /// The certified face loop: vertex indices into the boundary's vertex list.
    pub fn loop_(&self) -> &[usize] {
        &self.loop_
    }

    /// The carrier class of each loop edge, in loop order.
    pub fn carriers(&self) -> &[CarrierClass] {
        &self.carriers
    }

    /// The number of loop half-edges.
    pub fn len(&self) -> usize {
        self.loop_.len()
    }

    /// Whether the face has no half-edges (never true for a minted boundary).
    pub fn is_empty(&self) -> bool {
        self.loop_.is_empty()
    }
}

/// The certified boundary geometry of one built leaf (R1's authored `K`,
/// carried across the crate seam by value). The vertices and authored face
/// loops are what R2's broadphase and R3's split consume; the digest on
/// [`LeafSolid`] remains the identity, and this is the geometry that identity
/// names.
///
/// Fields are private and the only constructor is [`LeafBoundary::from_parts`],
/// which runs the incidence audit: a caller cannot mint an open or
/// inconsistently oriented boundary.
#[derive(Clone, Debug, PartialEq)]
pub struct LeafBoundary {
    vertices: Vec<[f64; 3]>,
    faces: Vec<LeafFace>,
}

impl LeafBoundary {
    /// The producer-only constructor (R1 `build_leaf`, from its authored `K`).
    ///
    /// `faces` are `(vertex loop, carrier of each loop edge)` pairs. The
    /// incidence audit runs here: every loop has at least three distinct-index
    /// half-edges in range, the carrier list aligns with the loop, and every
    /// undirected edge is used exactly twice - once in each direction. Any
    /// failure returns `None`: a forged open or wrongly-oriented boundary
    /// cannot be minted.
    #[doc(hidden)]
    pub fn from_parts(
        vertices: Vec<[f64; 3]>,
        faces: Vec<(Vec<usize>, Vec<CarrierClass>)>,
    ) -> Option<Self> {
        let mut boundary = LeafBoundary {
            vertices,
            faces: Vec::new(),
        };
        for (loop_, carriers) in faces {
            if loop_.len() < 3 || carriers.len() != loop_.len() {
                return None;
            }
            for &vertex in &loop_ {
                if vertex >= boundary.vertices.len() {
                    return None;
                }
            }
            boundary.faces.push(LeafFace { loop_, carriers });
        }
        if boundary.faces.is_empty() || !boundary.audit() {
            return None;
        }
        Some(boundary)
    }

    /// The boundary vertices (part-local frame; the placement is folded in by
    /// R1 before the boundary is minted).
    pub fn vertices(&self) -> &[[f64; 3]] {
        &self.vertices
    }

    /// The authored boundary faces.
    pub fn faces(&self) -> &[LeafFace] {
        &self.faces
    }

    /// The inclusive axis-aligned bounding box of one face, for R2's
    /// broadphase. `None` for an out-of-range face index.
    pub fn face_bbox(&self, index: usize) -> Option<[[f64; 3]; 2]> {
        let face = self.faces.get(index)?;
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for &vertex in &face.loop_ {
            let point = self.vertices.get(vertex)?;
            for ((lo_axis, hi_axis), &coordinate) in
                lo.iter_mut().zip(hi.iter_mut()).zip(point.iter())
            {
                *lo_axis = (*lo_axis).min(coordinate);
                *hi_axis = (*hi_axis).max(coordinate);
            }
        }
        Some([lo, hi])
    }

    /// The boundary-closure / orientation incidence audit: every undirected
    /// edge is used exactly twice and exactly once in each direction.
    fn audit(&self) -> bool {
        let mut uses: HashMap<(usize, usize), (u32, u32)> = HashMap::new();
        for face in &self.faces {
            let n = face.loop_.len();
            for i in 0..n {
                let (Some(&a), Some(&b)) = (face.loop_.get(i), face.loop_.get((i + 1) % n)) else {
                    return false;
                };
                if a == b {
                    return false;
                }
                let (key, forward) = if a <= b {
                    ((a, b), true)
                } else {
                    ((b, a), false)
                };
                let entry = uses.entry(key).or_insert((0, 0));
                entry.0 += 1;
                if forward {
                    entry.1 += 1;
                }
            }
        }
        uses.values()
            .all(|&(count, forward)| count == 2 && forward == 1)
    }
}

/// A built leaf solid (R1 output, `build_leaf`). The `witness` is the content
/// digest of the authored `K` - the identity that pins the produced object -
/// and `boundary` is the certified geometry R2-R6 consume. Fields are private
/// and the constructor is producer-only.
#[derive(Clone, Debug, PartialEq)]
pub struct LeafSolid {
    witness: u64,
    boundary: LeafBoundary,
}

impl LeafSolid {
    /// The producer-only constructor (R1 `build_leaf`): the identity digest
    /// together with the certified boundary. The boundary is minted only by
    /// [`LeafBoundary::from_parts`], so this value cannot carry un-audited
    /// geometry.
    #[doc(hidden)]
    pub fn from_boundary(witness: u64, boundary: LeafBoundary) -> Self {
        Self { witness, boundary }
    }

    /// The identity digest of the built leaf (read-only; never a constructor).
    pub const fn witness(&self) -> u64 {
        self.witness
    }

    /// The certified boundary geometry (read-only; never a constructor).
    pub fn boundary(&self) -> &LeafBoundary {
        &self.boundary
    }
}

// ---------------------------------------------------------------------------
// R2's output: the certified contacts, carrying the regular-chart certificates.
// ---------------------------------------------------------------------------

/// The existence-uniqueness witness of one regular chart (adjudication P2.1):
/// the certified centre, the box half-widths, and the strict contraction
/// constant `q < 1` of the Banach self-map `G_t(y) = y - A^-1 F(t, y)`. A
/// contraction strictly below one certifies a unique zero for every parameter
/// value in the chart's box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UniquenessWitness {
    center: [f64; 3],
    radius: [f64; 3],
    contraction: f64,
}

impl UniquenessWitness {
    /// The producer-only constructor (R2). Returns `None` unless the centre
    /// and radius are finite, the radius is positive, and the contraction is a
    /// finite constant in `[0, 1)` - a non-contracting self-map certifies no
    /// uniqueness.
    #[doc(hidden)]
    pub fn certified(center: [f64; 3], radius: [f64; 3], contraction: f64) -> Option<Self> {
        let finite = center.iter().all(|c| c.is_finite())
            && radius.iter().all(|c| c.is_finite() && *c > 0.0)
            && contraction.is_finite()
            && contraction >= 0.0
            && contraction < 1.0;
        if finite {
            Some(Self {
                center,
                radius,
                contraction,
            })
        } else {
            None
        }
    }

    /// The certified centre of the unique zero.
    pub const fn center(&self) -> [f64; 3] {
        self.center
    }

    /// The certified box half-widths (positive, finite).
    pub const fn radius(&self) -> [f64; 3] {
        self.radius
    }

    /// The strict contraction constant `q < 1`.
    pub const fn contraction(&self) -> f64 {
        self.contraction
    }
}

/// One certified boundary incidence of a regular chart (adjudication P4.1): the
/// chart's entry/exit face on its cell boundary, named by the face axis and the
/// side sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundaryIncidence {
    face: u8,
    side: i8,
}

impl BoundaryIncidence {
    /// The producer-only constructor (R2). `axis` is the boundary face axis
    /// (`0..3`); `side` is `-1` for the lower face and `+1` for the upper one.
    #[doc(hidden)]
    pub fn at(axis: u8, side: i8) -> Option<Self> {
        if axis < 3 && (side == -1 || side == 1) {
            Some(Self { face: axis, side })
        } else {
            None
        }
    }

    /// The boundary face axis (`0..3`).
    pub const fn axis(&self) -> u8 {
        self.face
    }

    /// The side sign (`-1` lower, `+1` upper).
    pub const fn side(&self) -> i8 {
        self.side
    }
}

/// The adjudicated regular-chart certificate of one contact trace
/// (`loop/results/THEORY-ADJUDICATION-1.md` P2.1/P2.2/P4.1): the quantitative
/// implicit-function chart the R2 checker verifies from the certificate fields
/// alone. The four fields the checker needs are exposed through the accessors:
/// the transverse projection, the Jacobian interval, the existence-uniqueness
/// witness, and the boundary incidences.
#[derive(Clone, Debug, PartialEq)]
pub struct RegularChart {
    projection: u8,
    jacobian_interval: (f64, f64),
    existence: UniquenessWitness,
    boundary_incidences: Vec<BoundaryIncidence>,
}

impl RegularChart {
    /// The producer-only constructor (R2). Returns `None` unless the transverse
    /// projection is a valid coordinate axis (`0..3`), the interval enclosure of
    /// the Jacobian minor's determinant is finite and strictly excludes zero
    /// (non-singular transverse projection), and the existence-uniqueness
    /// witness is itself well formed.
    #[doc(hidden)]
    pub fn from_parts(
        projection: u8,
        jacobian_interval: (f64, f64),
        existence: UniquenessWitness,
        boundary_incidences: Vec<BoundaryIncidence>,
    ) -> Option<Self> {
        let (lo, hi) = jacobian_interval;
        let nonsingular =
            lo.is_finite() && hi.is_finite() && ((lo > 0.0 && hi > 0.0) || (lo < 0.0 && hi < 0.0));
        if projection < 3 && nonsingular {
            Some(Self {
                projection,
                jacobian_interval,
                existence,
                boundary_incidences,
            })
        } else {
            None
        }
    }

    /// The transverse projection: the coordinate axis the chart graphs over
    /// (the column dropped from the Jacobian minor).
    pub const fn projection(&self) -> u8 {
        self.projection
    }

    /// The interval enclosure of the transverse Jacobian minor's determinant.
    /// A non-singular interval (strictly excluding zero) certifies
    /// transversality.
    pub const fn jacobian_interval(&self) -> (f64, f64) {
        self.jacobian_interval
    }

    /// The existence-uniqueness witness.
    pub const fn existence(&self) -> &UniquenessWitness {
        &self.existence
    }

    /// The certified boundary incidences.
    pub fn boundary_incidences(&self) -> &[BoundaryIncidence] {
        &self.boundary_incidences
    }
}

/// The typed non-certified outcome of one face pair (the RZ-26 exhaustiveness
/// tier): the pair was located but not certified within budget, or it was
/// provably refuted. It names the stage and the residual.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceFailure {
    stage: String,
    detail: String,
}

impl TraceFailure {
    /// The producer-only constructor (R2).
    #[doc(hidden)]
    pub fn new(stage: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            stage: stage.into(),
            detail: detail.into(),
        }
    }

    /// The owning stage link id.
    pub fn stage(&self) -> &str {
        &self.stage
    }

    /// The residual detail.
    pub fn detail(&self) -> &str {
        &self.detail
    }
}

/// The exhaustive outcome of one broadphase-overlapping face pair: its
/// certified trace set, or its typed unresolved/refused outcome. There is no
/// fourth case - a pair is either certified or honestly non-certified.
#[derive(Clone, Debug, PartialEq)]
pub enum PairOutcome {
    /// A certified trace set: one or more regular charts.
    Certified(Vec<RegularChart>),
    /// Numerically unresolved: located, not certified within budget.
    Unresolved(TraceFailure),
    /// Provably no transverse trace.
    Refused(TraceFailure),
}

impl PairOutcome {
    /// Whether this pair carries at least one certified chart.
    pub fn is_certified(&self) -> bool {
        match self {
            PairOutcome::Certified(charts) => !charts.is_empty(),
            PairOutcome::Unresolved(_) => false,
            PairOutcome::Refused(_) => false,
        }
    }

    /// The certified charts, empty for a non-certified outcome.
    pub fn charts(&self) -> &[RegularChart] {
        match self {
            PairOutcome::Certified(charts) => charts,
            PairOutcome::Unresolved(_) => &[],
            PairOutcome::Refused(_) => &[],
        }
    }

    /// The non-certified failure, when this pair is not certified.
    pub fn failure(&self) -> Option<&TraceFailure> {
        match self {
            PairOutcome::Certified(_) => None,
            PairOutcome::Unresolved(failure) => Some(failure),
            PairOutcome::Refused(failure) => Some(failure),
        }
    }
}

/// A reference to one authored face of one leaf: the leaf's index in the
/// contact stage's input order and the face's index in that leaf's boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceRef {
    leaf: usize,
    face: u32,
}

impl FaceRef {
    /// The producer-only constructor (R2).
    #[doc(hidden)]
    pub const fn new(leaf: usize, face: u32) -> Self {
        Self { leaf, face }
    }

    /// The leaf index.
    pub const fn leaf(&self) -> usize {
        self.leaf
    }

    /// The face index within the leaf's boundary.
    pub const fn face(&self) -> u32 {
        self.face
    }
}

/// One broadphase-overlapping face pair and its outcome (R2's output contract):
/// the two face references plus the certified trace set or the typed
/// unresolved/refused outcome.
#[derive(Clone, Debug, PartialEq)]
pub struct FacePairContact {
    left: FaceRef,
    right: FaceRef,
    outcome: PairOutcome,
}

impl FacePairContact {
    /// The producer-only constructor (R2).
    #[doc(hidden)]
    pub const fn new(left: FaceRef, right: FaceRef, outcome: PairOutcome) -> Self {
        Self {
            left,
            right,
            outcome,
        }
    }

    /// The first face of the pair.
    pub const fn left(&self) -> FaceRef {
        self.left
    }

    /// The second face of the pair.
    pub const fn right(&self) -> FaceRef {
        self.right
    }

    /// The pair's exhaustive outcome.
    pub const fn outcome(&self) -> &PairOutcome {
        &self.outcome
    }
}

/// The R2 contact output: every broadphase-overlapping face pair, each with its
/// certified trace set or its typed unresolved/refused outcome. `LeafSolid`'s
/// geometry supplies the face boxes the broadphase pairs come from; the digest
/// identity is no longer the only content. Fields are private and the
/// constructor is producer-only.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Contacts {
    pairs: Vec<FacePairContact>,
}

impl Contacts {
    /// The producer-only constructor (R2 `nary_contact`).
    #[doc(hidden)]
    pub fn from_pairs(pairs: Vec<FacePairContact>) -> Self {
        Self { pairs }
    }

    /// The number of certified face pairs.
    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    /// Whether there are no face pairs.
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// The pair at `index`, if it exists.
    pub fn get(&self, index: usize) -> Option<&FacePairContact> {
        self.pairs.get(index)
    }

    /// All pairs, in broadphase order.
    pub fn pairs(&self) -> &[FacePairContact] {
        &self.pairs
    }

    /// Iterate the pairs in order.
    pub fn iter(&self) -> impl Iterator<Item = &FacePairContact> + '_ {
        self.pairs.iter()
    }
}

// ---------------------------------------------------------------------------
// R6's output: the assembled solid, carrying its boundary and face provenance.
// ---------------------------------------------------------------------------

/// One face provenance row (R6's output contract): the assembled result face
/// and the authored leaf face it descends from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceProvenance {
    result_face: u32,
    source_leaf: usize,
    source_face: u32,
}

impl FaceProvenance {
    /// The producer-only constructor (R6).
    #[doc(hidden)]
    pub const fn new(result_face: u32, source_leaf: usize, source_face: u32) -> Self {
        Self {
            result_face,
            source_leaf,
            source_face,
        }
    }

    /// The assembled result face id.
    pub const fn result_face(&self) -> u32 {
        self.result_face
    }

    /// The source leaf index.
    pub const fn source_leaf(&self) -> usize {
        self.source_leaf
    }

    /// The source face id within the source leaf.
    pub const fn source_face(&self) -> u32 {
        self.source_face
    }
}

/// The R6 assembly output: a closed, manifold, oriented result solid. Carries
/// the assembled boundary geometry and the face provenance rows, in addition to
/// the identity digest. Fields are private; the constructors are producer-only.
#[derive(Clone, Debug, PartialEq)]
pub struct Realized {
    witness: u64,
    assembled: Option<LeafBoundary>,
    provenance: Vec<FaceProvenance>,
}

impl Realized {
    /// The producer-only constructor (R6 `nary_assemble`): the identity digest
    /// with the assembled boundary and the face provenance. `#[doc(hidden)]`
    /// because R6 shares no module with R2's checker.
    #[doc(hidden)]
    pub fn from_assembly(
        witness: u64,
        assembled: LeafBoundary,
        provenance: Vec<FaceProvenance>,
    ) -> Self {
        Self {
            witness,
            assembled: Some(assembled),
            provenance,
        }
    }

    /// The identity-only constructor, kept for the R7/R8 observe seam and the
    /// RZ-12 skeleton: the geometry is resolved through the intern table keyed
    /// by this witness. Producer-only.
    #[doc(hidden)]
    pub const fn from_witness(witness: u64) -> Self {
        Self {
            witness,
            assembled: None,
            provenance: Vec::new(),
        }
    }

    /// The opaque witness of the realized solid (read-only; never a
    /// constructor).
    pub const fn witness(&self) -> u64 {
        self.witness
    }

    /// The assembled boundary, when R6 carried it; `None` for an identity-only
    /// `Realized` whose geometry lives in the intern table.
    pub fn assembled(&self) -> Option<&LeafBoundary> {
        self.assembled.as_ref()
    }

    /// The assembled face provenance rows, in result-face order.
    pub fn provenance(&self) -> &[FaceProvenance] {
        &self.provenance
    }
}

/// The composed R2-R6 entry (`loop/assembly/realize.yaml`: the caller of every
/// Boolean stage). It chains contact, split, classify, select and assemble in
/// order; the first unbuilt stage returns its honest `NotBuilt` cause, which
/// the composing entry turns into the one typed `Refusal` (E-R4).
pub fn realize_nary(f: &BoolFn, leaves: &[LeafSolid]) -> Result<Realized, Cause> {
    let contacts = nary_contact(leaves)?;
    let fragments = nary_split(leaves, &contacts)?;
    let signatures = nary_classify(&fragments, leaves)?;
    let selected = nary_select(f, &fragments, &signatures);
    nary_assemble(&fragments, &selected)
}

#[cfg(test)]
mod tests {
    use super::{
        BoundaryIncidence, CarrierClass, Contacts, FacePairContact, FaceProvenance, FaceRef,
        LeafBoundary, LeafSolid, PairOutcome, Realized, RegularChart, TraceFailure,
        UniquenessWitness,
    };

    fn valid_boundary() -> LeafBoundary {
        // A unit tetrahedron: closed, consistently oriented, all edges shared.
        LeafBoundary::from_parts(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            vec![
                (vec![0, 2, 1], vec![CarrierClass::Line; 3]),
                (vec![0, 1, 3], vec![CarrierClass::Line; 3]),
                (vec![1, 2, 3], vec![CarrierClass::Line; 3]),
                (vec![2, 0, 3], vec![CarrierClass::Line; 3]),
            ],
        )
        .expect("the tetrahedron is closed and oriented")
    }

    #[test]
    fn leaf_boundary_accepts_closed_and_rejects_open() {
        assert_eq!(valid_boundary().faces().len(), 4);
        // A single triangle is open: every edge is used once, not twice.
        assert!(LeafBoundary::from_parts(
            vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            vec![(vec![0, 1, 2], vec![CarrierClass::Line; 3])],
        )
        .is_none());
    }

    #[test]
    fn leaf_solid_carries_its_boundary_by_value() {
        let solid = LeafSolid::from_boundary(7, valid_boundary());
        assert_eq!(solid.witness(), 7);
        assert_eq!(solid.boundary().faces().len(), 4);
        assert_eq!(solid.boundary().vertices().len(), 4);
        // The broadphase accessor answers for a real face.
        let [lo, hi] = solid.boundary().face_bbox(0).expect("face 0 has a box");
        assert!(lo.iter().zip(hi.iter()).all(|(a, b)| a <= b));
    }

    #[test]
    fn regular_chart_requires_a_nonsingular_transverse_projection() {
        let witness =
            UniquenessWitness::certified([0.0; 3], [1.0; 3], 0.5).expect("a valid witness");
        // A Jacobian interval straddling zero is singular: refused.
        assert!(RegularChart::from_parts(2, (-1.0, 1.0), witness, Vec::new()).is_none());
        // A strictly positive interval with a valid projection is accepted.
        let chart = RegularChart::from_parts(2, (0.5, 1.5), witness, Vec::new());
        assert!(chart.is_some());
        // An out-of-range projection axis is refused.
        assert!(RegularChart::from_parts(3, (0.5, 1.5), witness, Vec::new()).is_none());
    }

    #[test]
    fn contacts_carry_the_exhaustive_per_pair_tier() {
        let witness = UniquenessWitness::certified([0.0; 3], [1.0; 3], 0.25).expect("witness");
        let chart = RegularChart::from_parts(
            0,
            (0.5, 2.0),
            witness,
            vec![BoundaryIncidence::at(1, -1).expect("incidence")],
        )
        .expect("chart");
        let pairs = vec![
            FacePairContact::new(
                FaceRef::new(0, 0),
                FaceRef::new(1, 3),
                PairOutcome::Certified(vec![chart]),
            ),
            FacePairContact::new(
                FaceRef::new(0, 1),
                FaceRef::new(1, 2),
                PairOutcome::Unresolved(TraceFailure::new("R2-contact", "budget")),
            ),
        ];
        let contacts = Contacts::from_pairs(pairs);
        assert_eq!(contacts.len(), 2);
        assert!(contacts.get(0).expect("pair 0").outcome().is_certified());
        assert!(!contacts.get(1).expect("pair 1").outcome().is_certified());
        assert_eq!(
            contacts
                .get(1)
                .expect("pair 1")
                .outcome()
                .failure()
                .map(|f| f.stage()),
            Some("R2-contact")
        );
    }

    #[test]
    fn realized_carries_the_assembly_and_provenance() {
        let provenance = vec![FaceProvenance::new(0, 0, 0), FaceProvenance::new(1, 1, 3)];
        let realized = Realized::from_assembly(11, valid_boundary(), provenance);
        assert_eq!(realized.witness(), 11);
        assert!(realized.assembled().is_some());
        assert_eq!(realized.provenance().len(), 2);
        // The identity-only constructor stays valid for the observe seam.
        assert!(Realized::from_witness(3).assembled().is_none());
    }
}
